use llm_guard_core::{DefaultScanner, FileRuleRepository, InputLimit, RiskConfig, ScanError};
use std::sync::Arc;
#[test]
fn downstream_can_distinguish_failures_without_parsing_strings() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Arc::new(FileRuleRepository::new(dir.path()));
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
    let scanner = DefaultScanner::with_config(repo.clone(), config);
    assert!(matches!(
        futures::executor::block_on(scanner.prepare()),
        Err(ScanError::Configuration(_))
    ));
    let err = futures::executor::block_on(DefaultScanner::new(repo).prepare())
        .err()
        .unwrap();
    assert!(matches!(err, ScanError::Compilation(_)));
    assert!(!format!("{err:?}").contains("sensitive-sentinel"));
    assert!(matches!(
        InputLimit::new(1).unwrap().check(2),
        Err(ScanError::Resource(_))
    ));
}
