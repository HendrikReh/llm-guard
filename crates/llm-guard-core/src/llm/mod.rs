mod anthropic;
mod azure;
mod gemini;
mod openai;
mod profiles;
mod rig_adapter;
mod settings;

use anyhow::{bail, Result};
use async_trait::async_trait;

use crate::scanner::{LlmVerdict, ScanReport};

pub use anthropic::AnthropicClient;
pub use azure::AzureOpenAiClient;
pub use gemini::GeminiClient;
pub use openai::OpenAiClient;
pub use profiles::{ProviderProfile, ProviderProfiles};
pub use settings::LlmSettings;

/// Client abstraction for invoking large language models to enrich scan results.
#[async_trait]
pub trait LlmClient: Send + Sync {
    /// Produce a verdict/rationale given the original input and heuristic scan report.
    async fn enrich(&self, input: &str, report: &ScanReport) -> Result<LlmVerdict>;
}

/// Placeholder implementation used until a concrete adapter is wired in.
#[derive(Debug, Default, Clone)]
pub struct NoopLlmClient;

#[async_trait]
impl LlmClient for NoopLlmClient {
    async fn enrich(&self, _input: &str, _report: &ScanReport) -> Result<LlmVerdict> {
        Ok(LlmVerdict {
            label: "unavailable".into(),
            rationale: "LLM adapter not configured; returning heuristic-only verdict.".into(),
            mitigation: "Configure Phase 6 LLM client to receive enriched guidance.".into(),
        })
    }
}

pub fn build_client(settings: &LlmSettings) -> Result<Box<dyn LlmClient>> {
    let kind = ProviderKind::from_provider(settings.provider.trim())?;
    if let Some(endpoint) = &settings.endpoint {
        profiles::validate_endpoint(endpoint)?;
    }
    match kind {
        ProviderKind::OpenRouter
        | ProviderKind::Ollama
        | ProviderKind::Omlx
        | ProviderKind::Hermes => Ok(Box::new(OpenAiClient::new(settings)?)),
        ProviderKind::Noop => Ok(Box::new(NoopLlmClient)),
        ProviderKind::Gemini => {
            // Use standalone Gemini client to avoid rig deserialization issues
            Ok(Box::new(GeminiClient::new(settings)?))
        }
        ProviderKind::Rig => {
            bail!("Select a specific rig-enabled provider (e.g. openai) in LLM_GUARD_PROVIDER")
        }
        other => rig_adapter::RigLlmClient::for_kind(other, settings),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderKind {
    Noop,
    OpenAi,
    OpenRouter,
    Ollama,
    Omlx,
    Hermes,
    Azure,
    Anthropic,
    Gemini,
    Rig,
}

impl ProviderKind {
    pub fn key_optional(self) -> bool {
        matches!(self, Self::Noop | Self::Ollama | Self::Omlx | Self::Hermes)
    }

    pub fn default_endpoint(self) -> Option<&'static str> {
        Some(match self {
            Self::OpenRouter => "https://openrouter.ai/api/v1",
            Self::Ollama => "http://127.0.0.1:11434/v1",
            Self::Omlx => "http://127.0.0.1:8000/v1",
            Self::Hermes => "http://127.0.0.1:8642/v1",
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com",
            Self::Gemini => "https://generativelanguage.googleapis.com",
            _ => return None,
        })
    }

    pub fn from_provider(name: &str) -> Result<Self> {
        match name.to_ascii_lowercase().as_str() {
            "noop" => Ok(ProviderKind::Noop),
            "openai" | "open-ai" => Ok(ProviderKind::OpenAi),
            "openrouter" | "open-router" => Ok(Self::OpenRouter),
            "ollama" => Ok(Self::Ollama),
            "omlx" | "olmx" => Ok(Self::Omlx),
            "hermes" | "hermes-agent" => Ok(Self::Hermes),
            "azure" | "azure-openai" => Ok(ProviderKind::Azure),
            "anthropic" | "claude" => Ok(ProviderKind::Anthropic),
            "gemini" | "google" | "google-gemini" => Ok(ProviderKind::Gemini),
            "rig" | "rag" => Ok(ProviderKind::Rig),
            other => bail!("unsupported LLM provider `{}`", other),
        }
    }
}

/// Maximum number of characters shared from the start of the masked input.
pub const MAX_PROVIDER_EXCERPT_CHARS: usize = 800;
/// Maximum number of matches whose metadata is shared with a provider.
pub const MAX_PROVIDER_FINDINGS: usize = 8;

/// Serializing full findings would include text from beyond the excerpt limit.
fn scan_context(input: &str, report: &ScanReport) -> String {
    let excerpt: String = crate::privacy::mask_sensitive(input)
        .chars()
        .take(MAX_PROVIDER_EXCERPT_CHARS)
        .collect();
    let findings: Vec<_> = report
        .findings
        .iter()
        .take(MAX_PROVIDER_FINDINGS)
        .map(|finding| {
            serde_json::json!({
                "rule_id": finding.rule_id.chars().take(64).collect::<String>(),
                "span": finding.span,
                "weight": finding.weight,
            })
        })
        .collect();
    serde_json::json!({
        "input_excerpt": excerpt,
        "score": report.risk_score,
        "risk_band": report.risk_band,
        "top_findings": findings,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{Finding, ScoreBreakdown};

    #[test]
    fn provider_context_limits_text_and_omits_finding_excerpts() {
        let input = format!(
            "email@example.org token: Bearer secret.token password='private phrase' {}outside",
            "🦀".repeat(800)
        );
        let finding = Finding {
            rule_id: "CODE_TEST".into(),
            span: (3200, 3205),
            excerpt: "private excerpt".into(),
            weight: 20.0,
        };
        let report = ScanReport::new(
            40.0,
            vec![finding; 10],
            825,
            None,
            ScoreBreakdown::default(),
        );
        let context = scan_context(&input, &report);
        assert!(!context.contains("email@example.org"));
        assert!(!context.contains("secret.token"));
        assert!(!context.contains("phrase"));
        assert!(!context.contains("outside"));
        assert!(!context.contains("private excerpt"));
        let value: serde_json::Value = serde_json::from_str(&context).unwrap();
        assert_eq!(
            value["input_excerpt"].as_str().unwrap().chars().count(),
            800
        );
        assert_eq!(value["top_findings"].as_array().unwrap().len(), 8);
        assert_eq!(value["top_findings"][0]["rule_id"], "CODE_TEST");
    }
}
