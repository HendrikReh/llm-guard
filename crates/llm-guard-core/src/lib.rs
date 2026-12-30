#![forbid(unsafe_code)]
pub mod privacy;
pub mod report;
pub mod scanner;

pub use report::{render_report, OutputFormat};
pub use scanner::{
    default_scanner::{CompiledScanner, DefaultScanner, ScannerBuilder},
    file_repository::FileRuleRepository,
    ByteSpan, FamilyContribution, Finding, FindingLimit, FindingValidationError, InputLimit,
    InvalidValue, LlmVerdict, RiskBand, RiskConfig, RiskThresholds, Rule, RuleFamily, RuleId,
    RuleKind, RuleRepository, RuleSourceError, RuleValidationError, ScanError, ScanReport, Scanner,
    Score, ScoreBreakdown, Span, VerdictProvider, Weight,
};
