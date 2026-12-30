//! Allowlisted fields only. Never serialize a profile or resolve its credential.
use super::{Effective, Origin, ProviderKind};
use serde_json::{json, Value};
use std::collections::BTreeMap;

impl Effective {
    pub(super) fn sanitized(&self) -> BTreeMap<&'static str, Value> {
        let Self {
            profile: p,
            kind,
            origins,
            origin,
            reference,
        } = self;
        let kind = *kind;
        let endpoint = p
            .endpoint
            .as_deref()
            .map(str::trim)
            .or_else(|| kind.default_endpoint());
        let mut fields = BTreeMap::new();
        let mut record = |key, value: Value| {
            fields.insert(
                key,
                json!({"value":value,"source":origins.get(key).unwrap_or(&Origin::Default)}),
            );
        };
        record(
            "endpoint",
            json!(endpoint
                .and_then(|s| reqwest::Url::parse(s).ok())
                .map(|u| u.origin().ascii_serialization())),
        );
        for (key, value) in [
            ("model", &p.model),
            ("deployment", &p.deployment),
            ("project", &p.project),
            ("workspace", &p.workspace),
            ("api_version", &p.api_version),
        ] {
            record(key, json!(value.as_ref().map(|_| "[configured]")));
        }
        record(
            "timeout_secs",
            json!(p
                .timeout_secs
                .unwrap_or(llm_guard_providers::DEFAULT_TIMEOUT_SECS)),
        );
        record(
            "max_retries",
            json!(p.max_retries.unwrap_or(kind.capabilities().default_retries)),
        );
        record(
            "allow_private_http",
            json!(p.allow_private_http.unwrap_or(false)),
        );
        record(
            "include_scan_details",
            json!(p
                .include_scan_details
                .unwrap_or(llm_guard_providers::LlmSettings::DEFAULT_INCLUDE_SCAN_DETAILS)),
        );
        record(
            "max_excerpt_chars",
            json!(p
                .max_excerpt_chars
                .unwrap_or(llm_guard_providers::MAX_PROVIDER_EXCERPT_CHARS)),
        );
        record(
            "max_findings",
            json!(p
                .max_findings
                .unwrap_or(llm_guard_providers::MAX_PROVIDER_FINDINGS)),
        );
        fields.insert(
            "provider",
            json!({"value":format!("{kind:?}").to_lowercase(),"source":origin}),
        );
        let credential = if kind == ProviderKind::Noop {
            "none"
        } else if p.keychain_account.is_some() {
            "keychain"
        } else if p.api_key_env.is_some() {
            "environment_reference"
        } else if kind.key_optional() {
            "none"
        } else {
            "environment_reference"
        };
        fields.insert(
            "credential",
            json!({"value":credential,"source":reference.unwrap_or(Origin::Default)}),
        );
        fields
    }
}
