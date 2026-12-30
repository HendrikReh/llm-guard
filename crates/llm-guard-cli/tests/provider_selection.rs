use assert_cmd::{cargo::cargo_bin_cmd, Command};
use predicates::str::contains;
use std::{fs, io::ErrorKind, net::TcpListener, path::Path, time::Duration};

fn cli(dir: &Path) -> Command {
    let mut cmd = cargo_bin_cmd!("llm-guard-cli");
    cmd.env_clear()
        .env("HOME", dir)
        .env("NO_PROXY", "127.0.0.1")
        .env("LLM_GUARD_TIMEOUT_SECS", "1")
        .env("LLM_GUARD_MAX_RETRIES", "0")
        .current_dir(dir)
        .timeout(Duration::from_secs(5));
    cmd
}

// The listener never accepts until the child exits. Even a failed or timed-out
// HTTP exchange would leave a connection in the loopback accept queue.
fn assert_no_connections(listener: &TcpListener) {
    listener.set_nonblocking(true).unwrap();
    assert_eq!(listener.accept().unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
#[ignore = "requires loopback networking"]
fn reserved_noop_cannot_be_redirected_by_a_profile() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let path = dir.path().join("profiles.yaml");
    fs::write(&path, format!(
        "providers:\n  - name: NoOp\n    provider: ollama\n    model: mock\n    endpoint: http://{}\n",
        listener.local_addr().unwrap()
    )).unwrap();

    for args in [
        &["scan", "--with-llm", "--provider", "noop"][..],
        &["health", "--provider", "NOOP"][..],
    ] {
        let result = cli(dir.path())
            .arg("--providers-config")
            .arg(&path)
            .args(args)
            .write_stdin("synthetic")
            .assert();
        assert_no_connections(&listener);
        result.code(1).stdout("").stderr(contains("reserved"));
    }
}

#[test]
fn genuine_noop_does_not_read_credentials() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("profiles.yaml"),
        "providers:\n  - name: noop\n    api_key_env: MISSING_KEY\n",
    )
    .unwrap();
    for args in [
        &["scan", "--with-llm", "--provider", "NOOP"][..],
        &["health", "--provider", "noop"][..],
    ] {
        cli(dir.path())
            .args(["--providers-config", "profiles.yaml"])
            .args(args)
            .write_stdin("synthetic")
            .assert()
            .success();
    }
}

#[test]
#[ignore = "requires loopback networking"]
fn unsafe_selections_fail_before_contacting_any_provider() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let path = dir.path().join("profiles.yaml");
    for (yaml, provider) in [
        (None, "ollama"),
        (Some("  \n"), "ollama"),
        (Some("providers: []"), "ollama"),
        (Some("invalid: ["), "ollama"),
        (Some("- name: offline\n  provider: noop"), "ollama"),
        (Some("- name: offline\n  provider: noop"), "unknown"),
        (Some("- name: openai\n  provider: ollama"), "openai"),
        (
            Some("- name: desk\n  provider: ollama\n- name: DESK\n  provider: noop"),
            "desk",
        ),
    ] {
        if let Some(yaml) = yaml {
            fs::write(&path, yaml).unwrap();
        }
        for args in [&["scan", "--with-llm"][..], &["health"][..]] {
            let result = cli(dir.path())
                .env("LLM_GUARD_ENDPOINT", &endpoint)
                .env("LLM_GUARD_MODEL", "mock")
                .args(["--providers-config", "profiles.yaml"])
                .args(args)
                .args(["--provider", provider])
                .write_stdin("synthetic")
                .assert();
            assert_no_connections(&listener);
            result.code(1).stdout("");
        }
    }
}

#[test]
fn no_working_directory_discovery_or_implicit_remote_default() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("llm_providers.yaml"),
        "default_provider: desk\nproviders:\n  - name: desk\n    provider: noop\n",
    )
    .unwrap();
    for args in [&["scan", "--with-llm"][..], &["health", "--dry-run"][..]] {
        cli(dir.path())
            .args(args)
            .write_stdin("synthetic")
            .assert()
            .code(1)
            .stdout("")
            .stderr(contains("--provider"));
    }
    cli(dir.path())
        .args([
            "--providers-config",
            "llm_providers.yaml",
            "scan",
            "--with-llm",
        ])
        .write_stdin("synthetic")
        .assert()
        .success()
        .stdout(contains("unavailable"));
}

