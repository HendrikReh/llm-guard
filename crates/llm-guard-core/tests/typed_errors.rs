use llm_guard_core::{CompiledScanner, FileRuleRepository, InputLimit, RiskConfig, ScanError};

#[test]
fn downstream_can_distinguish_failures_without_parsing_strings() {
    let dir = tempfile::tempdir().unwrap();
    let repo = FileRuleRepository::new(dir.path());
    assert!(matches!(repo.load(), Err(ScanError::Source(_))));
    std::fs::write(
        dir.path().join("patterns.json"),
        r#"[{"id":"BAD","description":"test","weight":2,"pattern":"sensitive-sentinel("}]"#,
    )
    .unwrap();
    let config = RiskConfig {
        baseline_chars: 0,
        ..Default::default()
    };
    let scanner = CompiledScanner::builder().with_config(config);
    assert!(matches!(
        scanner.from_repository(&repo),
        Err(ScanError::Configuration(_))
    ));
    let err = CompiledScanner::builder()
        .from_repository(&repo)
        .err()
        .unwrap();
    assert!(matches!(err, ScanError::Compilation(_)));
    assert!(!format!("{err:?}").contains("sensitive-sentinel"));
    assert!(matches!(
        InputLimit::new(1).unwrap().check(2),
        Err(ScanError::Resource(_))
    ));
}
