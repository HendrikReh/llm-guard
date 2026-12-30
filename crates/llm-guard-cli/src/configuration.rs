//! Pure layering of non-secret settings. Credential lookup is deferred to execution.
mod display;
use super::{ScanOverrides, DEFAULT_MAX_INPUT_BYTES};
use anyhow::{anyhow, bail, ensure, Context, Result};
use llm_guard_providers::{ProviderKind, ProviderProfile, ProviderProfiles};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, env, fs, path::Path};

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scanner {
    max_input_bytes: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSettings {
    #[serde(default = "version")]
    schema_version: u32,
    #[serde(default)]
    scanner: Scanner,
    #[serde(default, deserialize_with = "inline")]
    llm: Option<ProviderProfile>,
}
fn version() -> u32 {
    1
}
impl Default for FileSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            scanner: Scanner::default(),
            llm: None,
        }
    }
}
fn inline<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<ProviderProfile>, D::Error> {
    let value = Value::deserialize(d)?;
    general_profile(value)
        .map(Some)
        .map_err(|_| serde::de::Error::custom("invalid provider settings"))
}

pub fn general_profile(mut value: Value) -> Result<ProviderProfile> {
    ensure!(
        value.is_object() && value.get("name").is_none(),
        "invalid llm section"
    );
    ensure!(
        value.get("api_key").is_none(),
        "plaintext keys require config migrate"
    );
    let provider = value.get("provider").cloned();
    // Unbound legacy defaults may supply options, never credentials.
    value["name"] = provider.clone().unwrap_or_else(|| json!("noop"));
    let profile: ProviderProfile =
        serde_json::from_value(value).map_err(|_| anyhow!("invalid llm configuration"))?;
    ensure!(
        provider.is_some()
            || (!has_reference(&profile) && profile.allow_private_http != Some(true)),
        "specify llm.provider for sensitive settings"
    );
    profile.validate()?;
    Ok(profile)
}

impl FileSettings {
    fn parse(value: Value) -> Result<Self> {
        ensure!(value.is_object(), "invalid configuration");
        ensure!(
            value["llm"].get("api_key").is_none(),
            "plaintext keys require config migrate"
        );
        let file: Self = serde_json::from_value(value)
            .map_err(|_| anyhow!("unknown or invalid configuration field"))?;
        ensure!(
            file.schema_version == 1,
            "unsupported configuration version"
        );
        if let Some(size) = file.scanner.max_input_bytes {
            llm_guard_core::InputLimit::new(size)?;
        }
        Ok(file)
    }
    fn read(path: &Path, optional: bool) -> Result<Self> {
        let input = match fs::read_to_string(path) {
            Ok(input) => input,
            Err(e)
                if optional && e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() =>
            {
                return Ok(Self::default())
            }
            Err(_) => bail!("could not read configuration file"),
        };
        let format = super::migration::Format::general(path)?;
        Self::parse(format.parse(&input)?)
    }
}
pub fn validate_replacement(value: &Value) -> Result<()> {
    FileSettings::parse(value.clone()).map(|_| ())
}

#[derive(Clone, Copy, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum Origin {
    Flag,
    Environment,
    File,
    User,
    Default,
}

