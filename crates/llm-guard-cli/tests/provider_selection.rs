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
