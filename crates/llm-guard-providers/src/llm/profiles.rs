use super::{LlmSettings, ProviderKind};
use anyhow::{bail, ensure, Context, Result};
use llm_guard_credentials::{CredentialError, CredentialStore, SystemStore};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

/// A profile may have its own name, e.g. two different local Ollama models.
#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderProfile {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub api_key_env: Option<String>,
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub keychain_account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Opt in only for this profile's literal private address.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_private_http: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployment: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_retries: Option<u32>,
    /// Omit for the original behavior. Explicit values must be YAML booleans.
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub include_scan_details: Option<bool>,
    /// Maximum number of Unicode scalar values in the masked excerpt.
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_excerpt_chars: Option<usize>,
    /// Zero keeps the score and risk band without sharing individual matches.
    #[serde(
        default,
        deserialize_with = "explicit_value",
        skip_serializing_if = "Option::is_none"
    )]
    pub max_findings: Option<usize>,
}

// Omission selects the default. Reject explicit nulls in privacy settings.
fn explicit_value<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

#[derive(Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderProfiles {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_provider: Option<String>,
    pub providers: Vec<ProviderProfile>,
}

impl ProviderProfile {
    pub fn provider_name(&self) -> &str {
        self.provider.as_deref().unwrap_or(&self.name)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.name.trim().is_empty()
                && self.name.trim() == self.name
                && !self.name.contains(char::is_control),
            "provide a profile name without leading or trailing whitespace"
        );
        let kind = ProviderKind::from_provider(self.provider_name())?;
        ensure!(
            !self.name.eq_ignore_ascii_case("noop") || kind == ProviderKind::Noop,
            "the profile name noop is reserved for the offline provider"
        );
        if let Ok(builtin) = ProviderKind::from_provider(&self.name) {
            ensure!(
                builtin == kind,
                "profile name conflicts with a built-in provider"
            );
        }
        ensure!(kind != ProviderKind::Rig, "choose a specific provider");
        super::transport::validate_timeout(self.timeout_secs)?;
        ensure!(
            self.max_excerpt_chars != Some(0),
            "The masked excerpt limit must be at least 1 character."
        );
        ensure!(
            [self.api_key_env.as_ref(), self.keychain_account.as_ref()]
                .into_iter()
                .flatten()
                .count()
                <= 1,
            "choose one credential source, api_key_env or keychain_account"
        );
        if let Some(account) = &self.keychain_account {
            ensure!(
                !account.is_empty()
                    && account.trim() == account
                    && !account.contains(char::is_control),
                "invalid Keychain account"
            );
        }
        if let Some(key) = &self.api_key_env {
            ensure!(
                !key.is_empty() && key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                "invalid key variable name"
            );
        }
        ensure!(
            self.max_retries
                .is_none_or(|n| n <= super::transport::MAX_RETRIES),
            "max_retries must be 0, 1 or 2"
        );
        if let Some(endpoint) = &self.endpoint {
            super::transport::validate_endpoint(
                endpoint.trim(),
                self.allow_private_http == Some(true),
            )?;
        }
        Ok(())
    }

    /// The desktop uses only the explicit reference shown in the profile.
    pub fn settings(&self) -> Result<LlmSettings> {
        self.settings_with_store(&SystemStore)
    }

    /// Resolve only the saved profile's explicit reference against a caller's store.
    /// Uses the same validation and endpoint binding as [Self::settings].
    pub fn settings_with_store(&self, store: &dyn CredentialStore) -> Result<LlmSettings> {
        self.resolve_with(HashMap::new(), store)
    }

    /// Resolve environment overrides for CLI health checks.
    pub fn cli_settings(&self) -> Result<LlmSettings> {
        self.cli_settings_for_endpoint(None)
    }

    /// Resolve the final CLI destination before consulting the selected store.
    pub fn cli_settings_for_endpoint(&self, endpoint: Option<&str>) -> Result<LlmSettings> {
        let mut values = LlmSettings::environment();
        if let Some(endpoint) = endpoint {
            ensure!(!endpoint.trim().is_empty(), "provide a nonempty endpoint");
            values.insert("LLM_GUARD_ENDPOINT".into(), endpoint.to_owned());
        }
        if !self.has_credential()
            && !ProviderKind::from_provider(self.provider_name())?.key_optional()
        {
            if let Ok(key) = env::var("LLM_GUARD_API_KEY") {
                values.insert("LLM_GUARD_API_KEY".into(), key);
            }
        }
        self.resolve(values)
    }

    fn has_credential(&self) -> bool {
        self.api_key_env.is_some() || self.keychain_account.is_some()
    }

    pub(super) fn resolve(&self, values: HashMap<String, String>) -> Result<LlmSettings> {
        self.resolve_with(values, &SystemStore)
    }

    fn resolve_with(
        &self,
        mut values: HashMap<String, String>,
        store: &dyn CredentialStore,
    ) -> Result<LlmSettings> {
        self.validate()?;
        values.insert("LLM_GUARD_PROVIDER".into(), self.provider_name().into());
        let kind = ProviderKind::from_provider(self.provider_name())?;
        if self.has_credential() || kind.key_optional() {
            values.remove("LLM_GUARD_API_KEY");
        }
        for (field, value) in [
            ("ENDPOINT", self.endpoint.clone()),
            ("MODEL", self.model.clone()),
            ("PROJECT", self.project.clone()),
            ("WORKSPACE", self.workspace.clone()),
            ("DEPLOYMENT", self.deployment.clone()),
            ("API_VERSION", self.api_version.clone()),
            ("TIMEOUT_SECS", self.timeout_secs.map(|n| n.to_string())),
            ("MAX_RETRIES", self.max_retries.map(|n| n.to_string())),
        ] {
            if let Some(value) = value {
                let key = format!("LLM_GUARD_{field}");
                if values.get(&key).is_none_or(|v| v.trim().is_empty()) {
                    values.insert(key, value);
                }
            }
        }
        let private_http_endpoint = self
            .endpoint
            .as_deref()
            .filter(|_| self.allow_private_http == Some(true))
            .map(|s| s.trim().to_owned());
        let mut settings = LlmSettings::from_map_with_policy(values, private_http_endpoint)?;
        if kind != ProviderKind::Noop && self.has_credential() {
            let approved = self
                .endpoint
                .as_deref()
                .map(str::trim)
                .or_else(|| kind.default_endpoint());
            let actual = settings
                .endpoint
                .as_deref()
                .or_else(|| kind.default_endpoint());
            ensure!(
                approved == actual,
                "a profile credential cannot be sent to a different endpoint"
            );
            let secret = if let Some(variable) = &self.api_key_env {
                store
                    .environment(variable)
                    .with_context(|| format!("set {variable} for profile {}", self.name))?
            } else if let Some(account) = &self.keychain_account {
                let base = actual.context("a Keychain reference requires a provider endpoint")?;
                store.keychain(base, account)?
            } else {
                bail!("missing credential reference")
            };
            let secret = secret.trim();
            ensure!(
                !secret.is_empty() && !secret.contains(char::is_control),
                CredentialError::Invalid
            );
            settings.api_key = secret.to_owned();
        }
        if let Some(include) = self.include_scan_details {
            settings.include_scan_details = include;
        }
        if let Some(limit) = self.max_excerpt_chars {
            settings.max_excerpt_chars = limit;
        }
        if let Some(limit) = self.max_findings {
            settings.max_findings = limit;
        }
        settings.require_credential()
    }
}