fn variable(key: &str) -> Option<String> {
    env::var(format!("LLM_GUARD_{key}"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}
fn numeric<T: std::str::FromStr>(key: &str) -> Result<Option<T>> {
    variable(key)
        .map(|s| s.parse().map_err(|_| anyhow!("invalid LLM_GUARD_{key}")))
        .transpose()
}
fn has_reference(p: &ProviderProfile) -> bool {
    p.api_key_env.is_some() || p.keychain_account.is_some()
}

pub struct Config {
    file: FileSettings,
    user: FileSettings,
    profiles: ProviderProfiles,
    profile_origin: Origin,
    pub max_input_bytes: usize,
    input_origin: Origin,
}
pub struct Effective {
    pub profile: ProviderProfile,
    kind: ProviderKind,
    origins: BTreeMap<&'static str, Origin>,
    origin: Origin,
    reference: Option<Origin>,
}
impl Config {
    pub fn load(
        config: Option<&Path>,
        profiles: Option<&Path>,
        limit: Option<usize>,
        review: bool,
    ) -> Result<Self> {
        let user_path = ProviderProfiles::user_path()?;
        let user = FileSettings::read(&user_path.with_file_name("config.toml"), true)?;
        let file = config
            .map(|p| FileSettings::read(p, false))
            .transpose()?
            .unwrap_or_default();
        let (max_input_bytes, input_origin) = if let Some(n) = limit {
            (n, Origin::Flag)
        } else if let Some(value) = variable("MAX_INPUT_BYTES") {
            (
                value
                    .parse()
                    .map_err(|_| anyhow!("LLM_GUARD_MAX_INPUT_BYTES must be a positive integer"))?,
                Origin::Environment,
            )
        } else if let Some(n) = file.scanner.max_input_bytes {
            (n, Origin::File)
        } else if let Some(n) = user.scanner.max_input_bytes {
            (n, Origin::User)
        } else {
            (DEFAULT_MAX_INPUT_BYTES, Origin::Default)
        };
        ensure!(
            max_input_bytes > 0,
            "max input bytes must be greater than zero"
        );
        llm_guard_core::InputLimit::new(max_input_bytes)?;
        let (profiles, profile_origin) = if let Some(path) = profiles {
            ensure!(
                !file.llm.as_ref().is_some_and(has_reference),
                "choose a single credential configuration"
            );
            (ProviderProfiles::load(path)?, Origin::File)
        } else if review && !file.llm.as_ref().is_some_and(has_reference) {
            (ProviderProfiles::load_optional(&user_path)?, Origin::User)
        } else {
            (ProviderProfiles::default(), Origin::Default)
        };
        Ok(Self {
            file,
            user,
            profiles,
            profile_origin,
            max_input_bytes,
            input_origin,
        })
    }

    fn selection(&self, flag: Option<&str>) -> Option<(String, Origin)> {
        let defaults = |s: &FileSettings| s.llm.as_ref().and_then(|p| p.provider.clone());
        flag.map(|s| (s.to_owned(), Origin::Flag))
            .or_else(|| variable("PROVIDER").map(|s| (s, Origin::Environment)))
            .or_else(|| defaults(&self.file).map(|s| (s, Origin::File)))
            .or_else(|| {
                matches!(self.profile_origin, Origin::File)
                    .then(|| self.profiles.default_provider.clone())
                    .flatten()
                    .map(|s| (s, Origin::File))
            })
            .or_else(|| defaults(&self.user).map(|s| (s, Origin::User)))
            .or_else(|| {
                self.profiles
                    .default_provider
                    .clone()
                    .map(|s| (s, self.profile_origin))
            })
    }
    pub fn targets(&self, args: &ScanOverrides, all: bool) -> Result<Vec<Effective>> {
        let mut selected = if let Some(selection) = self.selection(args.provider.as_deref()) {
            vec![selection]
        } else if all {
            self.profiles
                .providers
                .iter()
                .map(|p| (p.name.clone(), self.profile_origin))
                .collect()
        } else {
            vec![]
        };
        selected.sort_by(|a, b| a.0.cmp(&b.0));
        selected
            .into_iter()
            .map(|(name, origin)| self.resolve(&name, origin, args))
            .collect()
    }
    fn resolve(&self, name: &str, origin: Origin, args: &ScanOverrides) -> Result<Effective> {
        ensure!(!name.trim().is_empty(), "empty provider selection");
        let mut p = self.profiles.select(name).map_err(|_| {
            anyhow!("unknown provider profile, select a configured name with --provider")
        })?;
        let kind = ProviderKind::from_provider(p.provider_name())?;
        let mut origins = BTreeMap::new();
        let mut binding = None;
        let mut private = None;
        let mut reference = None;
        let mut merge = |layer: &ProviderProfile, source: Origin| -> Result<()> {
            if kind != ProviderKind::Noop && has_reference(layer) {
                ensure!(reference.is_none(), "conflicting profile credentials");
                reference = Some(source);
                binding = Some(
                    layer
                        .endpoint
                        .as_deref()
                        .map(str::trim)
                        .or_else(|| kind.default_endpoint())
                        .context("credential requires an endpoint")?
                        .to_owned(),
                );
                p.keychain_account = layer.keychain_account.clone();
                p.api_key_env = layer.api_key_env.clone();
            }
            if layer.allow_private_http == Some(true) {
                private = Some(
                    layer
                        .endpoint
                        .clone()
                        .context("private HTTP requires a bound endpoint")?,
                );
            }
            macro_rules! field {
                ($key:ident) => {
                    if let Some(value) = &layer.$key {
                        p.$key = Some(value.clone());
                        origins.insert(stringify!($key), source);
                    }
                };
            }
            field!(model);
            field!(endpoint);
            field!(deployment);
            field!(project);
            field!(workspace);
            field!(api_version);
            field!(timeout_secs);
            field!(max_retries);
            field!(allow_private_http);
            field!(include_scan_details);
            field!(max_excerpt_chars);
            field!(max_findings);
            Ok(())
        };
        let applies = |v: &&ProviderProfile| {
            v.provider
                .as_deref()
                .is_none_or(|s| s.eq_ignore_ascii_case(name))
        };
        if let Some(user) = self
            .user
            .llm
            .as_ref()
            .filter(applies)
            .filter(|_| !matches!(self.profile_origin, Origin::File))
        {
            merge(user, Origin::User)?;
        }
        if let Some(saved) = self.profiles.get(name) {
            merge(saved, self.profile_origin)?;
        }
        if let Some(file) = self.file.llm.as_ref().filter(applies) {
            merge(file, Origin::File)?;
        }
        let environment = ProviderProfile {
            endpoint: variable("ENDPOINT"),
            model: variable("MODEL"),
            deployment: variable("DEPLOYMENT"),
            project: variable("PROJECT"),
            workspace: variable("WORKSPACE"),
            api_version: variable("API_VERSION"),
            timeout_secs: numeric("TIMEOUT_SECS")?,
            max_retries: numeric("MAX_RETRIES")?,
            ..Default::default()
        };
        merge(&environment, Origin::Environment)?;
        for flag in [
            &args.model,
            &args.endpoint,
            &args.deployment,
            &args.project,
            &args.workspace,
        ]
        .into_iter()
        .flatten()
        {
            ensure!(!flag.trim().is_empty(), "empty provider override");
        }
        merge(
            &ProviderProfile {
                endpoint: args.endpoint.clone(),
                model: args.model.clone(),
                deployment: args.deployment.clone(),
                project: args.project.clone(),
                workspace: args.workspace.clone(),
                ..Default::default()
            },
            Origin::Flag,
        )?;
        let endpoint = p
            .endpoint
            .as_deref()
            .map(str::trim)
            .or_else(|| kind.default_endpoint());
        ensure!(
            binding.is_none() || binding.as_deref() == endpoint,
            "a profile credential cannot be sent to a different endpoint"
        );
        ensure!(
            p.allow_private_http != Some(true) || private.as_deref() == p.endpoint.as_deref(),
            "private HTTP approval belongs to a different endpoint"
        );
        p.validate()
            .map_err(|_| anyhow!("invalid effective provider settings or endpoint"))?;
        if kind == ProviderKind::Azure {
            ensure!(
                endpoint.is_some()
                    && p.deployment
                        .as_ref()
                        .or(p.model.as_ref())
                        .is_some_and(|s| !s.trim().is_empty()),
                "Azure requires an endpoint and deployment"
            );
        }
        if !has_reference(&p) && !kind.key_optional() {
            p.api_key_env = Some("LLM_GUARD_API_KEY".into());
        }
        Ok(Effective {
            profile: p,
            kind,
            origins,
            origin,
            reference,
        })
    }

    pub fn inspect(&self, args: &ScanOverrides, show: bool) -> Result<()> {
        let targets = self.targets(args, true)?;
        if show {
            let fields = targets.iter().map(Effective::sanitized).collect::<Vec<_>>();
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({"schema_version":1,
                "max_input_bytes":{"value":self.max_input_bytes,"source":self.input_origin},"providers":fields}))?
            );
        } else {
            println!("Configuration valid. Credentials were not read.");
        }
        Ok(())
    }
}
