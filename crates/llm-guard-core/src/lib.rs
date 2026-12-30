#![forbid(unsafe_code)]
pub mod privacy;
mod report;
mod scanner;

pub use report::{render_report, OutputFormat};
pub use scanner::{
    default_scanner::{CompiledScanner, ScannerBuilder},
    file_repository::FileRuleRepository,
    ByteSpan, Detector, FamilyContribution, Finding, FindingLimit, FindingValidationError,
    InputLimit, InvalidValue, LlmVerdict, RiskBand, RiskConfig, RiskThresholds, Rule, RuleFamily,
    RuleId, RuleKind, RuleSourceError, RuleValidationError, ScanError, ScanReport, Score,
    ScoreBreakdown, ScoringStrategy, Span, Weight,
};