impl ProviderProfiles {
    /// The CLI and Inspector share a user-owned location even when run from source.
    pub fn user_path() -> Result<PathBuf> {
        let home = env::home_dir()
            .filter(|dir| dir.is_absolute())
            .context("cannot determine user profile directory, supply --providers-config")?;
        let config = if cfg!(target_os = "macos") {
            "Library/Application Support"
        } else {
            ".config"
        };
        Ok(home
            .join(config)
            .join("llm-guard")
            .join("llm_providers.yaml"))
    }

    /// Explicit selections must identify an existing, usable collection.
    pub fn load(path: &Path) -> Result<Self> {
        let profiles = Self::read(path, false)?;
        ensure!(
            !profiles.providers.is_empty(),
            "provider configuration contains no profiles"
        );
        Ok(profiles)
    }

    /// First launch and deleting the last profile are valid for the user store.
    pub fn load_optional(path: &Path) -> Result<Self> {
        Self::read(path, true)
    }

    fn read(path: &Path, optional: bool) -> Result<Self> {
        let contents = match fs::read_to_string(path) {
            Ok(data) => data,
            Err(e)
                if optional && e.kind() == std::io::ErrorKind::NotFound && !path.is_symlink() =>
            {
                return Ok(Self::default())
            }
            Err(e) => return Err(e).context("could not read provider configuration"),
        };
        ensure!(
            !contents.trim().is_empty(),
            "provider configuration is blank"
        );
        // Keep the original bare-list YAML format readable.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct NamedFile {
            #[serde(default = "legacy_version")]
            schema_version: u32,
            default_provider: Option<String>,
            providers: Vec<ProviderProfile>,
        }
        fn legacy_version() -> u32 {
            1
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum File {
            Named(NamedFile),
            List(Vec<ProviderProfile>),
        }
        let profiles = match serde_yaml::from_str::<File>(&contents).map_err(|_| {
            anyhow::anyhow!("invalid provider YAML, check field names and types or run config migrate for legacy plaintext keys")
        })? {
            File::Named(file) => {
                ensure!(file.schema_version==1,"unsupported provider configuration version");
                Self{default_provider:file.default_provider,providers:file.providers}
            },
            File::List(providers) => Self {
                providers,
                default_provider: None,
            },
        };
        profiles.validate()?;
        Ok(profiles)
    }

