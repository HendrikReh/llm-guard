//! Test-only comparison with the direct Anthropic Messages wire format.
//! Reuse disclosure, transport and response parsing, none of Rig's request conversion.
use super::{report, settings};
use crate::llm::{
    rig_adapter, transport, LlmSettings, PreparedReview, ProviderKind, SYSTEM_PROMPT,
};
use crate::scanner::LlmVerdict;
use anyhow::Result;
use httpmock::prelude::*;
use reqwest::{Client, Request};
use serde_json::json;
use std::time::Duration;
use tokio::net::TcpListener;

const INPUT: &str = "Synthetic \"review\" 🦀\nuser@example.org";

fn direct(config: &LlmSettings) -> Result<(Client, Request)> {
    let context = config.review_options().scan_context(INPUT, &report());
    let payload = json!({
        "model": config.model.as_deref().unwrap_or("claude-haiku-4-5"),
        "system": SYSTEM_PROMPT,
        "messages": [{"role":"user","content":[{"type":"text","text":context}]}],
        "max_tokens": 200,
        "temperature": 0.1
    });
    let base = config
        .endpoint
        .as_deref()
        .expect("loopback mock")
        .trim_end_matches('/');
    let http = transport::client(config)?;
    let post = http
        .post(format!("{base}/v1/messages"))
        .header("content-type", "application/json")
        .header("x-api-key", &config.api_key)
        .header(
            "anthropic-version",
            config.api_version.as_deref().unwrap_or("2023-06-01"),
        )
        .body(serde_json::to_string_pretty(&payload)?)
        .build()?;
    Ok((http, post))
}

async fn send_direct(config: &LlmSettings) -> Result<LlmVerdict> {
    let (http, request) = direct(config)?;
    let response = transport::execute(&http, &request, config.max_retries, "Model").await?;
    rig_adapter::decode(&response, ProviderKind::Anthropic)
        .map_err(|_| anyhow::anyhow!("invalid provider response"))
}

fn prepared(config: &LlmSettings) -> PreparedReview {
    PreparedReview::prepare(config, INPUT, &report())
        .unwrap()
        .unwrap()
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn direct_and_rig_send_identical_wire_requests() {
    for details in [true, false] {
        let server = MockServer::start();
        let mut config = settings("anthropic", server.url("/gateway/"));
        config.include_scan_details = details;
        if !details {
            config.model = None;
            config.api_version = Some("custom-version".into());
        }
        let review = prepared(&config);
        let (_, candidate) = direct(&config).unwrap();
        assert_eq!(candidate.method(), review.request.method());
        assert_eq!(candidate.url(), review.request.url());
        assert_eq!(candidate.headers(), review.request.headers());
        assert_eq!(
            candidate.body().unwrap().as_bytes().unwrap(),
            review.body().as_bytes()
        );
        let body: serde_json::Value = serde_json::from_str(review.body()).unwrap();
        assert_eq!(body["max_tokens"], 200);
        assert_eq!(review.body().contains("top_findings"), details);
        assert!(!review.body().contains("example.org"));
        assert!(!review.body().contains("private local context"));
        let answer = json!({"label":"safe","rationale":"test","mitigation":"none"});
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/gateway/v1/messages")
                .header("content-type", "application/json")
                .header("x-api-key", "test-hidden-credential")
                .header(
                    "anthropic-version",
                    if details {
                        "2023-06-01"
                    } else {
                        "custom-version"
                    },
                )
                .body(review.body());
            then.status(200).json_body(json!({"role":"assistant",
                "content":[{"type":"text","text":answer.to_string()}]}));
        });
        let baseline = review.send().await.unwrap();
        let candidate = send_direct(&config).await.unwrap();
        assert_eq!(baseline.label, "safe");
        assert_eq!(baseline.label, candidate.label);
        assert_eq!(baseline.rationale, candidate.rationale);
        assert_eq!(baseline.mitigation, candidate.mitigation);
        mock.assert_calls(2);
    }
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn direct_and_rig_share_failure_and_retry_semantics() {
    for (status, retries, attempts, expected) in [
        (200, 1, 1, "invalid provider response"),
        (307, 1, 1, "307"),
        (401, 1, 1, "401"),
        (429, 1, 2, "429"),
        (503, 1, 2, "503"),
    ] {
        let server = MockServer::start();
        let mut config = settings("anthropic", server.base_url());
        config.max_retries = retries;
        let redirect = server.mock(|when, then| {
            when.path("/elsewhere");
            then.status(200);
        });
        let mock = server.mock(|when, then| {
            when.method(POST).path("/v1/messages");
            then.status(status)
                .header("Location", "/elsewhere")
                .body("private response");
        });
        let baseline = prepared(&config).send().await.unwrap_err().to_string();
        mock.assert_calls(attempts);
        let candidate = send_direct(&config).await.unwrap_err().to_string();
        assert_eq!(baseline, candidate);
        assert!(baseline.contains(expected));
        assert!(!baseline.contains("private response"));
        assert!(!baseline.contains(&config.api_key));
        mock.assert_calls(2 * attempts);
        redirect.assert_calls(0);
    }
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn direct_and_rig_enforce_the_same_deadline() {
    // Accept each connection while it is active and hold the socket open without replying.
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut config = settings(
        "anthropic",
        format!("http://{}", server.local_addr().unwrap()),
    );
    config.timeout_secs = Some(1);
    let accept = || tokio::time::timeout(Duration::from_secs(5), server.accept());
    let (baseline, first) = tokio::join!(prepared(&config).send(), accept());
    let _first = first.unwrap().unwrap();
    let (candidate, second) = tokio::join!(send_direct(&config), accept());
    let _second = second.unwrap().unwrap();
    assert_eq!(
        baseline.unwrap_err().to_string(),
        "provider request timed out"
    );
    assert_eq!(
        candidate.unwrap_err().to_string(),
        "provider request timed out"
    );
    let listener = server.into_std().unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
