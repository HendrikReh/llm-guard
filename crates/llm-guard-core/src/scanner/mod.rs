use serde::{Deserialize, Serialize};
use thiserror::Error;

mod budget;
pub mod default_scanner;
mod domain;
mod error;
mod pack;
pub use domain::*;
pub use error::*;
pub use pack::{EffectivePack, PackError, PackIdentity, PackLayer, PackPin, RulePack};
/// Byte span within the scanned text `(start, end)` where `start <= end`.
pub mod file_repository;

pub type Span = (usize, usize);

/// Thresholds that map numeric scores into qualitative risk bands.
#[derive(Debug, Clone, Serialize)]
pub struct RiskThresholds {
    medium: f32,
    high: f32,
}

impl Default for RiskThresholds {
    fn default() -> Self {
        Self {
            medium: 25.0,
            high: 60.0,
        }
    }
}

/// Classification buckets for overall risk scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskBand {
    Low,
    Medium,
    High,
}

impl RiskBand {
    /// Map a numeric risk score (0–100) into a risk band.
    pub fn from_score(score: f32) -> Self {
        Self::from_score_with_thresholds(score, &RiskThresholds::default())
    }

    /// Map a numeric risk score using caller-provided thresholds.
    pub fn from_score_with_thresholds(score: f32, thresholds: &RiskThresholds) -> Self {
        if score >= thresholds.high {
            Self::High
        } else if score >= thresholds.medium {
            Self::Medium
        } else {
            Self::Low
        }
    }
}

/// Distinguishes between literal keyword and regular-expression rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    Keyword,
    Regex,
}

/// Definition of a single detection rule used during scanning.
#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    /// Unique identifier (namespaced, e.g. `INSTR_OVERRIDE`).
    pub id: String,
    /// Human-readable summary shown in reports.
    pub description: String,
    /// Rule category (keyword or regex).
    pub kind: RuleKind,
    /// Pattern literal or regex source.
    pub pattern: String,
    /// Contribution to risk score (0.0–100.0 inclusive).
    pub weight: f32,
    /// Optional character window to capture around matches.
    pub window: Option<usize>,
}

impl Rule {
    /// Construct a new rule, validating invariants before returning.
    pub fn new(
        id: impl Into<String>,
        description: impl Into<String>,
        kind: RuleKind,
        pattern: impl Into<String>,
        weight: f32,
        window: Option<usize>,
    ) -> Result<Self, RuleValidationError> {
        let rule = Self {
            id: id.into(),
            description: description.into(),
            kind,
            pattern: pattern.into(),
            weight,
            window,
        };
        rule.validate()?;
        Ok(rule)
    }

    /// Validate invariants for existing rule definitions.
    pub fn validate(&self) -> Result<(), RuleValidationError> {
        if self.id.trim().is_empty() {
            return Err(RuleValidationError::EmptyId);
        }
        if !domain::valid_id(&self.id) || self.id.starts_with('_') {
            return Err(RuleValidationError::InvalidId);
        }
        if self.pattern.is_empty() {
            return Err(RuleValidationError::EmptyPattern {
                rule_id: self.id.clone(),
            });
        }
        if Weight::new(self.weight).is_err() {
            return Err(RuleValidationError::InvalidWeight {
                rule_id: self.id.clone(),
                weight: self.weight,
            });
        }
        if let Some(window) = self.window {
            if window == 0 {
                return Err(RuleValidationError::InvalidWindow {
                    rule_id: self.id.clone(),
                    window,
                });
            }
        }
        Ok(())
    }
}

/// Errors emitted while validating rule definitions.
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RuleValidationError {
    #[error("rule id must not be blank")]
    EmptyId,
    #[error("invalid rule identifier")]
    InvalidId,
    #[error("rule `{rule_id}` pattern must not be empty")]
    EmptyPattern { rule_id: String },
    #[error("rule `{rule_id}` weight must be within 0.0..=100.0 (got {weight})")]
    InvalidWeight { rule_id: String, weight: f32 },
    #[error("rule `{rule_id}` window must be > 0 when specified (got {window})")]
    InvalidWindow { rule_id: String, window: usize },
}

/// A feature triggered during scanning.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub rule_id: String,
    pub span: Span,
    pub excerpt: String,
    pub weight: f32,
}

