use anyhow::{Context, Result};
use std::collections::HashMap;

/// Environment-driven configuration required for LLM adapters.
#[derive(Clone, PartialEq, Eq)]
pub struct LlmSettings {
    pub provider: String,
    pub api_key: String,
    pub endpoint: Option<String>,
    /// Exact profile URL approved for private-network HTTP, if any.
    pub private_http_endpoint: Option<String>,
    pub model: Option<String>,
    pub deployment: Option<String>,
    pub project: Option<String>,
    pub workspace: Option<String>,
    pub timeout_secs: Option<u64>,
    pub max_retries: u32,
    /// Whether this profile shares scan metadata alongside the masked excerpt.
    pub include_scan_details: bool,
    /// Character limit applied after masking and to edits in the preview.
    pub max_excerpt_chars: usize,
    /// Maximum number of findings to share when scan details are included.
    pub max_findings: usize,
    pub api_version: Option<String>,
}

impl std::fmt::Debug for LlmSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmSettings")
            .field("provider", &self.provider_kind().ok())
            .field("timeout_secs", &self.timeout_secs)
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

impl LlmSettings {
    pub const DEFAULT_INCLUDE_SCAN_DETAILS: bool = true;

    const PROVIDER_ENV: &'static str = "LLM_GUARD_PROVIDER";
    const API_KEY_ENV: &'static str = "LLM_GUARD_API_KEY";
    const ENDPOINT_ENV: &'static str = "LLM_GUARD_ENDPOINT";
    const MODEL_ENV: &'static str = "LLM_GUARD_MODEL";
    const DEPLOYMENT_ENV: &'static str = "LLM_GUARD_DEPLOYMENT";
    const PROJECT_ENV: &'static str = "LLM_GUARD_PROJECT";
    const WORKSPACE_ENV: &'static str = "LLM_GUARD_WORKSPACE";
    const TIMEOUT_ENV: &'static str = "LLM_GUARD_TIMEOUT_SECS";
    const RETRIES_ENV: &'static str = "LLM_GUARD_MAX_RETRIES";
    const API_VERSION_ENV: &'static str = "LLM_GUARD_API_VERSION";

    pub fn provider_kind(&self) -> Result<super::ProviderKind> {
        super::ProviderKind::from_provider(&self.provider)
    }

    /// Load settings from environment variables.
    ///
    /// * `LLM_GUARD_PROVIDER` — Explicit provider identifier.
    /// * `LLM_GUARD_API_KEY`  — API key/token (optional for local servers).
    /// * `LLM_GUARD_ENDPOINT` — Optional custom endpoint/base URL.
    pub fn from_env() -> Result<Self> {
        let mut vars = Self::environment();
        if vars.get(Self::PROVIDER_ENV).is_some_and(|name| {
            super::ProviderKind::from_provider(name.trim()).is_ok_and(|kind| !kind.key_optional())
        }) {
            if let Ok(value) = std::env::var(Self::API_KEY_ENV) {
                vars.insert(Self::API_KEY_ENV.into(), value);
            }
        }
        Self::from_map(vars)
    }

