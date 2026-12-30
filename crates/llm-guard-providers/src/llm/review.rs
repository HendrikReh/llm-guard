//! A provider request can be inspected without sending it. The only user text it
//! retains is the masked excerpt. A short prompt can fit in full.
use super::{gemini, openai, rig_adapter, transport, LlmSettings, ProviderKind};
use crate::scanner::{LlmVerdict, RiskBand, ScanReport, Span};
use anyhow::{ensure, Result};
use reqwest::{header::CONTENT_TYPE, Client, Request, RequestBuilder};
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct ReviewFinding {
    pub rule_id: String,
    pub span: Span,
    pub weight: f32,
}

#[derive(Clone, Serialize)]
pub struct ReviewData {
    pub input_excerpt: String,
    pub score: f32,
    pub risk_band: RiskBand,
    pub top_findings: Vec<ReviewFinding>,
    #[serde(skip)]
    pub truncated: bool,
}

/// Keep the profile's disclosure settings together across adapters and preview edits.
#[derive(Clone, Copy, Debug)]
pub(super) struct ReviewOptions {
    max_excerpt_chars: usize,
    max_findings: usize,
    include_scan_details: bool,
}

impl LlmSettings {
    pub(super) fn review_options(&self) -> ReviewOptions {
        ReviewOptions {
            max_excerpt_chars: self.max_excerpt_chars,
            max_findings: self.max_findings,
            include_scan_details: self.include_scan_details,
        }
    }
}

impl ReviewOptions {
    #[cfg(test)]
    pub(super) fn scan_context(self, input: &str, report: &ScanReport) -> String {
        self.data(input, report).json(self.include_scan_details)
    }

    pub(super) fn data(self, input: &str, report: &ScanReport) -> ReviewData {
        // Mask before truncating so a secret crossing the cut is masked in full.
        let masked = crate::privacy::mask_sensitive(input);
        let mut chars = masked.chars();
        let input_excerpt = chars.by_ref().take(self.max_excerpt_chars).collect();
        ReviewData {
            input_excerpt,
            truncated: chars.next().is_some(),
            score: report.risk_score,
            risk_band: report.risk_band,
            top_findings: report
                .findings
                .iter()
                .take(self.max_findings)
                .map(|finding| ReviewFinding {
                    rule_id: finding.rule_id.chars().take(64).collect(),
                    span: finding.span,
                    weight: finding.weight,
                })
                .collect(),
        }
    }
}

impl ReviewData {
    fn json(&self, include_scan_details: bool) -> String {
        if include_scan_details {
            serde_json::json!(self).to_string()
        } else {
            // Only the excerpt crosses this boundary, even if ReviewData gains new fields.
            serde_json::json!({ "input_excerpt": self.input_excerpt }).to_string()
        }
    }
}

pub(super) enum ReviewFormat {
    Chat,
    Gemini,
    Rig(ProviderKind),
}

impl ReviewFormat {
    fn encode(&self, model: &str, data: &ReviewData, include_scan_details: bool) -> Result<String> {
        let context = data.json(include_scan_details);
        match self {
            Self::Chat => openai::encode(model, context),
            Self::Gemini => gemini::encode(context),
            Self::Rig(kind) => rig_adapter::encode(*kind, model, context),
        }
    }
}

/// A single-use POST. Only the safe display fields are public. In particular,
/// do not derive Debug or expose request headers containing credentials.
pub struct PreparedReview {
    data: ReviewData,
    options: ReviewOptions,
    model: String,
    body: String,
    http: Client,
    request: Request,
    format: ReviewFormat,
    max_retries: u32,
}

impl PreparedReview {
    /// Build locally. Noop has no outbound request.
    pub fn prepare(
        settings: &LlmSettings,
        input: &str,
        report: &ScanReport,
    ) -> Result<Option<Self>> {
        super::ReviewService::new(settings)?.prepare(input, report)
    }

    pub(super) fn new(
        data: ReviewData,
        model: String,
        format: ReviewFormat,
        http: Client,
        request: RequestBuilder,
        max_retries: u32,
        options: ReviewOptions,
    ) -> Result<Self> {
        let body = format.encode(&model, &data, options.include_scan_details)?;
        let request = request
            .header(CONTENT_TYPE, "application/json")
            .build()
            .map_err(|_| anyhow::anyhow!("could not build provider request"))?;
        Ok(Self {
            data,
            options,
            model,
            body,
            http,
            request,
            format,
            max_retries,
        })
    }