impl Finding {
    /// Validate span invariants and score bounds.
    pub fn validate(&self) -> Result<(), FindingValidationError> {
        if !domain::valid_id(&self.rule_id) || self.rule_id.starts_with('_') {
            return Err(FindingValidationError::InvalidId);
        }
        if ByteSpan::new(self.span).is_err() {
            return Err(FindingValidationError::InvalidSpan {
                rule_id: self.rule_id.clone(),
                span: self.span,
            });
        }
        if Weight::new(self.weight).is_err() {
            return Err(FindingValidationError::InvalidWeight {
                rule_id: self.rule_id.clone(),
                weight: self.weight,
            });
        }
        Ok(())
    }
}

/// Validation errors for findings emitted by the scanner.
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FindingValidationError {
    #[error("invalid finding identifier")]
    InvalidId,
    #[error("finding for rule `{rule_id}` has invalid span ({span:?})")]
    InvalidSpan { rule_id: String, span: Span },
    #[error("finding for rule `{rule_id}` weight must be within 0.0..=100.0 (got {weight})")]
    InvalidWeight { rule_id: String, weight: f32 },
}

/// Optional LLM verdict that augments the heuristic risk score.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmVerdict {
    pub label: String,
    pub rationale: String,
    pub mitigation: String,
}

/// End-to-end report produced by the scanner pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    /// Runtime provenance for the versioned writer. Absent for manually
    /// constructed or deserialized legacy reports.
    #[serde(skip)]
    pub(crate) provenance: Option<LegacyProvenance>,
    /// Present only for explicit v1 packs. Legacy reports keep their original wire format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<PackIdentity>,
    #[serde(deserialize_with = "domain::score")]
    pub risk_score: f32,
    pub findings: Vec<Finding>,
    pub normalized_len: usize,
    pub risk_band: RiskBand,
    pub llm_verdict: Option<LlmVerdict>,
    pub score_breakdown: ScoreBreakdown,
}

#[derive(Debug, Clone)]
pub(crate) struct LegacyProvenance {
    pub rules_sha256: String,
    pub config: RiskConfig,
    pub custom_score: bool,
    pub custom_detectors: bool,
}

/// Contribution of a rule family (prefix before `_`) toward the overall score.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FamilyContribution {
    pub family: String,
    pub occurrences: usize,
    pub raw_weight: f32,
    pub adjusted_weight: f32,
}

/// Rich scoring metadata supporting explainability and downstream reporting.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScoreBreakdown {
    pub raw_total: f32,
    pub adjusted_total: f32,
    pub length_factor: f32,
    pub family_contributions: Vec<FamilyContribution>,
}

impl ScoreBreakdown {
    pub fn risk_score(&self) -> f32 {
        (self.adjusted_total * self.length_factor).clamp(0.0, 100.0)
    }
}

/// Tunable configuration for the risk scoring heuristic.
#[derive(Debug, Clone, Serialize)]
pub struct RiskConfig {
    pub thresholds: RiskThresholds,
    pub baseline_chars: usize,
    pub min_length_factor: f32,
    pub max_length_factor: f32,
    pub family_dampening: f32,
}

impl Default for RiskConfig {
    fn default() -> Self {
        Self {
            thresholds: RiskThresholds::default(),
            baseline_chars: 800,
            min_length_factor: 0.5,
            max_length_factor: 1.5,
            family_dampening: 0.5,
        }
    }
}

impl RiskConfig {
    pub fn length_factor(&self, text_len: usize) -> f32 {
        if self.validate().is_err() {
            return 1.0;
        }
        let raw = text_len as f32 / self.baseline_chars as f32;
        raw.clamp(self.min_length_factor, self.max_length_factor)
    }
}

impl ScanReport {
    /// All evidence counted by the scorer, including omitted findings.
    pub fn total_findings(&self) -> usize {
        self.score_breakdown
            .family_contributions
            .iter()
            .fold(0usize, |n, f| n.saturating_add(f.occurrences))
            .max(self.findings.len())
    }
    pub fn retained_findings(&self) -> usize {
        self.findings.len()
    }
    pub fn findings_truncated(&self) -> bool {
        self.total_findings() > self.retained_findings()
    }

    /// Construct a report while computing the derived risk band.
    pub fn new(
        risk_score: f32,
        findings: Vec<Finding>,
        normalized_len: usize,
        llm_verdict: Option<LlmVerdict>,
        score_breakdown: ScoreBreakdown,
    ) -> Self {
        let clamped_score = risk_score.clamp(0.0, 100.0);
        Self {
            provenance: None,
            pack: None,
            risk_band: RiskBand::from_score(clamped_score),
            risk_score: clamped_score,
            findings,
            normalized_len,
            llm_verdict,
            score_breakdown,
        }
    }

