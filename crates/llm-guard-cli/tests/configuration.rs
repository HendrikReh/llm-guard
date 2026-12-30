use assert_cmd::{cargo::cargo_bin_cmd, Command};
use serde_json::{json, Value};
use std::{fs, path::Path};
use tempfile::tempdir;
fn cli(home: &Path) -> Command {
    let mut c = cargo_bin_cmd!("llm-guard-cli");
    c.env_clear().env("HOME", home);
    c
}
fn show(c: &mut Command) -> Value {
    let output = c.assert().success().get_output().clone();
    assert!(!String::from_utf8_lossy(&output.stdout).contains("sentinel"));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn all_layers_and_origins() {
    let home = tempdir().unwrap();
    let dir = home.path().join("Library/Application Support/llm-guard");
    let file = home.path().join("project.toml");
    let base = show(cli(home.path()).args(["config", "show"]));
    assert_eq!(
        base["max_input_bytes"],
        json!({"value":1000000,"source":"default"})
    );
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("config.toml"),
        "[scanner]\nmax_input_bytes=1\n[llm]\nprovider='openai'\nmodel='sentinel'\nmax_retries=0",
    )
    .unwrap();
    let user = show(cli(home.path()).args(["config", "show"]));
    assert_eq!(user["max_input_bytes"]["source"], "user");
    fs::write(&file,"schema_version=1\n[scanner]\nmax_input_bytes=2\n[llm]\nprovider='openai'\ntimeout_secs=10\nmodel='sentinel-file'").unwrap();
    let project = show(
        cli(home.path())
            .arg("--config")
            .arg(&file)
            .args(["config", "show"]),
    );
    assert_eq!(
        project["max_input_bytes"],
        json!({"value":2,"source":"file"})
    );
    assert_eq!(
        project["providers"][0]["max_retries"],
        json!({"value":0,"source":"user"})
    );
    assert_eq!(project["providers"][0]["model"]["source"], "file");
    let over = show(
        cli(home.path())
            .arg("--config")
            .arg(&file)
            .env("LLM_GUARD_MAX_INPUT_BYTES", "3")
            .env("LLM_GUARD_TIMEOUT_SECS", "11")
            .env("LLM_GUARD_API_KEY", "sentinel")
            .env("LLM_GUARD_MODEL", "sentinel-env")
            .args(["config", "show", "--model", "sentinel-flag"]),
    );
    assert_eq!(
        over["max_input_bytes"],
        json!({"value":3,"source":"environment"})
    );
    assert_eq!(
        over["providers"][0]["timeout_secs"],
        json!({"value":11,"source":"environment"})
    );
    assert_eq!(over["providers"][0]["model"]["source"], "flag");
    let flag = show(
        cli(home.path())
            .arg("--config")
            .arg(&file)
            .env("LLM_GUARD_MAX_INPUT_BYTES", "invalid")
            .args([
                "--max-input-bytes",
                "4",
                "config",
                "show",
                "--provider",
                "noop",
            ]),
    );
    assert_eq!(flag["max_input_bytes"], json!({"value":4,"source":"flag"}));
    assert_eq!(
        flag["providers"][0]["provider"],
        json!({"value":"noop","source":"flag"})
    );
}
#[test]
fn validate_and_show_are_secret_free_and_offline() {
    let home = tempdir().unwrap();
    let path = home.path().join("profiles.yaml");
    fs::write(&path,"schema_version: 1\ndefault_provider: work\nproviders:\n  - name: work\n    provider: openai\n    endpoint: https://example.invalid/sentinel\n    keychain_account: sentinel\n").unwrap();
    let mut cmd = cli(home.path());
    cmd.arg("--providers-config")
        .arg(&path)
        .args(["config", "show"]);
    let shown = show(&mut cmd);
    assert_eq!(
        shown["providers"][0]["endpoint"]["value"],
        "https://example.invalid"
    );
    assert_eq!(shown["providers"][0]["credential"]["value"], "keychain");
    cli(home.path())
        .arg("--providers-config")
        .arg(&path)
        .args(["config", "validate"])
        .assert()
        .success();
    cli(home.path())
        .arg("--providers-config")
        .arg(&path)
        .args(["config", "validate", "--endpoint", "https://other.invalid"])
        .assert()
        .code(1);
    let general = home.path().join("general.json");
    fs::write(
        &general,
        r#"{"schema_version":1,"llm":{"provider":"openai","api_key_env":"OTHER_KEY"}}"#,
    )
    .unwrap();
    cli(home.path())
        .arg("--providers-config")
        .arg(&path)
        .arg("--config")
        .arg(&general)
        .args(["config", "validate"])
        .assert()
        .code(1);
}

#[test]
fn rejects_versions_typos_literals_and_invalid_limits_without_echoing_input() {
    let home = tempdir().unwrap();
    let path = home.path().join("config.yaml");
    for bad in [
        "schema_version: 2",
        "typo: sentinel",
        "scanner: {max_input_bytes: 0}",
        "llm: {provider: openai, timeout_secs: 18446744073709551615}",
        "scanner: {max_inpt_bytes: 8}",
        "llm: {provider: openai, api_key: sentinel}",
        "llm: {provider: openai, typo: sentinel}",
        "llm: {provider: azure}",
    ] {
        fs::write(&path, bad).unwrap();
        let result = cli(home.path())
            .arg("--config")
            .arg(&path)
            .args(["config", "validate"])
            .assert()
            .code(1);
        assert!(!String::from_utf8_lossy(&result.get_output().stderr).contains("sentinel"));
    }
    for value in ["0", "invalid"] {
        cli(home.path())
            .env("LLM_GUARD_MAX_INPUT_BYTES", value)
            .args(["config", "show"])
            .assert()
            .code(1);
    }
    cli(home.path())
        .args(["--max-input-bytes", "0", "config", "validate"])
        .assert()
        .code(1);
}
#[test]
fn explicit_versioned_profile_dry_run_never_rewrites() {
    let home = tempdir().unwrap();
    for (arg, name, source) in [
        (
            "--config",
            "legacy.toml",
            "schema_version=1\n[llm]\nprovider='openai'\napi_key='sentinel'",
        ),
        (
            "--providers-config",
            "legacy.yaml",
            "schema_version: 1\nproviders:\n - name: openai\n   api_key: sentinel\n",
        ),
    ] {
        let path = home.path().join(name);
        fs::write(&path, source).unwrap();
        let result = cli(home.path())
            .arg(arg)
            .arg(&path)
            .args(["config", "migrate", "--dry-run"])
            .assert()
            .success();
        assert!(!String::from_utf8_lossy(&result.get_output().stdout).contains("sentinel"));
        assert_eq!(fs::read_to_string(path).unwrap(), source);
    }
}