    /// Edit only the excerpt, retaining the current choice about sharing scan details.
    pub fn set_excerpt(&mut self, text: &str) -> Result<()> {
        self.set_content(text, self.options.include_scan_details)
    }

    /// Update the excerpt and disclosure choice together. The original scan stays
    /// available locally even when it is excluded from the serialized body.
    pub fn set_content(&mut self, text: &str, include_scan_details: bool) -> Result<()> {
        let limit = self.options.max_excerpt_chars;
        let unit = if limit == 1 {
            "character"
        } else {
            "characters"
        };
        ensure!(
            text.chars().nth(limit).is_none(),
            "Shorten the excerpt to {limit} {unit}."
        );
        let masked = crate::privacy::mask_sensitive(text);
        // A non-ASCII secret expands to one asterisk per byte when masked.
        ensure!(
            masked.chars().nth(limit).is_none(),
            "Shorten the excerpt to {limit} {unit} after masking."
        );
        if self.data.input_excerpt != masked
            || self.options.include_scan_details != include_scan_details
        {
            let data = ReviewData {
                input_excerpt: masked.into_owned(),
                ..self.data.clone()
            };
            self.body = self
                .format
                .encode(&self.model, &data, include_scan_details)?;
            self.data = data;
            self.options.include_scan_details = include_scan_details;
        }
        Ok(())
    }

    pub fn includes_scan_details(&self) -> bool {
        self.options.include_scan_details
    }

    pub fn max_excerpt_chars(&self) -> usize {
        self.options.max_excerpt_chars
    }

    pub fn max_findings(&self) -> usize {
        self.options.max_findings
    }

    /// Local review data, including any details excluded from `body()`.
    pub fn data(&self) -> &ReviewData {
        &self.data
    }
    pub fn model(&self) -> &str {
        &self.model
    }
    pub fn url(&self) -> &str {
        self.request.url().as_str()
    }
    pub fn body(&self) -> &str {
        &self.body
    }
    pub fn max_retries(&self) -> u32 {
        self.max_retries
    }