    pub fn validate(&self) -> Result<()> {
        let mut names = HashSet::new();
        for profile in &self.providers {
            profile.validate()?;
            ensure!(
                names.insert(profile.name.to_ascii_lowercase()),
                "duplicate provider profile {}",
                profile.name
            );
        }
        if let Some(name) = &self.default_provider {
            ensure!(
                self.get(name).is_some(),
                "default provider profile is missing"
            );
        }
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&ProviderProfile> {
        self.providers
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// A named store must not silently lose its endpoint or sharing restrictions
    /// by synthesizing a different live profile. The offline provider is always safe.
    pub fn select(&self, name: &str) -> Result<ProviderProfile> {
        if let Some(profile) = self.get(name) {
            return Ok(profile.clone());
        }
        ensure!(
            self.providers.is_empty() || name.eq_ignore_ascii_case("noop"),
            "unknown provider profile, select a configured name with --provider"
        );
        let profile = ProviderProfile {
            name: name.to_owned(),
            ..Default::default()
        };
        profile.validate()?;
        Ok(profile)
    }

    /// Replace the file atomically with a private temporary file on the same filesystem.
    pub fn save(&self, path: &Path, original: &Self) -> Result<()> {
        self.validate()?;
        if path.is_symlink() {
            bail!("choose the actual config file instead of a symlink");
        }
        if &Self::load_optional(path)? != original {
            bail!("configuration changed on disk, reload it before saving");
        }
        let folder = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(folder)?;
        let mut out = tempfile::NamedTempFile::new_in(folder)?;
        out.write_all(serde_yaml::to_string(self)?.as_bytes())?;
        out.as_file().sync_all()?;
        out.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod credential_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_retry_override_preserves_agent_policy_and_explicit_profile() {
        let mut profile = ProviderProfile {
            name: "hermes".into(),
            ..Default::default()
        };
        let vars = HashMap::from([("LLM_GUARD_MAX_RETRIES".into(), "  ".into())]);
        assert_eq!(profile.settings().unwrap().max_retries, 0);
        assert_eq!(profile.resolve(vars.clone()).unwrap().max_retries, 0);
        profile.max_retries = Some(1);
        assert_eq!(profile.resolve(vars).unwrap().max_retries, 1);
    }

    #[test]
    fn legacy_yaml_and_named_profiles_round_trip_without_process_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.yaml");
        fs::write(&path,"- name: azure\n  deployment: security-deployment\n  endpoint: https://example.com\n  timeout_secs: 60\n  max_retries: 2\n  api_key: test-key\n  project: project\n  workspace: workspace\n  api_version: 2024-02-01\n").unwrap();
        assert!(ProviderProfiles::load(&path).is_err());
        let clean = fs::read_to_string(&path)
            .unwrap()
            .replace("  api_key: test-key\n", "");
        fs::write(&path, clean).unwrap();
        let original = ProviderProfiles::load(&path).unwrap();
        let settings = original
            .get("Azure")
            .unwrap()
            .resolve(HashMap::from([(
                "LLM_GUARD_API_KEY".into(),
                "test-key".into(),
            )]))
            .unwrap();
        assert!(settings.include_scan_details);
        assert_eq!(settings.max_excerpt_chars, 800);
        assert_eq!(settings.max_findings, 8);
        assert_eq!(settings.deployment.as_deref(), Some("security-deployment"));
        assert_eq!(settings.timeout_secs, Some(60));
        assert_eq!(settings.max_retries, 2);
        assert_eq!(settings.project.as_deref(), Some("project"));
        assert_eq!(settings.workspace.as_deref(), Some("workspace"));
        assert_eq!(settings.api_version.as_deref(), Some("2024-02-01"));
        let mut updated = original.clone();
        updated.providers[0].keychain_account = Some("work".into());
        let p = ProviderProfile {
            name: "desk".into(),
            provider: Some("ollama".into()),
            model: Some("local".into()),
            ..Default::default()
        };
        updated.providers.push(p);
        updated.default_provider = Some("desk".into());
        updated.save(&path, &original).unwrap();
        assert!(ProviderProfiles::load(&path).unwrap() == updated);
        assert!(original.save(&path, &original).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }
    }

    #[test]
    fn excerpt_limits_round_trip_across_profiles_and_reject_invalid_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.yaml");
        fs::write(&path, "- name: short\n  provider: ollama\n  max_excerpt_chars: 1\n- name: long\n  provider: ollama\n  max_excerpt_chars: 2048\n").unwrap();
        let original = ProviderProfiles::load(&path).unwrap();
        let mut updated = original.clone();
        updated.default_provider = Some("short".into());
        updated.save(&path, &original).unwrap();
        let saved = ProviderProfiles::load(&path).unwrap();
        assert!(saved == updated);
        for (name, limit) in [("short", 1), ("long", 2048)] {
            let profile = saved.get(name).unwrap();
            assert_eq!(profile.settings().unwrap().max_excerpt_chars, limit);
            assert_eq!(profile.cli_settings().unwrap().max_excerpt_chars, limit);
        }

        for value in [
            "",
            "null",
            "0",
            "-1",
            "3.5",
            "true",
            "'100'",
            "18446744073709551616",
        ] {
            fs::write(
                &path,
                format!("providers:\n  - name: ollama\n    max_excerpt_chars: {value}\n"),
            )
            .unwrap();
            assert!(ProviderProfiles::load(&path).is_err(), "accepted {value:?}");
        }
    }

    #[test]
    fn finding_limits_are_independent_and_zero_is_distinct_from_omission() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.yaml");
        fs::write(
            &path,
            "providers:
  - name: summary
    provider: ollama
    max_findings: 0
  - name: detailed
    provider: ollama
    max_findings: 12
  - name: legacy
    provider: ollama
",
        )
        .unwrap();
        let profiles = ProviderProfiles::load(&path).unwrap();
        profiles.save(&path, &profiles).unwrap();
        let saved = ProviderProfiles::load(&path).unwrap();
        assert!(saved == profiles);
        for (name, count) in [("summary", 0), ("detailed", 12), ("legacy", 8)] {
            let profile = saved.get(name).unwrap();
            assert_eq!(profile.settings().unwrap().max_findings, count);
            assert_eq!(profile.cli_settings().unwrap().max_findings, count);
        }
        for invalid in [
            "",
            "null",
            "-1",
            "2.5",
            "false",
            "'3'",
            "18446744073709551616",
        ] {
            fs::write(
                &path,
                format!("- name: ollama\n  max_findings: {invalid}\n"),
            )
            .unwrap();
            assert!(
                ProviderProfiles::load(&path).is_err(),
                "accepted {invalid:?}"
            );
        }
    }

