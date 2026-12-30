#![forbid(unsafe_code)]
pub mod privacy;
mod report;
mod scanner;

pub use report::{render_report, OutputFormat};
pub use scanner::{
    default_scanner::{CompiledScanner, ReconciledEvidence, ScannerBuilder},
    file_repository::FileRuleRepository,
    ByteSpan, Detector, EffectivePack, FamilyContribution, Finding, FindingLimit,
    FindingValidationError, InputLimit, InvalidValue, LlmVerdict, PackError, PackIdentity,
    PackLayer, PackPin, RiskBand, RiskConfig, RiskThresholds, Rule, RuleFamily, RuleId, RuleKind,
    RulePack, RuleSourceError, RuleValidationError, ScanError, ScanReport, Score, ScoreBreakdown,
    ScoringStrategy, Span, Weight,
};