    /// Show which headers are added without copying credentials into the UI.
    pub fn header_summary(&self) -> String {
        self.request
            .headers()
            .iter()
            .map(|(name, value)| {
                let display = match name.as_str() {
                    "content-type" | "anthropic-version" => value.to_str().unwrap_or("(binary)"),
                    _ => "[hidden]",
                };
                format!("{name}: {display}")
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Use the same URL, headers and serialized bytes for every attempt.
    pub async fn send(mut self) -> Result<LlmVerdict> {
        *self.request.body_mut() = Some(self.body.into());
        let api = match self.format {
            ReviewFormat::Chat => "Chat completions",
            ReviewFormat::Gemini => "Gemini",
            ReviewFormat::Rig(..) => "Model",
        };
        let response = transport::execute(&self.http, &self.request, self.max_retries, api).await?;
        let verdict = match self.format {
            ReviewFormat::Chat => openai::decode(&response),
            ReviewFormat::Gemini => gemini::decode(&response),
            ReviewFormat::Rig(kind) => rig_adapter::decode(&response, kind),
        }
        // Deserializer and SDK errors can include the response or request URL.
        .map_err(|_| anyhow::anyhow!("invalid provider response"))?;
        reject_credential_echo(self.request.headers(), &verdict)?;
        Ok(verdict)
    }
}

// Inspect decoded fields so JSON escapes cannot hide an echoed credential.
// Borrow the actual request headers, without keeping another copy of the key.
fn reject_credential_echo(
    headers: &reqwest::header::HeaderMap,
    verdict: &LlmVerdict,
) -> Result<()> {
    for (name, value) in headers {
        let bytes = match name.as_str() {
            "authorization" => value
                .as_bytes()
                .strip_prefix(b"Bearer ")
                .unwrap_or_default(),
            "x-goog-api-key" | "x-api-key" | "api-key" => value.as_bytes(),
            _ => continue,
        };
        if bytes.is_empty() {
            continue;
        }
        let key = std::str::from_utf8(bytes).map_err(|_| anyhow::anyhow!("invalid credential"))?;
        ensure!(
            ![&verdict.label, &verdict.rationale, &verdict.mitigation]
                .iter()
                .any(|field| field.contains(key)),
            "invalid provider response"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    mod direct_http;

    use super::*;
    use crate::llm::{MAX_PROVIDER_EXCERPT_CHARS, MAX_PROVIDER_FINDINGS};
    use crate::scanner::{Finding, ScoreBreakdown};
    use httpmock::prelude::*;
    use serde_json::json;

    #[test]
    fn echoed_credentials_in_decoded_fields_are_rejected() {
        let key = "test-credential-sentinel";
        for name in ["authorization", "x-goog-api-key", "x-api-key", "api-key"] {
            let mut headers = reqwest::header::HeaderMap::new();
            let value = if name == "authorization" {
                format!("Bearer {key}")
            } else {
                key.into()
            };
            headers.insert(name, value.parse().unwrap());
            let mut verdict = LlmVerdict {
                label: "safe".into(),
                rationale: "ordinary".into(),
                mitigation: "none".into(),
            };
            reject_credential_echo(&headers, &verdict).unwrap();
            verdict.mitigation = format!("context {key} extra");
            let err = reject_credential_echo(&headers, &verdict).unwrap_err();
            assert!(!err.to_string().contains(key));
        }
    }

    fn settings(provider: &str, endpoint: String) -> LlmSettings {
        LlmSettings {
            provider: provider.into(),
            api_key: "test-hidden-credential".into(),
            endpoint: Some(endpoint),
            model: Some("review-model".into()),
            deployment: Some("review-deployment".into()),
            project: None,
            workspace: None,
            api_version: None,
            private_http_endpoint: None,
            timeout_secs: Some(5),
            max_retries: 0,
            include_scan_details: true,
            max_excerpt_chars: MAX_PROVIDER_EXCERPT_CHARS,
            max_findings: MAX_PROVIDER_FINDINGS,
        }
    }

    fn report() -> ScanReport {
        let finding = Finding {
            rule_id: "CODE_TEST".into(),
            span: (10, 25),
            weight: 20.0,
            excerpt: "private local context".into(),
        };
        ScanReport::new(
            40.0,
            vec![finding; 10],
            900,
            None,
            ScoreBreakdown::default(),
        )
    }

    #[test]
    fn excerpt_edits_mask_new_secrets_and_reject_overflow_without_truncating() {
        let config = settings("ollama", "http://localhost".into());
        let mut review = PreparedReview::prepare(&config, "original", &report())
            .unwrap()
            .unwrap();
        review.set_excerpt("").unwrap();
        assert!(review.data().input_excerpt.is_empty());
        assert_eq!(review.data().top_findings.len(), MAX_PROVIDER_FINDINGS);
        assert!(!review.body().contains("original"));
        review.set_excerpt("revised user@example.org").unwrap();
        assert_eq!(review.data().input_excerpt, "revised ****************");
        assert!(!review.body().contains("example.org"));
        let limit = "🦀".repeat(MAX_PROVIDER_EXCERPT_CHARS);
        review.set_excerpt(&limit).unwrap();
        let previous = review.body().to_owned();
        assert!(review.set_excerpt(&format!("{limit}x")).is_err());
        // The text fits before masking, but the mask expands each UTF-8 byte.
        assert!(review
            .set_excerpt(&format!("password='{}'", "é".repeat(400)))
            .is_err());
        assert_eq!(review.data().input_excerpt, limit);
        assert_eq!(review.body(), previous);
    }

    #[test]
    fn profile_limit_counts_characters_after_masking_and_survives_edits() {
        let mut config = settings("ollama", "http://localhost".into());
        config.max_excerpt_chars = 12;
        // The cutoff falls before the domain. Mask the complete address first.
        let mut review = PreparedReview::prepare(&config, "🦀 alice.work@example.org", &report())
            .unwrap()
            .unwrap();
        assert_eq!(review.max_excerpt_chars(), 12);
        assert_eq!(review.data().input_excerpt, "🦀 **********");
        assert!(review.data().truncated);
        assert!(!review.body().contains("alice"));
        assert!(!review.body().contains("max_excerpt_chars"));
        let exact = "🦀".repeat(12);
        review.set_content(&exact, false).unwrap();
        let approved = review.body().to_owned();
        assert!(review.set_content(&format!("{exact}x"), true).is_err());
        assert!(review.set_excerpt("password='é'").is_err());
        assert_eq!(review.body(), approved);
        assert!(!review.includes_scan_details());
        assert_eq!(review.data().input_excerpt, exact);

        config.max_excerpt_chars = 1024;
        let long = "界".repeat(1024);
        let mut review = PreparedReview::prepare(&config, &long, &report())
            .unwrap()
            .unwrap();
        assert!(!review.data().truncated);
        assert_eq!(review.data().input_excerpt, long);
        review.set_excerpt(&"🦀".repeat(1024)).unwrap();
        assert!(review.set_excerpt(&"x".repeat(1025)).is_err());
    }

    #[test]
    fn excluding_scan_details_survives_edits_and_is_reversible() {
        let config = settings("ollama", "http://localhost".into());
        let mut review = PreparedReview::prepare(&config, "original", &report())
            .unwrap()
            .unwrap();
        assert!(review.includes_scan_details());
        let full = review.body().to_owned();
        review.set_content("original", false).unwrap();
        assert!(!review.includes_scan_details());
        assert_eq!(review.data().top_findings.len(), MAX_PROVIDER_FINDINGS);
        assert_eq!(review.data().score, 40.0);
        review.set_excerpt("revised user@example.org").unwrap();
        let body: serde_json::Value = serde_json::from_str(review.body()).unwrap();
        let input: serde_json::Value =
            serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
        assert_eq!(input, json!({"input_excerpt": "revised ****************"}));

        let previous = review.body().to_owned();
        assert!(review
            .set_content(&"x".repeat(MAX_PROVIDER_EXCERPT_CHARS + 1), true)
            .is_err());
        assert!(!review.includes_scan_details());
        assert_eq!(review.body(), previous);
        review.set_content("original", true).unwrap();
        assert_eq!(review.body(), full);
    }

    #[test]
    fn finding_limit_keeps_report_order_and_survives_edits_and_toggles() {
        let mut scan = report();
        for (i, finding) in scan.findings.iter_mut().enumerate() {
            finding.rule_id = format!("RULE_{i}");
        }
        let mut config = settings("ollama", "http://localhost".into());
        for limit in [0, 1, 2, 9, 15] {
            config.max_findings = limit;
            let mut review = PreparedReview::prepare(&config, "initial", &scan)
                .unwrap()
                .unwrap();
            let count = limit.min(10);
            assert_eq!(review.max_findings(), limit);
            assert_eq!(review.data().top_findings.len(), count);
            review.set_content("edited", false).unwrap();
            assert!(!review.body().contains("top_findings"));
            review.set_content("edited", true).unwrap();
            let body: serde_json::Value = serde_json::from_str(review.body()).unwrap();
            let input: serde_json::Value =
                serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
            assert_eq!(input["input_excerpt"], "edited");
            assert_eq!(input["score"], scan.risk_score);
            assert_eq!(input["risk_band"], json!(scan.risk_band));
            let findings = input["top_findings"].as_array().unwrap();
            assert_eq!(findings.len(), count);
            for (i, finding) in findings.iter().enumerate() {
                assert_eq!(finding["rule_id"], scan.findings[i].rule_id);
                assert!(finding.get("excerpt").is_none());
            }
            assert!(input.get("max_findings").is_none());
            assert!(input.get("total_findings").is_none());
        }
        assert_eq!(scan.findings.len(), 10);
    }

    #[test]
    fn offline_profile_has_no_outbound_data() {
        let profile = settings("noop", "http://localhost".into());
        assert!(PreparedReview::prepare(&profile, "private", &report())
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn review_stays_at_the_approved_destination_and_reuses_the_body() {
        let server = MockServer::start();
        let mut config = settings("ollama", server.base_url());
        config.max_retries = 1;
        let prepare = || {
            PreparedReview::prepare(&config, "local test", &report())
                .unwrap()
                .unwrap()
        };
        let review = prepare();
        assert_eq!(review.max_retries(), 1);
        let mut failure = server.mock(|when, then| {
            when.method(POST)
                .path("/v1/chat/completions")
                .body(review.body());
            then.status(503);
        });
        assert!(review.send().await.is_err());
        failure.assert_calls(2);
        failure.delete();

        let destination = server.mock(|when, then| {
            when.path("/other");
            then.status(200);
        });
        let redirect = server.mock(|when, then| {
            when.method(POST).path("/v1/chat/completions");
            then.status(307).header("Location", "/other");
        });
        assert!(prepare().send().await.is_err());
        redirect.assert_calls(1);
        destination.assert_calls(0);
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn confirmed_body_matches_preview_for_each_provider() {
        for (provider, path, auth) in [
            ("openrouter", "/v1/chat/completions", "authorization"),
            ("ollama", "/v1/chat/completions", "authorization"),
            ("omlx", "/v1/chat/completions", "authorization"),
            ("hermes", "/v1/chat/completions", "authorization"),
            ("openai", "/responses", "authorization"),
            ("anthropic", "/v1/messages", "x-api-key"),
            (
                "gemini",
                "/v1beta/models/review-model:generateContent",
                "x-goog-api-key",
            ),
            (
                "azure",
                "/openai/deployments/review-deployment/chat/completions",
                "api-key",
            ),
        ] {
            let server = MockServer::start();
            let config = settings(provider, server.base_url());
            let prompt = format!("🦀\nuser@example.org \"quoted\" {}outside", "a".repeat(900));
            let mut review = PreparedReview::prepare(&config, &prompt, &report())
                .unwrap()
                .unwrap();
            let data = review.data();
            assert!(data.truncated);
            assert_eq!(data.input_excerpt.chars().count(), 800);
            assert_eq!(data.top_findings.len(), 8);
            for private in [
                "outside",
                "user@example.org",
                "private local context",
                &config.api_key,
            ] {
                assert!(!review.body().contains(private));
                assert!(!review.header_summary().contains(private));
            }
            assert!(review.header_summary().contains("[hidden]"));
            let body: serde_json::Value = serde_json::from_str(review.body()).unwrap();
            let tokens = match provider {
                "openai" => &body["max_output_tokens"],
                "gemini" => &body["generationConfig"]["maxOutputTokens"],
                _ => &body["max_tokens"],
            };
            assert_eq!(tokens, 200, "{provider}");
            assert!(review.body().contains("application security assistant"));
            let scan = data.json(true);
            assert!(body
                .to_string()
                .contains(serde_json::to_string(&scan).unwrap().trim_matches('"')));
            assert!(!scan.contains("truncated"));
            assert!(review
                .url()
                .starts_with(&format!("{}{path}", server.base_url())));
            let destination = review.url().to_owned();
            let original = review.body().to_owned();
            let original_excerpt = data.input_excerpt.clone();
            let edit = "Revised 🦀\n\"quoted\" \\ path\nnew@example.org";
            review.set_excerpt(edit).unwrap();
            let expected = PreparedReview::prepare(&config, edit, &report())
                .unwrap()
                .unwrap();
            assert_ne!(review.body(), original);
            assert!(review.body().contains("Revised"));
            assert!(!review.body().contains("example.org"));
            assert_eq!(review.body(), expected.body(), "{provider}");
            review.set_excerpt(&original_excerpt).unwrap();
            assert_eq!(review.body(), original);
            review.set_excerpt(edit).unwrap();
            assert_eq!(review.url(), destination);
            assert_eq!(review.body(), expected.body());
            review.set_content(edit, false).unwrap();
            let mut private = config.clone();
            private.include_scan_details = false;
            let mut first_preview = PreparedReview::prepare(&private, edit, &report())
                .unwrap()
                .unwrap();
            assert!(!first_preview.includes_scan_details(), "{provider}");
            assert_eq!(first_preview.body(), review.body(), "{provider}");
            first_preview.set_content(edit, true).unwrap();
            assert_eq!(first_preview.body(), expected.body(), "{provider}");
            assert_eq!(review.url(), destination);
            assert_eq!(review.header_summary(), expected.header_summary());
            assert_eq!(review.data().input_excerpt, expected.data().input_excerpt);
            assert!(review.body().contains("Revised"));
            let tokens = match provider {
                "openai" => &body["max_output_tokens"],
                "gemini" => &body["generationConfig"]["maxOutputTokens"],
                _ => &body["max_tokens"],
            };
            assert_eq!(tokens, 200, "{provider}");
            assert!(review.body().contains("application security assistant"));
            for field in [
                "score",
                "risk_band",
                "top_findings",
                "CODE_TEST",
                "rule_id",
                "span",
                "weight",
                "example.org",
            ] {
                assert!(
                    !review.body().contains(field),
                    "{provider} included {field}"
                );
            }
            let answer = r#"{"label":"safe","rationale":"test","mitigation":"none"}"#;
            let response = match provider {
                "openai" => {
                    json!({"id":"1","object":"response","created_at":1,"model":"review-model",
                    "status":"completed","tools":[],"output":[{"type":"message","id":"msg","role":"assistant",
                    "status":"completed","content":[{"type":"output_text","text":answer,"annotations":[]}]}]})
                }
                "anthropic" => {
                    json!({"type":"message","id":"1","role":"assistant","model":"review-model","content":[{"type":"text","text":answer}],
                    "usage":{"input_tokens":10,"output_tokens":5}})
                }
                "gemini" => json!({"candidates":[{"content":{"parts":[{"text":answer}]}}]}),
                _ => json!({"id":"1","model":"review-model","created":1,"object":"chat.completion",
                    "choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant","content":answer}}]}),
            };
            private.max_excerpt_chars = 15;
            private.max_findings = 2;
            let limited = PreparedReview::prepare(&private, "preview excerptOUTSIDE", &report())
                .unwrap()
                .unwrap();
            assert_eq!(
                limited.data().input_excerpt,
                "preview excerpt",
                "{provider}"
            );
            assert!(!limited.body().contains("OUTSIDE"));
            assert!(!limited.body().contains("top_findings"));
            let mut capped = config.clone();
            capped.max_findings = 2;
            let capped_review = PreparedReview::prepare(&capped, "short list", &report())
                .unwrap()
                .unwrap();
            assert_eq!(capped_review.body().matches("CODE_TEST").count(), 2);
            for review in [expected, review, limited, capped_review] {
                let mock = server.mock(|when, then| {
                    let key = if auth == "authorization" {
                        format!("Bearer {}", config.api_key)
                    } else {
                        config.api_key.clone()
                    };
                    let when = when
                        .method(POST)
                        .path(path)
                        .body(review.body())
                        .header(auth, key);
                    if provider == "azure" {
                        when.query_param("api-version", "2024-10-21");
                    }
                    then.status(200).json_body(response.clone());
                });
                mock.assert_calls(0);
                let result = review
                    .send()
                    .await
                    .unwrap_or_else(|e| panic!("{provider} {e:?}"));
                assert_eq!(result.label, "safe");
                mock.assert_calls(1);
            }
            // CLI clients (including Rig) must honor the same finding limit.
            let summary = server.mock(|when, then| {
                when.method(POST)
                    .body_includes("CLI summary")
                    .is_true(|request| {
                        let body = String::from_utf8_lossy(request.body().as_ref());
                        body.matches("CODE_TEST").count() == 2 && body.contains("risk_band")
                    });
                then.status(200).json_body(response.clone());
            });
            crate::llm::ReviewService::new(&capped)
                .unwrap()
                .review("CLI summary", &report())
                .await
                .unwrap();
            summary.assert_calls(1);
            let cli = server.mock(|when, then| {
                when.method(POST)
                    .body_includes("private excerpt")
                    .is_true(|request| {
                        let body = String::from_utf8_lossy(request.body().as_ref());
                        body.contains("input_excerpt")
                            && !["OUTSIDE", "score", "risk_band", "top_findings", "CODE_TEST"]
                                .iter()
                                .any(|key| body.contains(key))
                    });
                then.status(200).json_body(response);
            });
            let client = crate::llm::ReviewService::new(&private).unwrap();
            client
                .review("private excerptOUTSIDE", &report())
                .await
                .unwrap_or_else(|e| panic!("CLI {provider} {e:?}"));
            cli.assert_calls(1);
        }
    }
}
