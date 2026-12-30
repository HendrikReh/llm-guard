#![forbid(unsafe_code)]
pub mod privacy;
mod report;
mod scanner;

pub use report::{
    render_report, Disclosure, JsonFormat, OutputFormat, ReportFailure, ReviewMode,
    REPORT_SCHEMA_VERSION,
};
pub use scanner::{
    default_scanner::{
        CompiledScanner, FixedScore, ReconciledEvidence, ScannerBuilder, ScorePolicy, V2Assessment,
        V2Family, V2Finding, SCORING_V2,
    },
    file_repository::FileRuleRepository,
    ByteSpan, Detector, EffectivePack, FamilyContribution, Finding, FindingLimit,
    FindingValidationError, InputLimit, InvalidValue, LlmVerdict, PackError, PackIdentity,
    PackLayer, PackPin, RiskBand, RiskConfig, RiskThresholds, Rule, RuleFamily, RuleId, RuleKind,
    RulePack, RuleSourceError, RuleValidationError, ScanError, ScanReport, Score, ScoreBreakdown,
    ScoringStrategy, Span, Weight,
};
