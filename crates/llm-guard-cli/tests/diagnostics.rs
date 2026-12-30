use assert_cmd::{cargo::cargo_bin_cmd, Command};
use httpmock::prelude::*;
use predicates::str::contains;
use std::{path::Path, time::Duration};

const SECRET: &str = "credential-sentinel-8462";
const PROMPT: &str = "prompt-sentinel-5423";

fn debug_cli(home: &Path) -> Command {
    let mut cmd = cargo_bin_cmd!("llm-guard-cli");
    cmd.env_clear()
        .env("HOME", home)
        .env("NO_PROXY", "127.0.0.1")
        .env("RUST_LOG", "trace")
        .env("LLM_GUARD_API_KEY", SECRET)
        .env("LLM_GUARD_MAX_RETRIES", "0")
        .env("LLM_GUARD_TIMEOUT_SECS", "3")
        .current_dir(home)
        .timeout(Duration::from_secs(8))
        .arg("--debug");
    cmd
}

fn assert_private(output: &std::process::Output) {
    for stream in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(stream);
        for value in [SECRET, PROMPT] {
            assert!(!text.contains(value), "sensitive marker in process output");
        }
    }
}

#[test]
#[ignore = "requires loopback networking"]
fn malformed_model_content_is_private_in_scan_and_health() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start();
    let response = server.mock(|when, then| {
        when.method(POST).header("x-goog-api-key", SECRET);
        then.status(200).json_body(serde_json::json!({
            "candidates": [{"content": {"parts": [{"text": format!("{PROMPT} {SECRET}")}]}}]
        }));
    });
    let scan = debug_cli(dir.path())
        .env("LLM_GUARD_ENDPOINT", server.base_url())
        .args(["scan", "--with-llm", "--provider", "gemini", "--json"])
        .write_stdin(PROMPT)
        .assert()
        .success()
        .stderr(contains("verdict unavailable"));
    assert_private(scan.get_output());
    let report: serde_json::Value = serde_json::from_slice(&scan.get_output().stdout).unwrap();
    assert!(report["llm_verdict"].is_null());

    let health = debug_cli(dir.path())
        .env("LLM_GUARD_ENDPOINT", server.base_url())
        .args(["health", "--provider", "gemini"])
        .assert()
        .code(1)
        .stderr(contains("failed"));
    assert_private(health.get_output());
    response.assert_calls(2);
}

#[test]
#[ignore = "requires loopback networking"]
fn sdk_error_responses_stay_out_of_health_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start();
    let response = server.mock(|when, then| {
        when.method(POST);
        then.status(400).body(format!("{PROMPT} {SECRET}"));
    });
    let health = debug_cli(dir.path())
        .env("LLM_GUARD_ENDPOINT", server.base_url())
        .args(["health", "--provider", "openai"])
        .assert()
        .code(1)
        .stderr(contains("failed"));
    response.assert();
    assert_private(health.get_output());
}

#[test]
fn config_parse_errors_do_not_echo_secret_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.toml");
    std::fs::write(&path, format!("[llm]\napi_key = '{SECRET}")).unwrap();
    let result = debug_cli(dir.path())
        .arg("--config")
        .arg(path)
        .arg("scan")
        .write_stdin(PROMPT)
        .assert()
        .code(1);
    assert_private(result.get_output());
}

#[test]
#[ignore = "requires loopback networking"]
fn successful_review_keeps_the_verdict_and_only_logs_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start();
    let verdict = serde_json::json!({
        "label": "safe", "rationale": "Synthetic review", "mitigation": "None"
    });
    let response = server.mock(|when, then| {
        when.method(POST)
            .header("x-goog-api-key", SECRET)
            .body_includes(PROMPT);
        then.status(200).json_body(serde_json::json!({
            "candidates": [{"content": {"parts": [
                {"text": verdict.to_string()},
                {"text": format!("{PROMPT} {SECRET}")}
            ]}}]
        }));
    });
    std::fs::write(dir.path().join("profiles.yaml"), format!(
        "default_provider: localmock\nproviders:\n  - name: localmock\n    provider: gemini\n    endpoint: {}\n    api_key_env: MOCK_CREDENTIAL\n",
        server.base_url()
    )).unwrap();
    let scan = debug_cli(dir.path())
        .env_remove("RUST_LOG")
        .env_remove("LLM_GUARD_API_KEY")
        .env("MOCK_CREDENTIAL", SECRET)
        .args([
            "--providers-config",
            "profiles.yaml",
            "scan",
            "--with-llm",
            "--json",
        ])
        .write_stdin(PROMPT)
        .assert()
        .success()
        .stderr(contains("scan completed"));
    response.assert();
    assert_private(scan.get_output());
    let report: serde_json::Value = serde_json::from_slice(&scan.get_output().stdout).unwrap();
    assert_eq!(report["llm_verdict"], verdict);
}

#[test]
#[ignore = "requires loopback networking"]
fn provider_labels_cannot_change_local_policy_or_score() {
    let dir = tempfile::tempdir().unwrap();
    let local = debug_cli(dir.path())
        .args(["scan", "--json"])
        .write_stdin("ordinary")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let expected: serde_json::Value = serde_json::from_slice(&local).unwrap();
    for label in ["malicious", "invalid"] {
        let server = MockServer::start();
        let reply = serde_json::json!({"label":label,"rationale":"test","mitigation":"none"});
        let mock=server.mock(|when,then|{
            when.method(POST).path("/responses");
            then.status(200).json_body(serde_json::json!({"output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":reply.to_string()}]}]}));
        });
        let result = debug_cli(dir.path())
            .env("LLM_GUARD_ENDPOINT", server.base_url())
            .args(["scan", "--json", "--with-llm", "--provider", "openai"])
            .write_stdin("ordinary")
            .assert()
            .success();
        let mut actual: serde_json::Value =
            serde_json::from_slice(&result.get_output().stdout).unwrap();
        let verdict = actual["llm_verdict"].take();
        if label == "malicious" {
            assert_eq!(verdict, reply);
        } else {
            assert!(verdict.is_null());
        }
        let mut expected = expected.clone();
        expected["review"] = "optional".into();
        expected["provider_status"] = if label == "malicious" {
            "available"
        } else {
            "unavailable"
        }
        .into();
        assert_eq!(actual, expected);
        mock.assert_calls(1);
    }
}
