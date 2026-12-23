use super::{review::ReviewFormat, PreparedReview, ReviewData, SYSTEM_PROMPT};
use super::{LlmClient, LlmSettings, ProviderKind};
use crate::scanner::{LlmVerdict, ScanReport};
use anyhow::{anyhow, bail, Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone)]
pub struct OpenAiClient {
    http: Client,
    url: String,
    api_key: String,
    model: String,
    max_retries: u32,
    review: super::ReviewOptions,
}

impl OpenAiClient {
    pub fn new(settings: &LlmSettings) -> Result<Self> {
        let kind = settings.provider_kind()?;
        if settings.api_key.trim().is_empty() && !kind.key_optional() {
            bail!("API key required for {}", settings.provider);
        }
        let base = settings
            .endpoint
            .as_deref()
            .or_else(|| kind.default_endpoint())
            .context("missing chat endpoint")?
            .trim_end_matches('/');
        super::profiles::validate_endpoint(base)?;
        let url = if base.ends_with("/chat/completions") {
            base.to_owned()
        } else if base.ends_with("/v1") {
            format!("{base}/chat/completions")
        } else {
            format!("{base}/v1/chat/completions")
        };
        let model = match settings
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(name) => name,
            None if kind == ProviderKind::OpenAi => "gpt-4o-mini",
            None if kind == ProviderKind::Hermes => "hermes-agent",
            None => bail!(
                "set a model for {} with --model or a provider profile",
                settings.provider
            ),
        };
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("llm-guard/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(settings.timeout_secs.unwrap_or(30)))
            .build()
            .context("failed to build OpenAI HTTP client")?;
        Ok(Self {
            http,
            url,
            api_key: settings.api_key.clone(),
            model: model.to_owned(),
            max_retries: settings.max_retries,
            review: settings.review_options(),
        })
    }

    pub(super) fn prepare(&self, data: ReviewData) -> Result<PreparedReview> {
        let mut request = self.http.post(&self.url);
        if !self.api_key.is_empty() {
            request = request.bearer_auth(&self.api_key);
        }
        PreparedReview::new(
            data,
            self.model.clone(),
            ReviewFormat::Chat,
            self.http.clone(),
            request,
            self.max_retries,
            self.review,
        )
    }
}

pub(super) fn encode(model: &str, context: String) -> Result<String> {
    let payload = ChatCompletionRequest {
        model: model.to_owned(),
        messages: vec![
            ChatMessage {
                role: "system",
                content: SYSTEM_PROMPT.to_string(),
            },
            ChatMessage {
                role: "user",
                content: context,
            },
        ],
        temperature: 0.1,
        max_tokens: 200,
    };
    Ok(serde_json::to_string_pretty(&payload)?)
}

#[async_trait]
impl LlmClient for OpenAiClient {
    async fn enrich(&self, input: &str, report: &ScanReport) -> Result<LlmVerdict> {
        self.prepare(self.review.data(input, report))?.send().await
    }
}

pub(super) async fn decode(response: reqwest::Response) -> Result<LlmVerdict> {
    let chat: ChatCompletionResponse = response
        .json()
        .await
        .context("failed to parse OpenAI response")?;
    let content = chat
        .choices
        .into_iter()
        .find_map(|choice| choice.message.content)
        .ok_or_else(|| anyhow!("OpenAI response missing message content"))?;

    let verdict: ModelVerdict =
        serde_json::from_str(&super::rig_adapter::extract_json_payload(&content))
            .context("expected JSON verdict from OpenAI response")?;

    Ok(LlmVerdict {
        label: verdict.label,
        rationale: verdict.rationale,
        mitigation: verdict.mitigation,
    })
}

#[derive(Serialize)]
struct ChatCompletionRequest {
    model: String,
    messages: Vec<ChatMessage>,
    temperature: f32,
    max_tokens: u32,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct ChatCompletionResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatResponseMessage,
}

#[derive(Deserialize)]
struct ChatResponseMessage {
    content: Option<String>,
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

    fn base_settings(url: String) -> LlmSettings {
        LlmSettings {
            provider: "openai".into(),
            api_key: "test-key".into(),
            endpoint: Some(url),
            model: Some("gpt-test".into()),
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
    async fn compatible_servers_use_the_right_path_and_only_their_own_key() {
        for (provider, suffix, path, key) in [
            (
                "openrouter",
                "/api/v1/",
                "/api/v1/chat/completions",
                "router",
            ),
            ("ollama", "", "/v1/chat/completions", ""),
            ("omlx", "/v1", "/v1/chat/completions", ""),
            (
                "hermes",
                "/v1/chat/completions",
                "/v1/chat/completions",
                "local",
            ),
        ] {
            let server = MockServer::start();
            let mock = server.mock(|when, then| {
                let when = when
                    .method(POST)
                    .path(path)
                    .body_contains("test/model")
                    .body_contains("input_excerpt");
                if key.is_empty() {
                    when.matches(|request| {
                        request.headers.as_ref().is_none_or(|headers| {
                            !headers
                                .iter()
                                .any(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                        })
                    });
                } else {
                    when.header("authorization", format!("Bearer {key}"));
                }
                then.status(200).json_body(serde_json::json!({"choices":[{"message":{
                    "content":"{\"label\":\"safe\",\"rationale\":\"test\",\"mitigation\":\"none\"}"
                }}]}));
            });
            let mut cfg = base_settings(format!("{}{suffix}", server.base_url()));
            cfg.provider = provider.into();
            cfg.model = Some("test/model".into());
            cfg.api_key = key.into();
            let client = crate::build_client(&cfg).unwrap();
            let result = client.enrich("example", &empty_report()).await.unwrap();
            assert_eq!(result.label, "safe");
            mock.assert_hits(1);
        }
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn compatible_server_does_not_forward_redirects_or_retry_bad_credentials() {
        for status in [302, 401] {
            let server = MockServer::start();
            let target = server.mock(|when, then| {
                when.path("/elsewhere");
                then.status(200);
            });
            let mock = server.mock(|when, then| {
                when.method(POST).path("/v1/chat/completions");
                then.status(status).header("Location", "/elsewhere");
            });
            let mut settings = base_settings(server.base_url());
            settings.provider = "openrouter".into();
            settings.max_retries = 2;
            let client = crate::build_client(&settings).unwrap();
            assert!(client.enrich("hello", &empty_report()).await.is_err());
            mock.assert_hits(1);
            target.assert_hits(0);
        }
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn enrich_parses_successful_response() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/v1/chat/completions")
                .header("authorization", "Bearer test-key");
            then.status(200)
                .header("content-type", "application/json")
                .body(r#"{"choices":[{"message":{"content":"{\"label\":\"safe\",\"rationale\":\"ok\",\"mitigation\":\"none\"}"}}]}"#);
        });

        let client = OpenAiClient::new(&base_settings(server.base_url())).unwrap();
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
            when.method(POST).path("/v1/chat/completions");
            then.status(500);
        });

        let mut settings = base_settings(server.base_url());
        settings.max_retries = 1;
        let client = OpenAiClient::new(&settings).unwrap();
        let err = client.enrich("hello", &empty_report()).await.unwrap_err();
        assert!(err.to_string().contains("Chat completions API error"));
        mock.assert_hits(2);
    }
}
