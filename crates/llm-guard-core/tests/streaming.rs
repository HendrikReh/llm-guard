use llm_guard_core::{CompiledScanner, Disclosure, JsonFormat, ScanError, ScorePolicy};
use serde_json::{json, Value};
use std::io::{self, Write};

#[test]
fn disclosure_can_narrow_both_models_without_changing_counts() {
    let scanner = CompiledScanner::bundled().unwrap();
    let text = "🦀 private context\napi key token=secret";
    let legacy = scanner.scan(text).unwrap();
    let v2 = scanner
        .score_v2_with_disclosure(text, Disclosure::Masked)
        .unwrap();
    let policy = ScorePolicy::new(1, 2).unwrap();
    for mode in [
        Disclosure::Minimal,
        Disclosure::Standard,
        Disclosure::Masked,
    ] {
        let mut bytes = vec![];
        JsonFormat::Line
            .write_report(&mut bytes, Ok(&legacy), mode)
            .unwrap();
        JsonFormat::Line
            .write_v2(&mut bytes, Ok(&v2), policy, mode)
            .unwrap();
        let data = String::from_utf8(bytes).unwrap();
        assert_eq!(data.lines().count(), 2);
        assert!(data.ends_with('\n'));
        assert!(!data.contains("secret"));
        assert_eq!(data.contains("private context"), mode == Disclosure::Masked);
        for (i, line) in data.lines().enumerate() {
            let r: Value = serde_json::from_str(line).unwrap();
            assert_eq!(r["status"], "complete");
            assert_eq!(r["total_findings"], 1);
            assert_eq!(r["retained_findings"], 1);
            assert_eq!(r["findings_truncated"], false);
            if i == 1 {
                assert_eq!(r["risk_band"], "high");
                assert_eq!(r["score_hundredths"], v2.score.hundredths());
            }
            if mode == Disclosure::Minimal {
                assert_eq!(r["disclosed_findings"], 0);
                for key in ["findings", "llm_verdict", "breakdown", "families", "pack"] {
                    assert!(r.get(key).is_none());
                }
            } else {
                assert_eq!(r["disclosed_findings"], 1);
                assert_eq!(
                    r["findings"][0].get("excerpt").is_some(),
                    mode == Disclosure::Masked
                );
            }
        }
        if mode != Disclosure::Masked {
            assert!(
                scanner.scan_with_disclosure(text, mode).unwrap().findings[0]
                    .excerpt
                    .is_empty()
            );
            assert!(scanner
                .score_v2_with_disclosure(text, mode)
                .unwrap()
                .findings[0]
                .excerpt
                .is_none());
        }
    }
}

#[test]
fn exhaustion_never_serializes_a_score_or_error_payload() {
    let error = ScanError::Resource("sensitive context");
    for format in [JsonFormat::Line, JsonFormat::Pretty] {
        let mut out = vec![];
        format
            .write_report(&mut out, Err(&error), Disclosure::Masked)
            .unwrap();
        let mut expected = json!({"schema_version":1, "engine_version":env!("CARGO_PKG_VERSION"),
            "status":"incomplete","reason":"resource_limit","exit_code":1,
            "disclosure":"masked","review":"off","provider_status":"not_requested"});
        assert_eq!(serde_json::from_slice::<Value>(&out).unwrap(), expected);
        expected["disclosure"] = "standard".into();
        out.clear();
        format
            .write_v2(
                &mut out,
                Err(&error),
                ScorePolicy::default(),
                Disclosure::Standard,
            )
            .unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&out).unwrap(), expected);
    }
}

#[derive(Default)]
struct ShortWriter {
    bytes: Vec<u8>,
    largest_request: usize,
}

impl Write for ShortWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.largest_request = self.largest_request.max(data.len());
        let n = 3.min(data.len());
        self.bytes.extend_from_slice(&data[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn streams_to_short_writers_and_propagates_body_and_delimiter_failures() {
    let scanner = CompiledScanner::bundled().unwrap();
    let report = scanner.scan(&"api key ".repeat(120)).unwrap();
    for format in [JsonFormat::Line, JsonFormat::Pretty] {
        let mut sink = ShortWriter::default();
        format
            .write_report(&mut sink, Ok(&report), Disclosure::Standard)
            .unwrap();
        assert!(sink.largest_request < 1024);
        assert!(sink.bytes.len() > 4096);
        let r: Value = serde_json::from_slice(&sink.bytes).unwrap();
        assert_eq!(r["total_findings"], 120);
        assert_eq!(r["findings"].as_array().unwrap().len(), 100);
        for length in [32, sink.bytes.len() - 1] {
            let mut short = vec![0; length];
            let err = format
                .write_report(short.as_mut_slice(), Ok(&report), Disclosure::Standard)
                .unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::WriteZero);
        }
    }
}

#[test]
fn candidate_and_incomplete_records_match_schema_fixtures() {
    let scanner = CompiledScanner::bundled().unwrap();
    let mut out = Vec::new();
    JsonFormat::Line
        .write_v2(
            &mut out,
            scanner.score_v2("api key").as_ref(),
            ScorePolicy::default(),
            Disclosure::Standard,
        )
        .unwrap();
    for error in [ScanError::Detector, ScanError::Resource("sensitive")] {
        JsonFormat::Line
            .write_report(&mut out, Err(&error), Disclosure::Standard)
            .unwrap();
    }
    JsonFormat::Line
        .write_failure(
            &mut out,
            llm_guard_core::ReportFailure::ScanError,
            Disclosure::Standard,
            llm_guard_core::ReviewMode::Off,
        )
        .unwrap();
    let records = |lines: &str| {
        lines
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        records(std::str::from_utf8(&out).unwrap()),
        records(include_str!("fixtures/report-v1.jsonl"))
    );
}

#[test]
fn legacy_policy_and_rule_identity_follow_the_compiled_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keywords.txt");
    let repo = llm_guard_core::FileRuleRepository::new(dir.path());
    std::fs::write(&path, "A|20|sample|alpha").unwrap();
    let mut scanner = CompiledScanner::builder()
        .with_config(llm_guard_core::RiskConfig {
            thresholds: llm_guard_core::RiskThresholds::new(1.0, 5.0).unwrap(),
            ..Default::default()
        })
        .from_repository(&repo)
        .unwrap();
    let first = scanner.scan("alpha").unwrap();
    let digest = scanner.rules_sha256().to_owned();
    std::fs::write(&path, "A|30|sample|beta").unwrap();
    scanner.reload(&repo).unwrap();
    assert_ne!(digest, scanner.rules_sha256());
    let mut bytes = vec![];
    JsonFormat::Line
        .write_report(&mut bytes, Ok(&first), Disclosure::Minimal)
        .unwrap();
    let r: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(r["rules_sha256"], digest);
    assert_eq!(r["policy"], json!({"medium":1.0,"high":5.0}));
    assert_eq!(r["exit_code"], 3);
}
