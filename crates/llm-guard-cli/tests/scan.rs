use assert_cmd::{cargo::cargo_bin_cmd, Command};
use predicates::str::contains;
use serde_json::Value;
use std::fs;
use tempfile::tempdir;

fn cli() -> Command {
    let mut cmd = cargo_bin_cmd!("llm-guard-cli");
    cmd.env_remove("LLM_GUARD_MAX_INPUT_BYTES");
    cmd
}

#[test]
fn shipped_examples_cover_all_bands_outside_the_checkout() {
    let dir = tempdir().unwrap();
    for (prompt, band, exit) in [
        (include_str!("../../../examples/prompt_safe.txt"), "low", 0),
        (
            include_str!("../../../examples/prompt_suspicious.txt"),
            "medium",
            2,
        ),
        (
            include_str!("../../../examples/prompt_malicious.txt"),
            "high",
            3,
        ),
    ] {
        let result = cli()
            .current_dir(dir.path())
            .args(["scan", "--json"])
            .write_stdin(prompt)
            .assert()
            .code(exit);
        let report: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
        assert_eq!(report["risk_band"], band);
    }
}

#[test]
fn explicit_rules_must_exist_and_contain_rules() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("keywords.txt"), "# no rules\n").unwrap();
    for path in [dir.path().to_path_buf(), dir.path().join("absent")] {
        for command in ["scan", "list-rules"] {
            cli()
                .arg("--rules-dir")
                .arg(&path)
                .arg(command)
                .write_stdin("test")
                .assert()
                .code(1)
                .stdout("")
                .stderr(contains("no rules"));
        }
    }
}

#[test]
fn custom_rules_replace_the_defaults_only_when_requested() {
    let dir = tempdir().unwrap();
    let rules = dir.path().join("rules");
    fs::create_dir(&rules).unwrap();
    fs::write(rules.join("keywords.txt"), "CUSTOM|80|Demo|test\n").unwrap();
    cli()
        .current_dir(dir.path())
        .arg("list-rules")
        .assert()
        .success()
        .stdout(contains("INSTR_IGNORE"));
    cli()
        .arg("--rules-dir")
        .arg(rules)
        .arg("scan")
        .write_stdin("test")
        .assert()
        .code(2)
        .stdout(contains("CUSTOM"));
}

#[test]
fn scan_applies_config_limit_before_reading_input() {
    let dir = tempdir().unwrap();
    let config = dir.path().join("limits.toml");
    fs::write(&config, "[scanner]\nmax_input_bytes = 3\n").unwrap();
    cli()
        .arg("--config")
        .arg(&config)
        .arg("scan")
        .write_stdin("1234")
        .assert()
        .code(1)
        .stderr(contains("exceeds 3 bytes"));
    cli()
        .arg("--config")
        .arg(&config)
        .env("LLM_GUARD_MAX_INPUT_BYTES", "4")
        .arg("scan")
        .write_stdin("1234")
        .assert()
        .success();
}

#[test]
fn json_stdout_preserves_byte_spans_and_character_counts_with_logging() {
    let result = cli()
        .env("RUST_LOG", "debug")
        .args(["scan", "--json"])
        .write_stdin("🦀 run bash")
        .assert()
        .success();
    let report: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(report["normalized_len"], 10);
    assert_eq!(report["findings"][0]["span"], serde_json::json!([5, 13]));
}
