//! Compile this as a downstream consumer using only root imports.
use llm_guard_core::{
    CompiledScanner, Detector, FindingLimit, Rule, RuleId, RuleKind, ScanError, Score,
    ScoreBreakdown, ScoringStrategy, Span,
};

struct Marker;
impl Detector for Marker {
    fn matches<'a>(
        &'a self,
        text: &'a str,
    ) -> Result<Box<dyn Iterator<Item = Span> + 'a>, ScanError> {
        Ok(Box::new(
            text.match_indices("⚑").map(|(i, s)| (i, i + s.len())),
        ))
    }
}
struct RawTotal;
impl ScoringStrategy for RawTotal {
    fn score(&self, evidence: &ScoreBreakdown) -> Result<Score, ScanError> {
        Ok(Score::new(evidence.raw_total.min(100.0))?)
    }
}

fn main() -> Result<(), ScanError> {
    let rule = Rule::new(
        "LOCAL_MARKER",
        "Review marker",
        RuleKind::Keyword,
        "flag",
        35.0,
        None,
    )?;
    let scanner = CompiledScanner::builder()
        .with_detector(RuleId::new(rule.id.clone())?, Marker)
        .with_scoring(RawTotal)
        .with_finding_limit(FindingLimit::new(1)?)
        .build(&[rule])?;
    let report = scanner.scan("⚑ flag ⚑")?;
    assert_eq!(report.total_findings(), 2);
    assert_eq!(report.findings[0].span, (0, 3));
    assert_eq!(report.risk_score, 70.);
    Ok(())
}