    #[test]
    fn scan_sharing_round_trips_per_profile_and_rejects_ambiguous_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profiles.yaml");
        fs::write(&path, "- name: legacy\n  provider: ollama\n- name: private\n  provider: ollama\n  include_scan_details: false\n").unwrap();
        let original = ProviderProfiles::load(&path).unwrap();
        assert!(
            original
                .get("legacy")
                .unwrap()
                .settings()
                .unwrap()
                .include_scan_details
        );
        assert!(
            !original
                .get("private")
                .unwrap()
                .settings()
                .unwrap()
                .include_scan_details
        );
        let mut updated = original.clone();
        updated.providers[0].include_scan_details = Some(true);
        updated.save(&path, &original).unwrap();
        let saved = ProviderProfiles::load(&path).unwrap();
        assert!(updated == saved);
        assert_eq!(
            saved.get("LEGACY").unwrap().include_scan_details,
            Some(true)
        );
        assert_eq!(
            saved.get("private").unwrap().include_scan_details,
            Some(false)
        );
        assert!(
            !saved
                .get("private")
                .unwrap()
                .resolve(HashMap::new())
                .unwrap()
                .include_scan_details
        );

        for value in ["", "null", "1", "'false'", "yes"] {
            fs::write(
                &path,
                format!("providers:\n  - name: ollama\n    include_scan_details: {value}\n"),
            )
            .unwrap();
            assert!(ProviderProfiles::load(&path).is_err(), "accepted {value:?}");
        }
    }

    #[test]
    fn profiles_do_not_reuse_another_providers_credentials() {
        let vars = HashMap::from([("LLM_GUARD_API_KEY".into(), "unrelated".into())]);
        for name in ["ollama", "omlx", "oLMX", "hermes"] {
            let mut profile = ProviderProfile {
                name: name.into(),
                ..Default::default()
            };
            assert!(profile.resolve(vars.clone()).unwrap().api_key.is_empty());
            profile.api_key_env = Some("LLM_GUARD_NONEXISTENT_TEST_SETTING_746".into());
            assert!(profile.resolve(vars.clone()).is_err());
        }
    }
}
