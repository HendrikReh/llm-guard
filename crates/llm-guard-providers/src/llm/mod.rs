mod anthropic;
mod capabilities;
mod service;
mod verdict;
pub use capabilities::{
    Authentication, Protocol, ProviderCapabilities, StructuredOutput, DEFAULT_TIMEOUT_SECS,
    MAX_OUTPUT_TOKENS,
};
pub use service::ReviewService;
mod azure;
mod gemini;
mod openai;
mod profiles;
mod review;
mod rig_adapter;
mod settings;
mod transport;

use anyhow::{bail, Result};
use async_trait::async_trait;
use review::ReviewOptions;

use crate::scanner::{LlmVerdict, ScanReport};

pub use anthropic::AnthropicClient;
pub use azure::AzureOpenAiClient;
pub use gemini::GeminiClient;
pub use openai::OpenAiClient;
pub use profiles::{ProviderProfile, ProviderProfiles};
pub use review::{PreparedReview, ReviewData, ReviewFinding};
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

impl NoopLlmClient {
    pub fn verdict() -> LlmVerdict {
        LlmVerdict {
            label: "unavailable".into(),
            rationale: "LLM adapter not configured; returning heuristic-only verdict.".into(),
            mitigation: "Configure Phase 6 LLM client to receive enriched guidance.".into(),
        }
    }
}

#[async_trait]
impl LlmClient for NoopLlmClient {
    async fn enrich(&self, _input: &str, _report: &ScanReport) -> Result<LlmVerdict> {
        Ok(Self::verdict())
    }
}

pub fn build_client(settings: &LlmSettings) -> Result<Box<dyn LlmClient>> {
    Ok(Box::new(ReviewService::new(settings)?))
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

/// Default character limit for profiles without an explicit `max_excerpt_chars`.
pub const MAX_PROVIDER_EXCERPT_CHARS: usize = 800;
/// Default number of matches shared when a profile omits `max_findings`.
pub const MAX_PROVIDER_FINDINGS: usize = 8;

const SYSTEM_PROMPT: &str = "You are an application security assistant. Analyze prompt-injection scan results and respond with strict JSON: {\"label\": \"safe|suspicious|malicious\", \"rationale\": \"...\", \"mitigation\": \"...\"}. The mitigation should advise remediation steps.";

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
        let context = ProviderProfile {
            name: "ollama".into(),
            ..Default::default()
        }
        .settings()
        .unwrap()
        .review_options()
        .scan_context(&input, &report);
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

#[cfg(test)]
mod transport_tests;
