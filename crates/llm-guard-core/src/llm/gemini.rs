use super::{review::ReviewFormat, PreparedReview, ReviewData, SYSTEM_PROMPT};
use super::{LlmClient, LlmSettings};
use crate::scanner::{LlmVerdict, ScanReport};
use anyhow::{anyhow, bail, Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::env;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GeminiClient {
    http: Client,
    url: String,
    model: String,
    api_key: String,
    max_retries: u32,
    review: super::ReviewOptions,
}

impl GeminiClient {
    pub fn new(settings: &LlmSettings) -> Result<Self> {
        if settings.api_key.trim().is_empty() {
            bail!("Gemini API key must be provided via LLM_GUARD_API_KEY");
        }
        let base = settings
            .endpoint
            .clone()
            .unwrap_or_else(|| "https://generativelanguage.googleapis.com".to_string());
        let model = settings
            .model
            .clone()
            .unwrap_or_else(|| "gemini-2.5-flash".to_string());
        let url = format!(
            "{}/v1beta/models/{}:generateContent",
            base.trim_end_matches('/'),
            model
        );
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("llm-guard/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(settings.timeout_secs.unwrap_or(30)))
            .build()
            .context("failed to build Gemini HTTP client")?;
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
        let request = self
            .http
            .post(&self.url)
            .header("x-goog-api-key", &self.api_key);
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

pub(super) async fn decode(response: reqwest::Response) -> Result<LlmVerdict> {
    let message: GeminiResponse = response
        .json()
        .await
        .context("failed to parse Gemini response")?;

    // Always log raw response when debug is enabled
    if debug_enabled() {
        tracing::warn!(
            "gemini raw response: {}",
            serde_json::to_string_pretty(&message).unwrap_or_default()
        );
    }

    let content = message
        .candidates
        .into_iter()
        .flat_map(|candidate| candidate.content.parts)
        .filter_map(|part| part.text)
        .next()
        .ok_or_else(|| anyhow!("Gemini response missing message content"))?;

    // Log extracted content when debug is enabled
    if debug_enabled() {
        tracing::warn!("gemini extracted content: {}", content);
    }

    let verdict: ModelVerdict =
        serde_json::from_str(&content).context("expected JSON verdict from Gemini response")?;

    Ok(LlmVerdict {
        label: verdict.label,
        rationale: verdict.rationale,
        mitigation: verdict.mitigation,
    })
}

fn debug_enabled() -> bool {
    matches!(env::var("LLM_GUARD_DEBUG"), Ok(val) if !val.is_empty() && val != "0")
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

#[derive(Deserialize, Serialize)]
struct GeminiResponse {
    candidates: Vec<GeminiCandidate>,
}

#[derive(Deserialize, Serialize)]
struct GeminiCandidate {
    content: GeminiResponseContent,
}

#[derive(Deserialize, Serialize)]
struct GeminiResponseContent {
    parts: Vec<GeminiResponsePart>,
}

#[derive(Deserialize, Serialize)]
struct GeminiResponsePart {
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct ModelVerdict {
    label: String,
    rationale: String,
    mitigation: String,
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
        mock.assert_hits(2);
    }
}
