use assert_cmd::cargo::cargo_bin_cmd;
use serde_json::{json, Value};
use std::fs;

#[test]
fn pinned_relative_file_and_embedded_pack_are_equivalent() {
    let home = tempfile::tempdir().unwrap();
    let cli = || {
        let mut c = cargo_bin_cmd!("llm-guard-cli");
        c.env_clear().env("HOME", home.path());
        c
    };
    let input = include_str!("../../../rules/bundled.v1.json");
    let file = home.path().join("pack.json");
    fs::write(&file, input).unwrap();
    let pin = cli()
        .arg("pack-pin")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    cli()
        .args(["pack-pin", "--file"])
        .arg(&file)
        .assert()
        .success()
        .stdout(pin.clone());
    let pin: Value = serde_json::from_slice(&pin).unwrap();
    let manifest = home.path().join("plan.json");
    let mut plan = json!({"schema_version":1,"layers":[{"pin":pin}],"disable":["DATA_EXFIL"]});
    let scan = || {
        let mut cmd = cli();
        cmd.args(["scan", "--json", "--pack-manifest"])
            .arg(&manifest)
            .write_stdin("api key");
        cmd
    };
    fs::write(&manifest, plan.to_string()).unwrap();
    let output = scan().assert().success().get_output().stdout.clone();
    let report: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(report["pack"]["disabled"], json!(["DATA_EXFIL"]));
    assert_eq!(report["findings"], json!([]));
    plan["layers"][0]["file"] = json!("pack.json");
    fs::write(&manifest, plan.to_string()).unwrap();
    scan().assert().success().stdout(output);
    scan().args(["--rules-dir", "rules"]).assert().failure();
    cli()
        .args(["--rules-dir", "rules", "scan", "--pack-manifest"])
        .arg(&manifest)
        .write_stdin("api key")
        .assert()
        .failure()
        .stdout("");
    cli()
        .args([
            "scan",
            "--pack-manifest",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../examples/bundled.manifest.json"
            ),
        ])
        .write_stdin("ordinary")
        .assert()
        .success();
    fs::write(&file, input.replace("api key", "replaced")).unwrap();
    let result = scan().assert().code(1);
    let error: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(error["reason"], "rules");
    assert_eq!(error["status"], "failed");
    assert!(error.get("risk_band").is_none());
    plan["schema_version"] = json!(2);
    fs::write(&manifest, plan.to_string()).unwrap();
    scan().assert().code(1);
}
