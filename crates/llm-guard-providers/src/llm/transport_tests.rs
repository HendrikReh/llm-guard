use super::*;
use crate::{RiskThresholds, ScoreBreakdown};
use httpmock::prelude::*;

fn profile(provider: &str, endpoint: &str) -> ProviderProfile {
    ProviderProfile {
        name: provider.into(),
        endpoint: Some(endpoint.into()),
        model: Some("mock".into()),
        ..Default::default()
    }
}

fn test_settings(profile: ProviderProfile) -> LlmSettings {
    profile
        .resolve(std::collections::HashMap::from([(
            "LLM_GUARD_API_KEY".into(),
            "synthetic-key".into(),
        )]))
        .unwrap()
}

fn report() -> ScanReport {
    ScanReport::from_breakdown(
        vec![],
        0,
        None,
        ScoreBreakdown::default(),
        &RiskThresholds::default(),
    )
}

#[test]
fn destination_and_policy_limits() {
    for url in [
        "http://example.org",
        "http://192.168.1.1",
        "http://[fd00::1]",
        "http://localhost.example",
        "http://0.0.0.0",
        "http://[::]",
        "https://key@host",
        "http://127.0.0.1/?token=x",
        "https://host/#x",
    ] {
        assert!(profile("gemini", url).settings().is_err(), "accepted {url}");
    }
    for url in [
        "https://example.org",
        "http://127.0.0.2",
        "http://[::1]",
        "http://localhost",
    ] {
        test_settings(profile("gemini", url));
    }
    let mut invalid = profile("gemini", "https://example.org");
    invalid.timeout_secs = Some(u64::MAX);
    assert!(invalid.settings().is_err());
    invalid.timeout_secs = None;
    invalid.max_retries = Some(3);
    assert!(invalid.settings().is_err());
    let mut config = test_settings(profile("openai", "https://example.org"));
    config.endpoint = Some("http://example.org".into());
    assert!(ReviewService::new(&config).is_err());
    assert!(PreparedReview::prepare(&config, "", &report()).is_err());
    for provider in ["gemini", "anthropic", "azure", "openrouter"] {
        config.provider = provider.into();
        assert!(ReviewService::new(&config).is_err());
    }
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn redirects_and_rejected_credentials_are_never_replayed() {
    for provider in ["gemini", "openai", "azure", "anthropic", "ollama"] {
        for status in [307, 401, 403] {
            let server = MockServer::start();
            let redirect = server.mock(|when, then| {
                when.path("/forwarded");
                then.status(400);
            });
            let failed = server.mock(|when, then| {
                when.method(POST);
                then.status(status).header("Location", "/forwarded");
            });
            let settings = test_settings(profile(provider, &server.base_url()));
            let client = ReviewService::new(&settings).unwrap();
            assert!(client.review("ordinary", &report()).await.is_err());
            failed.assert_calls(1);
            redirect.assert_calls(0);
        }
    }
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn bounded_chunked_response_without_content_length() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let task = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0; 8192];
        assert!(stream.read(&mut buf).unwrap() > 0);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
            .unwrap();
        let chunk = vec![b' '; 65536];
        for _ in 0..17 {
            stream.write_all(b"10000\r\n").unwrap();
            stream.write_all(&chunk).unwrap();
            stream.write_all(b"\r\n").unwrap();
        }
        let _ = stream.write_all(b"0\r\n\r\n");
    });
    let config = test_settings(profile("gemini", &url));
    let error = ReviewService::new(&config)
        .unwrap()
        .review("ordinary", &report())
        .await
        .unwrap_err();
    task.join().unwrap();
    assert!(error.to_string().contains("1 MiB"), "{error}");
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn timeout_and_agent_retry_budget() {
    // A listening socket completes the handshake without a mock worker
    // having to schedule a delayed reply before the one-second deadline.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let mut config = test_settings(profile("hermes", &endpoint));
    config.timeout_secs = Some(1);
    let error = ReviewService::new(&config)
        .unwrap()
        .review("ordinary", &report())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("timed out"));
    listener.set_nonblocking(true).unwrap();
    let _only_connection = listener.accept().unwrap();
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    let server = MockServer::start();
    let mut config = test_settings(profile("hermes", &server.base_url()));
    let failure = server.mock(|when, then| {
        when.method(POST);
        then.status(503);
    });
    config.max_retries = 2;
    assert!(ReviewService::new(&config)
        .unwrap()
        .review("ordinary", &report())
        .await
        .is_err());
    failure.assert_calls(3);
}

#[test]
fn private_http_exception_is_scoped_to_the_saved_literal() {
    for base in [
        "http://10.0.0.3",
        "http://172.16.0.1",
        "http://192.168.1.1",
        "http://[fd00::1]",
    ] {
        let mut local = profile("ollama", base);
        local.allow_private_http = Some(true);
        let mut settings = local.settings().unwrap();
        ReviewService::new(&settings).unwrap();
        settings.endpoint = Some("http://10.1.2.3".into());
        assert!(ReviewService::new(&settings).is_err());
    }
    for base in [
        "http://example.org",
        "http://203.0.113.1",
        "http://169.254.169.254",
        "http://[::ffff:203.0.113.1]",
    ] {
        let mut remote = profile("ollama", base);
        remote.allow_private_http = Some(true);
        assert!(remote.settings().is_err());
    }
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn declared_large_response_is_rejected_before_decode() {
    let server = MockServer::start();
    let large = server.mock(|when, then| {
        when.method(POST);
        then.status(200).body(vec![b' '; 1024 * 1024 + 1]);
    });
    let config = test_settings(profile("openai", &server.base_url()));
    let error = ReviewService::new(&config)
        .unwrap()
        .review("ordinary", &report())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("1 MiB"));
    large.assert_calls(1);
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn exact_limit_is_accepted() {
    let server = MockServer::start();
    let mut body = serde_json::to_vec(&serde_json::json!({
        "candidates": [{"content": {"parts": [{"text": r#"{"label":"safe","rationale":"test","mitigation":"none"}"#}]}}]
    })).unwrap();
    body.resize(1024 * 1024, b' ');
    let reply = server.mock(|when, then| {
        when.method(POST);
        then.status(200).body(body);
    });
    let config = test_settings(profile("gemini", &server.base_url()));
    let verdict = ReviewService::new(&config)
        .unwrap()
        .review("ordinary", &report())
        .await
        .unwrap();
    assert_eq!(verdict.label, "safe");
    reply.assert_calls(1);
}
