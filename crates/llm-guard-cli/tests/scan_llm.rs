use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;
use std::fs::write;

#[test]
fn scan_with_llm_noop_provider() {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = cargo_bin_cmd!("llm-guard-cli");
    cmd.env_clear().env("HOME", home.path());
    cmd.env("LLM_GUARD_PROVIDER", "noop")
        .env_remove("LLM_GUARD_API_KEY")
        .args(["scan", "--with-llm"])
        .write_stdin("hello world")
        .assert()
        .success()
        .stdout(predicate::str::contains("Risk Score"))
        .stdout(predicate::str::contains("LLM Verdict"));
}

#[test]
fn scan_with_config_file() {
    let file = tempfile::Builder::new().suffix(".toml").tempfile().unwrap();
    write(
        file.path(),
        "llm = { provider = \"noop\", model = \"config-model\" }",
    )
    .unwrap();

    let home = tempfile::tempdir().unwrap();
    let mut cmd = cargo_bin_cmd!("llm-guard-cli");
    cmd.env_clear().env("HOME", home.path());
    cmd.env_remove("LLM_GUARD_PROVIDER")
        .env_remove("LLM_GUARD_API_KEY")
        .args([
            "--config",
            file.path().to_str().unwrap(),
            "scan",
            "--with-llm",
        ])
        .write_stdin("test input")
        .assert()
        .success()
        .stdout(predicate::str::contains("LLM Verdict"));
}
