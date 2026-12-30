use llm_guard_core::{
    CompiledScanner, FileRuleRepository, PackError, Rule, RuleKind, RulePack, ScanError,
};
use std::fs;

fn rule(id: usize, kind: RuleKind, pattern: &str) -> Rule {
    Rule::new(format!("ID{id}"), "test", kind, pattern, 1.0, None).unwrap()
}
fn build(rules: &[Rule]) -> Result<CompiledScanner, ScanError> {
    CompiledScanner::builder().build(rules)
}

#[test]
fn exact_file_rule_pattern_and_keyword_limits() {
    let mut bytes = include_bytes!("../../../rules/bundled.v1.json").to_vec();
    bytes.resize(5 * 1024 * 1024, b' ');
    RulePack::read(bytes.as_slice()).unwrap();
    bytes.push(b' ');
    assert!(matches!(
        RulePack::read(bytes.as_slice()),
        Err(PackError::Limit)
    ));
    let mut rules: Vec<_> = (0..1000)
        .map(|id| rule(id, RuleKind::Keyword, "x"))
        .collect();
    build(&rules).unwrap();
    rules.push(rule(1000, RuleKind::Keyword, "y"));
    assert!(matches!(build(&rules), Err(ScanError::Resource(_))));
    let mut exact: Vec<_> = (0..64)
        .map(|id| rule(id, RuleKind::Keyword, &"k".repeat(4096)))
        .collect();
    build(&exact).unwrap();
    exact.push(rule(64, RuleKind::Keyword, "k"));
    assert!(matches!(build(&exact), Err(ScanError::Resource(_))));
    assert!(matches!(
        build(&[rule(0, RuleKind::Regex, &"r".repeat(4097))]),
        Err(ScanError::Resource(_))
    ));
}

#[test]
fn expanded_regex_and_aggregate_fail_closed() {
    let single = rule(0, RuleKind::Regex, r"sentinel(?:[a-z]{1000}){1000}");
    let err = build(&[single]).err().unwrap();
    assert!(matches!(err, ScanError::Resource(_)));
    assert!(!format!("{err:?}").contains("sentinel"));
    let many: Vec<_> = (0..1000)
        .map(|id| rule(id, RuleKind::Regex, r"[ab]{1500}"))
        .collect();
    build(&many[..1]).unwrap();
    assert!(matches!(
        build(&many),
        Err(ScanError::Resource("compiled matcher bytes")
            | ScanError::Resource("regex compilation bytes"))
    ));
}

#[test]
fn rejected_legacy_reload_preserves_identity_and_results() {
    let dir = tempfile::tempdir().unwrap();
    let repo = FileRuleRepository::new(dir.path());
    let mut scanner = CompiledScanner::builder()
        .build_pack(&RulePack::bundled().unwrap())
        .unwrap();
    let before = scanner.scan("api key").unwrap();
    let file = dir.path().join("keywords.txt");
    fs::write(&file, "x".repeat(5 * 1024 * 1024 + 1)).unwrap();
    assert!(matches!(scanner.reload(&repo), Err(ScanError::Resource(_))));
    fs::write(file, format!("X|1|test|{}", "x".repeat(4097))).unwrap();
    assert!(matches!(scanner.reload(&repo), Err(ScanError::Resource(_))));
    let after = scanner.scan("api key").unwrap();
    assert_eq!(before.pack, after.pack);
    assert_eq!(before.risk_score, after.risk_score);
}

#[test]
fn composition_charges_all_sources_including_replacements() {
    use llm_guard_core::{EffectivePack, PackLayer};
    let layer = |name: &str, n: usize, pad: usize| {
        let rules:Vec<_>=(0..n).map(|id|serde_json::json!({"id":format!("{name}{id}"),"family":"demo","description":"test","weight":1,"enabled":true,"pattern":"x","detector":"keyword","case":"sensitive"})).collect();
        let mut source=serde_json::to_vec(&serde_json::json!({"schema_version":1,"pack_id":name,"pack_version":"1","description":"test","rules":rules})).unwrap();
        source.resize(source.len().max(pad), b' ');
        let pack = RulePack::from_json(&source).unwrap();
        PackLayer {
            pin: pack.pin().unwrap(),
            pack,
            overrides: vec![],
        }
    };
    let half = 5 * 1024 * 1024 / 2;
    EffectivePack::compose([layer("a", 500, half), layer("b", 500, half)], &[]).unwrap();
    assert!(matches!(
        EffectivePack::compose([layer("a", 500, 0), layer("b", 501, 0)], &[]),
        Err(PackError::Limit)
    ));
    assert!(matches!(
        EffectivePack::compose([layer("a", 1, half), layer("b", 1, half + 1)], &[]),
        Err(PackError::Limit)
    ));
    assert!(matches!(
        EffectivePack::compose((0..17).map(|i| layer(&format!("t{i}z"), 1, 0)), &[]),
        Err(PackError::Limit)
    ));
}