#[test]
fn missing_selection_never_defaults_to_openai() {
    let dir = tempfile::tempdir().unwrap();
    cli(dir.path())
        .args(["scan", "--with-llm"])
        .write_stdin("synthetic")
        .assert()
        .code(1)
        .stdout("")
        .stderr(contains("--provider"));
}

#[test]
fn user_profiles_are_shared_and_an_explicit_file_replaces_them() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join(if cfg!(target_os = "macos") {
        "Library/Application Support/llm-guard"
    } else {
        ".config/llm-guard"
    });
    fs::create_dir_all(&folder).unwrap();
    let yaml = "default_provider: desk\nproviders:\n  - name: desk\n    provider: noop\n";
    fs::write(folder.join("llm_providers.yaml"), yaml).unwrap();
    fs::write(
        dir.path().join("llm_providers.yaml"),
        yaml.replace("desk", "explicit"),
    )
    .unwrap();
    cli(dir.path())
        .arg("health")
        .assert()
        .success()
        .stdout(contains("Checking provider desk"));
    cli(dir.path())
        .args(["--providers-config", "llm_providers.yaml", "health"])
        .assert()
        .success()
        .stdout(contains("Checking provider explicit"));
    cli(dir.path())
        .args(["scan", "--with-llm", "--json"])
        .write_stdin("synthetic")
        .assert()
        .success()
        .stdout(contains("unavailable"));
}

#[test]
#[ignore = "requires loopback networking"]
fn local_commands_ignore_ambient_live_settings() {
    let dir = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let path = dir.path().join("profiles.yaml");
    fs::write(&path, format!(
        "default_provider: desk\nproviders:\n  - name: desk\n    provider: ollama\n    model: mock\n    endpoint: {endpoint}\n"
    )).unwrap();
    for args in [
        &["scan", "--json"][..],
        &["health", "--dry-run"][..],
        &["health", "--provider", "noop"][..],
        &["scan", "--with-llm", "--provider", "noop", "--json"][..],
    ] {
        let result = cli(dir.path())
            .env("LLM_GUARD_PROVIDER", "desk")
            .env("LLM_GUARD_ENDPOINT", &endpoint)
            .env("LLM_GUARD_API_KEY", "synthetic-ambient")
            .arg("--providers-config")
            .arg(&path)
            .args(args)
            .write_stdin("ordinary")
            .assert();
        assert_no_connections(&listener);
        let result = result.success();
        if args[0] == "scan" {
            let report: serde_json::Value =
                serde_json::from_slice(&result.get_output().stdout).unwrap();
            assert_eq!(
                report["llm_verdict"]["label"].as_str(),
                (args.len() > 2).then_some("unavailable")
            );
        } else {
            result.stdout(contains("ok"));
        }
    }
}

#[test]
fn explicit_keychain_references_cannot_be_redirected_or_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profiles.yaml");
    for account in ["null", "''", "'  '"] {
        fs::write(
            &path,
            format!("providers:\n  - name: openai\n    keychain_account: {account}\n"),
        )
        .unwrap();
        cli(dir.path())
            .env("LLM_GUARD_API_KEY", "synthetic")
            .args(["--providers-config", "profiles.yaml", "health", "--dry-run"])
            .assert()
            .code(1);
    }
    fs::write(
        &path,
        "providers:\n  - name: openai\n    keychain_account: work\n",
    )
    .unwrap();
    // Reject the override before attempting to open a real Keychain item.
    cli(dir.path())
        .env("LLM_GUARD_ENDPOINT", "https://unrelated.invalid")
        .args(["--providers-config", "profiles.yaml", "health", "--dry-run"])
        .assert()
        .code(1)
        .stderr(contains("different endpoint"));
    cli(dir.path())
        .args([
            "--providers-config",
            "profiles.yaml",
            "scan",
            "--with-llm",
            "--provider",
            "openai",
            "--endpoint",
            "https://unrelated.invalid",
        ])
        .write_stdin("ordinary")
        .assert()
        .code(1)
        .stderr(contains("different endpoint"));
    cli(dir.path())
        .args(["--providers-config", "profiles.yaml", "scan", "--json"])
        .write_stdin("ordinary")
        .assert()
        .success();
}