    // No blanket environment snapshot. Read credentials only after selection.
    pub(super) fn environment() -> HashMap<String, String> {
        [
            Self::PROVIDER_ENV,
            Self::ENDPOINT_ENV,
            Self::MODEL_ENV,
            Self::DEPLOYMENT_ENV,
            Self::PROJECT_ENV,
            Self::WORKSPACE_ENV,
            Self::TIMEOUT_ENV,
            Self::RETRIES_ENV,
            Self::API_VERSION_ENV,
        ]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok().map(|value| (name.into(), value)))
        .collect()
    }

    pub(super) fn from_map(vars: HashMap<String, String>) -> Result<Self> {
        Self::from_map_with_policy(vars, None)?.require_credential()
    }

    pub(super) fn require_credential(self) -> Result<Self> {
        anyhow::ensure!(
            !self.api_key.is_empty() || self.provider_kind()?.key_optional(),
            "set {} or configure an API key for {}",
            Self::API_KEY_ENV,
            self.provider
        );
        anyhow::ensure!(
            !self.api_key.contains(char::is_control),
            "invalid credential"
        );
        Ok(self)
    }

    pub(super) fn from_map_with_policy(
        vars: HashMap<String, String>,
        private_http_endpoint: Option<String>,
    ) -> Result<Self> {
        let get_trimmed = |key: &str| -> Option<String> {
            vars.get(key)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty())
                .map(|v| v.to_string())
        };
        let provider = vars
            .get(Self::PROVIDER_ENV)
            .map(|v| v.trim())
            .filter(|v| !v.is_empty())
            .map(|v| v.to_string())
            .context("select a provider with LLM_GUARD_PROVIDER")?;
        let api_key = get_trimmed(Self::API_KEY_ENV).unwrap_or_default();
        let kind = super::ProviderKind::from_provider(&provider)?;
        let endpoint = get_trimmed(Self::ENDPOINT_ENV);
        let model = get_trimmed(Self::MODEL_ENV);
        let deployment = get_trimmed(Self::DEPLOYMENT_ENV);
        let project = get_trimmed(Self::PROJECT_ENV);
        let workspace = get_trimmed(Self::WORKSPACE_ENV);
        let timeout_secs = get_trimmed(Self::TIMEOUT_ENV)
            .map(|v| v.parse::<u64>())
            .transpose()
            .context("invalid LLM timeout")?;
        let max_retries = get_trimmed(Self::RETRIES_ENV)
            .map(|v| v.parse::<u32>())
            .transpose()
            .context("invalid LLM retry count")?
            .unwrap_or(if kind == super::ProviderKind::Hermes {
                0
            } else {
                super::transport::MAX_RETRIES
            });
        anyhow::ensure!(timeout_secs != Some(0), "timeout_secs must be positive");
        let api_version = get_trimmed(Self::API_VERSION_ENV);

        let settings = Self {
            private_http_endpoint,
            provider,
            api_key,
            endpoint,
            model,
            deployment,
            project,
            workspace,
            timeout_secs,
            max_retries,
            include_scan_details: Self::DEFAULT_INCLUDE_SCAN_DETAILS,
            max_excerpt_chars: super::MAX_PROVIDER_EXCERPT_CHARS,
            max_findings: super::MAX_PROVIDER_FINDINGS,
            api_version,
        };
        super::transport::validate(&settings)?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use once_cell::sync::Lazy;
    use proptest::prelude::*;
    use std::collections::HashMap;
    use std::env;
    use std::sync::Mutex;

    static ENV_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

    fn with_env_lock<F: FnOnce()>(func: F) {
        let _guard = ENV_LOCK.lock().unwrap();
        func();
    }

    #[test]
    fn hermes_defaults_after_trimming_in_environment_constructor() {
        with_env_lock(|| {
            let keys = [
                LlmSettings::PROVIDER_ENV,
                LlmSettings::RETRIES_ENV,
                LlmSettings::ENDPOINT_ENV,
                LlmSettings::TIMEOUT_ENV,
            ];
            let saved = keys.map(env::var_os);
            env::set_var(keys[0], " hermes-agent ");
            env::set_var(keys[2], " ");
            env::set_var(keys[3], " ");
            for retries in ["", "  ", "0", "1", "2"] {
                env::set_var(keys[1], retries);
                let settings = LlmSettings::from_env().unwrap();
                assert_eq!(settings.max_retries, retries.parse().unwrap_or(0));
            }
            env::remove_var(keys[1]);
            assert_eq!(LlmSettings::from_env().unwrap().max_retries, 0);
            for (key, value) in keys.into_iter().zip(saved) {
                if let Some(value) = value {
                    env::set_var(key, value)
                } else {
                    env::remove_var(key)
                }
            }
        });
    }

    #[test]
    fn debug_omits_credentials_and_free_text() {
        use crate::llm::{AnthropicClient, AzureOpenAiClient, GeminiClient};

        let settings = LlmSettings::from_map(HashMap::from([
            (LlmSettings::PROVIDER_ENV.into(), "azure".into()),
            (LlmSettings::API_KEY_ENV.into(), "secret-sentinel".into()),
            (LlmSettings::MODEL_ENV.into(), "model-sentinel".into()),
            (
                LlmSettings::ENDPOINT_ENV.into(),
                "https://example.invalid/path-sentinel".into(),
            ),
        ]))
        .unwrap();
        let anthropic = AnthropicClient::new(&settings).unwrap();
        let azure = AzureOpenAiClient::new(&settings).unwrap();
        let gemini = GeminiClient::new(&settings).unwrap();
        for value in [
            &settings as &dyn std::fmt::Debug,
            &anthropic,
            &azure,
            &gemini,
        ] {
            assert!(!format!("{value:#?}").contains("sentinel"));
        }
    }

    #[test]
    fn missing_provider_does_not_select_a_remote_service() {
        let vars = HashMap::from([(LlmSettings::API_KEY_ENV.to_string(), "synthetic".into())]);
        assert!(LlmSettings::from_map(vars).is_err());
    }

    #[test]
    fn errors_when_api_key_missing() {
        with_env_lock(|| {
            env::set_var(LlmSettings::PROVIDER_ENV, "openai");
            env::remove_var(LlmSettings::API_KEY_ENV);
            let err = LlmSettings::from_env().expect_err("missing API key should error");
            assert!(err.to_string().contains(LlmSettings::API_KEY_ENV));
        });
    }

    #[test]
    fn noop_provider_allows_missing_key() {
        with_env_lock(|| {
            env::set_var(LlmSettings::PROVIDER_ENV, "noop");
            env::remove_var(LlmSettings::API_KEY_ENV);
            env::remove_var(LlmSettings::TIMEOUT_ENV);
            env::remove_var(LlmSettings::RETRIES_ENV);
            env::remove_var(LlmSettings::API_VERSION_ENV);
            env::remove_var(LlmSettings::DEPLOYMENT_ENV);
            env::remove_var(LlmSettings::PROJECT_ENV);
            env::remove_var(LlmSettings::WORKSPACE_ENV);
            let settings = LlmSettings::from_env().expect("noop should not require key");
            assert_eq!(settings.provider, "noop");
            assert!(settings.api_key.is_empty());
            assert!(settings.deployment.is_none());
            assert!(settings.project.is_none());
            assert!(settings.workspace.is_none());
        });
    }

    #[test]
    fn parses_timeout_and_retries() {
        with_env_lock(|| {
            env::set_var(LlmSettings::PROVIDER_ENV, "openai");
            env::set_var(LlmSettings::API_KEY_ENV, "secret");
            env::set_var(LlmSettings::TIMEOUT_ENV, "45");
            env::set_var(LlmSettings::RETRIES_ENV, "2");
            env::set_var(LlmSettings::API_VERSION_ENV, "2024-07-01");
            env::set_var(LlmSettings::DEPLOYMENT_ENV, "deployment");
            env::set_var(LlmSettings::PROJECT_ENV, "project");
            env::set_var(LlmSettings::WORKSPACE_ENV, "workspace");
            let settings = LlmSettings::from_env().expect("should parse timeout/retries");
            assert_eq!(settings.timeout_secs, Some(45));
            assert_eq!(settings.max_retries, 2);
            assert_eq!(settings.api_version.as_deref(), Some("2024-07-01"));
            assert_eq!(settings.deployment.as_deref(), Some("deployment"));
            assert_eq!(settings.project.as_deref(), Some("project"));
            assert_eq!(settings.workspace.as_deref(), Some("workspace"));
            env::remove_var(LlmSettings::TIMEOUT_ENV);
            env::remove_var(LlmSettings::RETRIES_ENV);
            env::remove_var(LlmSettings::API_VERSION_ENV);
            env::remove_var(LlmSettings::DEPLOYMENT_ENV);
            env::remove_var(LlmSettings::PROJECT_ENV);
            env::remove_var(LlmSettings::WORKSPACE_ENV);
        });
    }

    fn trimmed_string() -> impl Strategy<Value = String> {
        proptest::string::string_regex("[A-Za-z0-9 _\\-]{1,24}").unwrap()
    }

    proptest! {
        #[test]
        fn from_map_trims_values_and_defaults(
            provider in prop_oneof![
                Just("openai".to_string()),
                Just("anthropic".to_string()),
                Just("gemini".to_string()),
                Just("noop".to_string()),
            ],
            api_key in proptest::option::of(trimmed_string()),
            endpoint in proptest::option::of(Just("https://example.org".to_owned())),
            model in proptest::option::of(trimmed_string()),
            timeout in proptest::option::of(1u64..120u64),
            retries in proptest::option::of(0u32..3u32)
        ) {
            let mut vars = HashMap::new();
            vars.insert(
                LlmSettings::PROVIDER_ENV.to_string(),
                format!("  {}  ", provider)
            );

            let trimmed_key = api_key.clone().map(|k| k.trim().to_string());
            if let Some(ref key) = trimmed_key {
                vars.insert(LlmSettings::API_KEY_ENV.to_string(), format!("  {}  ", key));
            }

            if let Some(ep) = endpoint.clone() {
                vars.insert(LlmSettings::ENDPOINT_ENV.to_string(), format!("  {}  ", ep));
            }
            if let Some(model) = model.clone() {
                vars.insert(LlmSettings::MODEL_ENV.to_string(), format!("  {}  ", model));
            }
            if let Some(t) = timeout {
                vars.insert(LlmSettings::TIMEOUT_ENV.to_string(), format!("  {}  ", t));
            }
            if let Some(r) = retries {
                vars.insert(LlmSettings::RETRIES_ENV.to_string(), format!("  {}  ", r));
            }

            let expect_error = provider != "noop"
                && trimmed_key
                    .as_ref()
                    .map(|key| key.trim().is_empty())
                    .unwrap_or(true);

            let result = LlmSettings::from_map(vars);
            if expect_error {
                prop_assert!(result.is_err());
            } else {
                let settings = result.expect("settings should parse");
                prop_assert_eq!(settings.provider, provider.trim());
                if provider == "noop" {
                    if let Some(key) = trimmed_key.clone() {
                        prop_assert_eq!(settings.api_key, key.trim());
                    } else {
                        prop_assert!(settings.api_key.is_empty());
                    }
                } else {
                    let expected_key = trimmed_key.unwrap();
                    prop_assert_eq!(settings.api_key, expected_key.trim());
                }
                let expected_endpoint = endpoint.and_then(|ep| {
                    let trimmed = ep.trim();
                    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
                });
                prop_assert_eq!(settings.endpoint.as_deref(), expected_endpoint.as_deref());

                let expected_model = model.and_then(|m| {
                    let trimmed = m.trim();
                    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
                });
                prop_assert_eq!(settings.model.as_deref(), expected_model.as_deref());
                match timeout {
                    Some(t) => prop_assert_eq!(settings.timeout_secs, Some(t)),
                    None => prop_assert!(settings.timeout_secs.is_none()),
                }
                let expected_retries = retries.unwrap_or(2);
                prop_assert_eq!(settings.max_retries, expected_retries);
            }
        }
    }
}
