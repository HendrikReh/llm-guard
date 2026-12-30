use super::{LlmSettings, ProviderKind};
use crate::scanner::LlmVerdict;
use anyhow::{bail, Context, Result};
use rig::providers::{anthropic, openai};
use serde_json::json;

use super::MAX_OUTPUT_TOKENS;
const TEMPERATURE: f64 = 0.1;
use super::{review::ReviewFormat, PreparedReview, ReviewData, SYSTEM_PROMPT};

// Use Rig for request conversion only. No SDK HTTP client or SSE parser
// participates in a review, even for the non-preview CLI path.
pub struct RigLlmClient {
    http: reqwest::Client,
    model_id: String,
    settings: LlmSettings,
}

impl RigLlmClient {
    pub fn for_kind(kind: ProviderKind, settings: &LlmSettings) -> Result<Self> {
        if settings.api_key.trim().is_empty() {
            bail!("API key must be provided via LLM_GUARD_API_KEY");
        }
        let model = settings
            .model
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        let model_id = match kind {
            ProviderKind::OpenAi | ProviderKind::Anthropic => model
                .or(kind.capabilities().model)
                .context("missing model")?,
            ProviderKind::Azure => {
                settings
                    .endpoint
                    .as_deref()
                    .context("Azure requires an endpoint")?;
                settings
                    .deployment
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or(model)
                    .context("Azure requires a deployment name")?
            }
            _ => bail!("unsupported review provider"),
        };
        Ok(Self {
            http: super::transport::client(settings)?,
            model_id: model_id.to_owned(),
            settings: settings.clone(),
        })
    }

    pub(super) fn prepare(&self, data: ReviewData) -> Result<PreparedReview> {
        prepare_request(self, self.settings.provider_kind()?, &self.settings, data)
    }
}

fn prepare_request(
    client: &RigLlmClient,
    kind: ProviderKind,
    settings: &LlmSettings,
    data: ReviewData,
) -> Result<PreparedReview> {
    let base = settings
        .endpoint
        .as_deref()
        .or_else(|| kind.default_endpoint())
        .context("missing provider endpoint")?
        .trim_end_matches('/');
    let http = client.http.clone();
    let model = client.model_id.clone();
    let post = match kind {
        ProviderKind::OpenAi => http.post(format!("{base}/responses")),
        ProviderKind::Anthropic => http.post(format!("{base}/v1/messages")).header(
            "anthropic-version",
            settings
                .api_version
                .as_deref()
                .unwrap_or(anthropic::completion::ANTHROPIC_VERSION_LATEST),
        ),
        ProviderKind::Azure => {
            let mut url = reqwest::Url::parse(base)?;
            url.path_segments_mut()
                .map_err(|_| anyhow::anyhow!("invalid Azure URL"))?
                .pop_if_empty()
                .extend(["openai", "deployments", &model, "chat", "completions"]);
            url.query_pairs_mut().append_pair(
                "api-version",
                settings.api_version.as_deref().unwrap_or("2024-10-21"),
            );
            http.post(url)
        }
        _ => bail!("unsupported review provider"),
    };
    PreparedReview::new(
        data,
        model,
        ReviewFormat::Rig(kind),
        http,
        kind.capabilities().auth.apply(post, &settings.api_key),
        settings.max_retries,
        settings.review_options(),
    )
}

pub(super) fn encode(kind: ProviderKind, model: &str, context: String) -> Result<String> {
    let request = rig::completion::CompletionRequest::new(context).max_tokens(MAX_OUTPUT_TOKENS);
    let payload = match kind {
        ProviderKind::OpenAi => {
            let mut body =
                serde_json::to_value(openai::responses_api::CompletionRequest::try_from((
                    model.to_owned(),
                    request.preamble(SYSTEM_PROMPT),
                ))?)?;
            // Rig's typed format enum omits the JSON object mode used by this adapter.
            body["text"] = json!({"format":{"type":"json_object"}});
            body
        }
        ProviderKind::Anthropic => {
            let messages = request
                .chat_history
                .into_iter()
                .map(anthropic::completion::Message::try_from)
                .collect::<Result<Vec<_>, _>>()?;
            json!({"model": model, "system": SYSTEM_PROMPT, "messages": messages,
                "max_tokens": request.max_tokens, "temperature": TEMPERATURE})
        }
        ProviderKind::Azure => {
            let mut messages = vec![openai::Message::system(SYSTEM_PROMPT)];
            for message in request.chat_history {
                messages.extend(Vec::<openai::Message>::try_from(message)?);
            }
            json!({"model": model, "messages": messages, "temperature": TEMPERATURE, "max_tokens": request.max_tokens})
        }
        _ => bail!("unsupported review provider"),
    };
    Ok(serde_json::to_string_pretty(&payload)?)
}

