use anyhow::{anyhow, bail, ensure, Context, Result};
use llm_guard_credentials::ImportStore;
use llm_guard_providers::{ProviderKind, ProviderProfile, ProviderProfiles};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
};
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Debug, clap::Subcommand)]
pub(super) enum Command {
    /// Show sanitized effective settings and sources without looking up credentials.
    Show(super::ScanOverrides),
    /// Validate the selected configuration offline.
    Validate(super::ScanOverrides),
    /// Preview by default. Transferring keys or rolling back requires separate consent.
    Migrate {
        #[arg(long, conflicts_with_all=["apply", "rollback", "consent"])]
        dry_run: bool,
        #[arg(long, conflicts_with = "rollback")]
        apply: bool,
        #[arg(long)]
        rollback: bool,
        #[arg(long)]
        consent: bool,
    },
}

use super::configuration::general_profile;

pub(super) enum Format {
    Toml,
    Json,
    Yaml,
}

impl Format {
    pub(super) fn general(path: &Path) -> Result<Self> {
        match path.extension().and_then(|s| s.to_str()) {
            Some("yaml" | "yml") => Ok(Self::Yaml),
            Some("toml") => Ok(Self::Toml),
            Some("json") => Ok(Self::Json),
            _ => bail!("use TOML, JSON or YAML"),
        }
    }
    pub(super) fn parse(&self, input: &str) -> Result<Value> {
        let value = match self {
            Self::Toml => toml::from_str::<Value>(input).ok(),
            Self::Json => serde_json::from_str(input).ok(),
            Self::Yaml => serde_yaml::from_str(input).ok(),
        };
        value.context("invalid configuration source")
    }

    fn render(&self, value: &Value) -> Result<String> {
        let text = match self {
            // TOML requires root scalars before tables. JSON map order cannot guarantee it.
            Self::Toml => toml::Value::try_from(value)
                .and_then(|v| toml::to_string_pretty(&v))
                .ok(),
            Self::Json => serde_json::to_string_pretty(value).ok(),
            Self::Yaml => serde_yaml::to_string(value).ok(),
        }
        .context("cannot serialize replacement")?;
        ensure!(
            self.parse(&text)? == *value,
            "replacement changes configuration"
        );
        Ok(text)
    }
}

struct Entry {
    endpoint: String,
    account: String,
    secret: String,
}

fn records(value: &mut Value, general: bool) -> Result<&mut [Value]> {
    if general {
        return Ok(std::slice::from_mut(
            value.get_mut("llm").context("missing llm configuration")?,
        ));
    }
    let list = if value.is_array() {
        value
    } else {
        value.get_mut("providers").context("missing providers")?
    };
    Ok(list.as_array_mut().context("expected a profile list")?)
}

fn plan(value: &mut Value, general: bool, id: &str, undo: bool) -> Result<Vec<Entry>> {
    let mut entries = vec![];
    for (index, record) in records(value, general)?.iter_mut().enumerate() {
        let account = format!("llm-guard-import-{id}-{index}");
        let obj = record.as_object_mut().context("invalid profile")?;
        if undo {
            if obj.get("keychain_account").and_then(Value::as_str) == Some(&account) {
                obj.remove("keychain_account");
                obj.insert(
                    "api_key_env".into(),
                    format!("LLM_GUARD_IMPORTED_KEY_{}", index + 1).into(),
                );
            }
            continue;
        }
        let Some(literal) = obj.remove("api_key") else {
            continue;
        };
        let secret = literal
            .as_str()
            .context("expected a text credential")?
            .trim();
        ensure!(
            !secret.is_empty() && !secret.contains(char::is_control),
            "invalid credential"
        );
        ensure!(
            !obj.contains_key("api_key_env") && !obj.contains_key("keychain_account"),
            "ambiguous credentials"
        );
        obj.insert("keychain_account".into(), account.clone().into());
        let profile: ProviderProfile = if general {
            ensure!(
                record.get("provider").is_some(),
                "set llm.provider before migration"
            );
            general_profile(record.clone())?
        } else {
            serde_json::from_value(record.clone()).map_err(|_| anyhow!("invalid profile"))?
        };
        profile.validate()?;
        let kind = ProviderKind::from_provider(profile.provider_name())?;
        ensure!(
            kind != ProviderKind::Noop,
            "offline provider cannot import keys"
        );
        let endpoint = profile
            .endpoint
            .as_deref()
            .map(str::trim)
            .or_else(|| kind.default_endpoint())
            .context("set an explicit endpoint")?;
        entries.push(Entry {
            endpoint: endpoint.into(),
            account,
            secret: secret.into(),
        });
    }
    if general {
        super::configuration::validate_replacement(value)?;
    } else {
        let normalized = if value.is_array() {
            serde_json::json!({"providers":value})
        } else {
            value.clone()
        };
        let mut normalized = normalized;
        if let Some(map) = normalized.as_object_mut() {
            if let Some(version) = map.remove("schema_version") {
                ensure!(version == 1, "unsupported profile version");
            }
        }
        let profiles: ProviderProfiles =
            serde_json::from_value(normalized).map_err(|_| anyhow!("invalid profiles"))?;
        profiles.validate()?;
    }
    Ok(entries)
}

