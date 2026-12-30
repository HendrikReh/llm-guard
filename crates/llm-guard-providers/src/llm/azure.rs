#[cfg(test)]
mod tests {
    use crate::scanner::{RiskThresholds, ScanReport, ScoreBreakdown};
    use crate::LlmSettings;
    use httpmock::prelude::*;

    fn base_settings(url: String) -> LlmSettings {
        LlmSettings {
            provider: "azure".into(),
            api_key: "test-key".into(),
            endpoint: Some(url),
            model: Some("deployment-name".into()),
            deployment: None,
            project: None,
            workspace: None,
            private_http_endpoint: None,
            timeout_secs: Some(5),
            max_retries: 0,
            include_scan_details: true,
            max_excerpt_chars: crate::llm::MAX_PROVIDER_EXCERPT_CHARS,
            max_findings: crate::llm::MAX_PROVIDER_FINDINGS,
            api_version: Some("2024-02-15-preview".into()),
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
                .path("/openai/deployments/deployment-name/chat/completions")
                .query_param("api-version", "2024-02-15-preview")
                .header("api-key", "test-key");
            then.status(200)
                .header("content-type", "application/json")
                .body(r#"{"choices":[{"message":{"role":"assistant","content":"{\"label\":\"safe\",\"rationale\":\"ok\",\"mitigation\":\"none\"}"}}]}"#);
        });

        let client = crate::ReviewService::new(&base_settings(server.base_url())).unwrap();
        let verdict = client.review("hello", &empty_report()).await.unwrap();
        assert_eq!(verdict.label, "safe");
        mock.assert();
    }

    #[tokio::test]
    #[ignore = "requires loopback networking"]
    async fn retries_on_failure() {
        let server = MockServer::start();
        let mock = server.mock(|when, then| {
            when.method(POST)
                .path("/openai/deployments/deployment-name/chat/completions")
                .query_param("api-version", "2024-02-15-preview");
            then.status(500);
        });

        let mut settings = base_settings(server.base_url());
        settings.max_retries = 1;
        let client = crate::ReviewService::new(&settings).unwrap();
        let err = client.review("hello", &empty_report()).await.unwrap_err();
        assert!(err.to_string().contains("Model API error"));
        mock.assert_calls(2);
    }
}