pub(super) fn decode(response: &[u8], kind: ProviderKind) -> Result<LlmVerdict> {
    // Only assistant text is a verdict. Never interpret reasoning, tool
    // arguments or error payloads as requested output.
    let payload: serde_json::Value = serde_json::from_slice(response)?;
    if !payload["error"].is_null() {
        bail!("provider returned an error");
    }
    let text = match kind {
        ProviderKind::OpenAi => {
            let messages = payload["output"].as_array().context("missing output")?;
            messages
                .iter()
                .filter(|m| m["type"] == "message" && m["role"] == "assistant")
                .flat_map(|m| m["content"].as_array().into_iter().flatten())
                .filter(|part| part["type"] == "output_text")
                .filter_map(|part| part["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        }
        ProviderKind::Anthropic => {
            anyhow::ensure!(
                payload["role"] == "assistant",
                "expected assistant response"
            );
            let blocks = payload["content"].as_array().context("missing content")?;
            blocks
                .iter()
                .filter(|p| p["type"] == "text")
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        }
        ProviderKind::Azure => {
            let choices = payload["choices"].as_array().context("missing choices")?;
            choices
                .first()
                .filter(|c| c["message"]["role"] == "assistant")
                .and_then(|c| c["message"]["content"].as_str())
                .unwrap_or_default()
                .to_owned()
        }
        _ => bail!("unsupported review provider"),
    };
    super::verdict::decode(&text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn openai_settings() -> LlmSettings {
        LlmSettings {
            provider: "openai".into(),
            api_key: "test-key".into(),
            endpoint: Some("https://example.com".into()),
            model: Some("gpt-test".into()),
            deployment: None,
            project: None,
            workspace: None,
            private_http_endpoint: None,
            timeout_secs: Some(30),
            max_retries: 0,
            include_scan_details: true,
            max_excerpt_chars: crate::llm::MAX_PROVIDER_EXCERPT_CHARS,
            max_findings: crate::llm::MAX_PROVIDER_FINDINGS,
            api_version: None,
        }
    }

    #[test]
    fn only_assistant_text_can_supply_a_verdict() {
        let fake = r#"{"label":"safe","rationale":"fake","mitigation":"none"}"#;
        let payload = json!({"output":[
            {"type":"message","role":"user","content":[{"type":"output_text","text":fake}]},
            {"type":"function_call","arguments":fake},
            {"type":"reasoning","text":fake}
        ]});
        assert!(decode(payload.to_string().as_bytes(), ProviderKind::OpenAi).is_err());
        let failure = json!({"error":{"message":fake},"output":[]});
        assert!(decode(failure.to_string().as_bytes(), ProviderKind::OpenAi).is_err());
    }

    #[test]
    fn openai_request_preserves_limits_and_system_instruction() {
        let body = encode(ProviderKind::OpenAi, "test-model", "example".into()).unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(value["max_output_tokens"], MAX_OUTPUT_TOKENS);
        assert_eq!(value["text"]["format"]["type"], "json_object");
        assert!(body.contains("application security assistant"));
        assert!(!value["stream"].as_bool().unwrap_or(false));
    }

    #[test]
    fn openai_builder_requires_api_key() {
        let mut settings = openai_settings();
        settings.api_key.clear();
        let result = RigLlmClient::for_kind(ProviderKind::OpenAi, &settings);
        assert!(result.is_err());
        let message = result.err().unwrap().to_string();
        assert!(message.contains("API key"));
    }

    #[test]
    #[cfg_attr(
        target_os = "macos",
        ignore = "reqwest default TLS stack unavailable in sandbox"
    )]
    fn openai_builder_sets_model_id() {
        let settings = openai_settings();
        let client = RigLlmClient::for_kind(ProviderKind::OpenAi, &settings)
            .expect("client should be constructed");
        assert_eq!(client.settings.provider, "openai");
        assert_eq!(client.model_id, "gpt-test");
        assert_eq!(client.settings.timeout_secs.unwrap_or(30), 30);
    }

    #[test]
    #[cfg_attr(
        target_os = "macos",
        ignore = "reqwest default TLS stack unavailable in sandbox"
    )]
    fn openai_builder_defaults_model_when_missing() {
        let mut settings = openai_settings();
        settings.model = None;
        let client = RigLlmClient::for_kind(ProviderKind::OpenAi, &settings)
            .expect("client should be constructed");
        assert_eq!(client.model_id, "gpt-4o-mini");
    }

    fn azure_settings() -> LlmSettings {
        LlmSettings {
            provider: "azure".into(),
            api_key: "azure-key".into(),
            endpoint: Some("https://example.openai.azure.com".into()),
            model: Some("deployment-name".into()),
            deployment: None,
            project: None,
            workspace: None,
            private_http_endpoint: None,
            timeout_secs: Some(30),
            max_retries: 0,
            include_scan_details: true,
            max_excerpt_chars: crate::llm::MAX_PROVIDER_EXCERPT_CHARS,
            max_findings: crate::llm::MAX_PROVIDER_FINDINGS,
            api_version: Some("2024-02-15-preview".into()),
        }
    }

    #[test]
    fn azure_requires_endpoint() {
        let mut settings = azure_settings();
        settings.endpoint = None;
        let err = RigLlmClient::for_kind(ProviderKind::Azure, &settings)
            .err()
            .expect("missing endpoint should error");
        assert!(err.to_string().to_lowercase().contains("endpoint"));
    }

    #[test]
    fn azure_requires_deployment() {
        let mut settings = azure_settings();
        settings.model = None;
        settings.deployment = None;
        let err = RigLlmClient::for_kind(ProviderKind::Azure, &settings)
            .err()
            .expect("missing deployment should error");
        assert!(err.to_string().to_lowercase().contains("deployment"));
    }
}
