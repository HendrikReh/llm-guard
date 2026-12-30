use super::{review::ReviewFormat, PreparedReview, ReviewData, SYSTEM_PROMPT};
use super::{LlmClient, LlmSettings};
use crate::scanner::{LlmVerdict, ScanReport};
use anyhow::{anyhow, bail, Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct GeminiClient {
    http: Client,
    url: String,
    model: String,
    api_key: String,
    max_retries: u32,
    review: super::ReviewOptions,
}

impl std::fmt::Debug for GeminiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeminiClient")
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

impl GeminiClient {
    pub fn new(settings: &LlmSettings) -> Result<Self> {
        if settings.api_key.trim().is_empty() {
            bail!("Gemini API key must be provided via LLM_GUARD_API_KEY");
        }
        let caps = super::ProviderKind::Gemini.capabilities();
        let base = settings
            .endpoint
            .as_deref()
            .or(caps.endpoint)
            .context("missing Gemini endpoint")?;
        let model = settings
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(caps.model)
            .context("missing Gemini model")?
            .to_owned();
        let mut url = reqwest::Url::parse(base)?;
        url.path_segments_mut()
            .map_err(|_| anyhow!("invalid Gemini URL"))?
            .pop_if_empty()
            .extend(["v1beta", "models", &format!("{model}:generateContent")]);
        let url = url.to_string();
        let http = super::transport::client(settings)?;
        Ok(Self {
            http,
            url,
            model,
            api_key: settings.api_key.clone(),
            max_retries: settings.max_retries,
            review: settings.review_options(),
        })
    }

    pub(super) fn prepare(&self, data: ReviewData) -> Result<PreparedReview> {
        let request = super::ProviderKind::Gemini
            .capabilities()
            .auth
            .apply(self.http.post(&self.url), &self.api_key);
        PreparedReview::new(
            data,
            self.model.clone(),
            ReviewFormat::Gemini,
            self.http.clone(),
            request,
            self.max_retries,
            self.review,
        )
    }
}

pub(super) fn encode(context: String) -> Result<String> {
    let payload = GeminiRequest {
        contents: vec![GeminiRequestContent {
            role: "user".into(),
            parts: vec![GeminiRequestPart {
                text: Some(format!("{SYSTEM_PROMPT}\n\n{context}")),
            }],
        }],
        generation_config: Some(GeminiGenerationConfig {
            max_output_tokens: super::MAX_OUTPUT_TOKENS,
            response_mime_type: "application/json".to_string(),
        }),
    };
    Ok(serde_json::to_string_pretty(&payload)?)
}

#[async_trait]
impl LlmClient for GeminiClient {
    async fn enrich(&self, input: &str, report: &ScanReport) -> Result<LlmVerdict> {
        self.prepare(self.review.data(input, report))?.send().await
    }
}

pub(super) fn decode(response: &[u8]) -> Result<LlmVerdict> {
    let message: GeminiResponse =
        serde_json::from_slice(response).context("failed to parse Gemini response")?;

    anyhow::ensure!(message.error.is_none(), "provider returned an error");
    let content = message
        .candidates
        .into_iter()
        .filter(|candidate| {
            candidate
                .content
                .role
                .as_deref()
                .is_none_or(|role| role == "model")
        })
        .flat_map(|candidate| candidate.content.parts)
        .filter(|part| !part.thought)
        .filter_map(|part| part.text)
        .next()
        .ok_or_else(|| anyhow!("Gemini response missing message content"))?;

    super::verdict::decode(&content)
}

#[derive(Serialize)]
struct GeminiRequest {
    contents: Vec<GeminiRequestContent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "generationConfig")]
    generation_config: Option<GeminiGenerationConfig>,
}

#[derive(Serialize)]
struct GeminiGenerationConfig {
    #[serde(rename = "maxOutputTokens")]
    max_output_tokens: u64,
    #[serde(rename = "responseMimeType")]
    response_mime_type: String,
}

#[derive(Serialize)]
struct GeminiRequestContent {
    role: String,
    parts: Vec<GeminiRequestPart>,
}

#[derive(Serialize)]
struct GeminiRequestPart {
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct GeminiResponse {
    error: Option<serde::de::IgnoredAny>,
    candidates: Vec<GeminiCandidate>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    content: GeminiResponseContent,
}

#[derive(Deserialize)]
struct GeminiResponseContent {
    role: Option<String>,
    parts: Vec<GeminiResponsePart>,
}

#[derive(Deserialize)]
struct GeminiResponsePart {
    #[serde(default)]
    thought: bool,
    #[serde(default)]
    text: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::settings::LlmSettings;
    use crate::scanner::{RiskThresholds, ScanReport, ScoreBreakdown};
    use httpmock::prelude::*;
    use serde_json::json;

    fn base_settings(url: String) -> LlmSettings {
        LlmSettings {
            provider: "gemini".into(),
            api_key: "test-key".into(),
            endpoint: Some(url),
            model: Some("gemini-test".into()),
            deployment: None,
            project: None,
            workspace: None,
            private_http_endpoint: None,
            timeout_secs: Some(5),
            max_retries: 0,
            include_scan_details: true,
            max_excerpt_chars: crate::llm::MAX_PROVIDER_EXCERPT_CHARS,
            max_findings: crate::llm::MAX_PROVIDER_FINDINGS,
            api_version: None,
        }
    }

    fn empty_report() -> ScanReport {
        ScanReport::from_breakdown(
            vec![],
            0,
            None,
            ScoreBreakdown::default(),
            &RiskThresholds::default(),
        )
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn enrich_parses_successful_response() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/v1beta/models/gemini-test:generateContent")
                .header("x-goog-api-key", "test-key");
            then.status(200)
                .header("content-type", "application/json")
                .json_body(json!({
                    "candidates": [
                        {
                            "content": {
                                "role": "model",
                                "parts": [
                                    {"text": "{\"label\":\"safe\",\"rationale\":\"ok\",\"mitigation\":\"none\"}"}
                                ]
                            }
                        }
                    ]
                }));
        });

        let client = GeminiClient::new(&base_settings(server.base_url())).unwrap();
        let verdict = client.enrich("hello", &empty_report()).await.unwrap();
        assert_eq!(verdict.label, "safe");
        assert_eq!(verdict.rationale, "ok");
        assert_eq!(verdict.mitigation, "none");
        mock.assert();
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn retries_on_failure() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/v1beta/models/gemini-test:generateContent")
                .header("x-goog-api-key", "test-key");
            then.status(500);
        });

        let mut settings = base_settings(server.base_url());
        settings.max_retries = 1;
        let client = GeminiClient::new(&settings).unwrap();
        let err = client.enrich("hello", &empty_report()).await.unwrap_err();
        assert!(err.to_string().contains("Gemini API error"));
        mock.assert_calls(2);
    }
}