fn has_literal(value: &Value) -> bool {
    match value {
        Value::Object(map) => map.iter().any(|(k, v)| {
            k.rsplit('.')
                .next()
                .is_some_and(|part| part.eq_ignore_ascii_case("api_key"))
                || has_literal(v)
        }),
        Value::Array(values) => values.iter().any(has_literal),
        _ => false,
    }
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

fn stage(dir: &Path, text: &str) -> Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    Ok(file)
}

pub fn run(
    command: Command,
    config: Option<&Path>,
    profiles: Option<&Path>,
    store: &dyn ImportStore,
) -> Result<()> {
    let Command::Migrate {
        apply,
        rollback,
        consent,
        ..
    } = command
    else {
        bail!("expected migration command")
    };
    ensure!(
        !(apply || rollback) || consent,
        "explicit --consent required"
    );
    let (path, general) = match (config, profiles) {
        (Some(p), None) => (p, true),
        (None, Some(p)) => (p, false),
        _ => bail!("specify exactly one --config or --providers-config file"),
    };
    let format = if general {
        Format::general(path)?
    } else {
        Format::Yaml
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let receipt = path.with_added_extension("llm-guard-import");
    let metadata = fs::symlink_metadata(path)?;
    ensure!(
        metadata.is_file() && metadata.nlink() == 1,
        "choose a regular configuration file without links"
    );
    let mut source = File::open(path)?;
    source.try_lock().context("configuration is busy")?;
    let mut original = String::new();
    source.read_to_string(&mut original)?;
    let unchanged = || -> Result<()> {
        let now = fs::symlink_metadata(path)?;
        ensure!(
            now.is_file()
                && now.nlink() == 1
                && (now.dev(), now.ino()) == (metadata.dev(), metadata.ino())
                && fs::read(path)? == original.as_bytes(),
            "configuration changed during migration"
        );
        Ok(())
    };
    unchanged()?;
    let mut value = format.parse(&original)?;
    let (id, expected) = if rollback {
        ensure!(
            fs::symlink_metadata(&receipt)?.is_file(),
            "invalid migration record"
        );
        let record = fs::read_to_string(&receipt)?;
        let (id, hash) = record.split_once(' ').context("invalid migration record")?;
        (
            Uuid::parse_str(id)
                .context("invalid migration identifier")?
                .to_string(),
            Some(hash.to_owned()),
        )
    } else {
        (Uuid::new_v4().to_string(), None)
    };
    let committed = expected.as_deref() == Some(&digest(&original));
    let entries = plan(&mut value, general, &id, committed).map_err(|_| {
        anyhow!("invalid migration settings, check provider, endpoint and credential sources")
    })?;
    ensure!(
        !has_literal(&value),
        "unexpected literal credential outside the supported fields"
    );
    let replacement = format.render(&value)?;
    if committed {
        ensure!(replacement != original, "missing imported references");
        let staged = stage(parent, &replacement)?;
        unchanged()?;
        staged.persist(path)?;
        File::open(parent)?.sync_all()?;
        fs::remove_file(receipt)?;
        println!("Restored environment references. Set the listed api_key_env variables before use. Imported Keychain entries retained.");
        return Ok(());
    }
    ensure!(!entries.is_empty(), "no literal credentials to import");
    ensure!(
        entries.iter().all(|e| !replacement.contains(&e.secret)),
        "credential repeated elsewhere in configuration"
    );
    let cleanup = |created: &[Entry]| -> Result<()> {
        for entry in created.iter().rev() {
            store.discard(&entry.endpoint, &entry.account)?;
        }
        fs::remove_file(&receipt)?;
        Ok(())
    };
    if let Some(expected) = expected {
        ensure!(
            digest(&replacement) == expected,
            "configuration differs from migration record"
        );
        unchanged()?;
        cleanup(&entries)?;
        println!("Abandoned interrupted import. Source unchanged.");
        return Ok(());
    }
    println!(
        "{} literal api_key field(s) in {}. Replace with endpoint-bound Keychain references.",
        entries.len(),
        if general { "llm" } else { "provider profiles" }
    );
    if !apply {
        return Ok(());
    }
    let staged = stage(parent, &replacement)?;
    // The receipt identifies the sanitized replacement without storing a hash of the key.
    stage(parent, &format!("{id} {}", digest(&replacement)))?
        .persist_noclobber(&receipt)
        .context("cannot create migration record, check for an interrupted import")?;
    File::open(parent)?.sync_all()?;
    let mut created = 0;
    let result = (|| -> Result<()> {
        for e in &entries {
            store.create(&e.endpoint, &e.account, &e.secret)?;
            created += 1;
            ensure!(
                store.keychain(&e.endpoint, &e.account)? == e.secret,
                "credential verification failed"
            );
        }
        unchanged()?;
        staged.persist(path)?;
        Ok(())
    })();
    if result.is_err() {
        cleanup(&entries[..created]).context("cleanup interrupted, retry --rollback --consent")?
    }
    result?;
    File::open(parent)?.sync_all()?;
    println!("Migration committed. Keep the adjacent .llm-guard-import record for rollback.");
    Ok(())
}

#[cfg(test)]
mod tests;