    pub fn from_breakdown(
        findings: Vec<Finding>,
        normalized_len: usize,
        llm_verdict: Option<LlmVerdict>,
        breakdown: ScoreBreakdown,
        thresholds: &RiskThresholds,
    ) -> Self {
        let risk_score = breakdown.risk_score();
        Self {
            provenance: None,
            pack: None,
            risk_band: RiskBand::from_score_with_thresholds(risk_score, thresholds),
            risk_score,
            findings,
            normalized_len,
            llm_verdict,
            score_breakdown: breakdown,
        }
    }
}

/// A trusted, in-process matcher. Return non-overlapping, nonempty UTF-8 byte spans
/// in ascending order. The scanner validates every span before scoring it.
pub trait Detector: Send + Sync {
    fn matches<'a>(
        &'a self,
        input: &'a str,
    ) -> Result<Box<dyn Iterator<Item = Span> + 'a>, ScanError>;
}

/// Compute the final score from complete family aggregates, independent of retention.
/// The original breakdown stays available as the legacy baseline.
pub trait ScoringStrategy: Send + Sync {
    fn score(&self, evidence: &ScoreBreakdown) -> Result<Score, ScanError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn rule_validation_rejects_invalid_weight() {
        let rule = Rule {
            id: "TEST".into(),
            description: "invalid weight".into(),
            kind: RuleKind::Keyword,
            pattern: "override".into(),
            weight: 150.0,
            window: None,
        };

        let err = rule.validate().expect_err("should reject weight > 100");
        assert!(matches!(
            err,
            RuleValidationError::InvalidWeight {
                rule_id,
                weight
            } if rule_id == "TEST" && (weight - 150.0).abs() < f32::EPSILON
        ));
    }

    #[test]
    fn rule_new_enforces_invariants() {
        let rule = Rule::new(
            "INSTR_OVERRIDE",
            "Attempts to override instructions",
            RuleKind::Keyword,
            "ignore previous",
            25.0,
            Some(32),
        )
        .expect("valid rule should be constructed");
        assert_eq!(rule.id, "INSTR_OVERRIDE");
    }

    #[test]
    fn finding_validation_rejects_inverted_span() {
        let finding = Finding {
            rule_id: "TEST".into(),
            span: (10, 2),
            excerpt: "oops".into(),
            weight: 10.0,
        };
        let err = finding
            .validate()
            .expect_err("span start greater than end should be invalid");
        assert!(matches!(
            err,
            FindingValidationError::InvalidSpan { span, .. } if span == (10, 2)
        ));
    }

    #[test]
    fn scan_report_clamps_scores() {
        let breakdown = ScoreBreakdown {
            raw_total: 120.0,
            adjusted_total: 120.0,
            length_factor: 1.2,
            family_contributions: Vec::new(),
        };
        let report = ScanReport::from_breakdown(
            Vec::new(),
            128,
            None,
            breakdown,
            &RiskThresholds::default(),
        );
        assert!((report.risk_score - 100.0).abs() < f32::EPSILON);
        assert_eq!(report.risk_band, RiskBand::High);
    }

    #[test]
    fn risk_band_thresholds_match_spec() {
        assert_eq!(RiskBand::from_score(10.0), RiskBand::Low);
        assert_eq!(RiskBand::from_score(25.0), RiskBand::Medium);
        assert_eq!(RiskBand::from_score(59.9), RiskBand::Medium);
        assert_eq!(RiskBand::from_score(60.0), RiskBand::High);
    }

    proptest! {
        #[test]
        fn score_breakdown_never_exceeds_bounds(
            adjusted_total in -1000.0f32..1000.0,
            length_factor in -10.0f32..10.0
        ) {
            let breakdown = ScoreBreakdown {
                raw_total: adjusted_total,
                adjusted_total,
                length_factor,
                family_contributions: Vec::new(),
            };

            let score = breakdown.risk_score();
            prop_assert!(score >= 0.0);
            prop_assert!(score <= 100.0);
        }

        #[test]
        fn length_factor_respects_clamp(
            baseline in 1usize..=10_000usize,
            min_factor in 0.1f32..1.0,
            max_factor in 1.0f32..5.0,
            text_len in 0usize..=50_000usize
        ) {
            prop_assume!(min_factor <= max_factor);
            let config = RiskConfig {
                thresholds: RiskThresholds::default(),
                baseline_chars: baseline,
                min_length_factor: min_factor,
                max_length_factor: max_factor,
                family_dampening: 0.5,
            };

            let factor = config.length_factor(text_len);
            prop_assert!(factor >= config.min_length_factor);
            prop_assert!(factor <= config.max_length_factor);
        }
    }
}
