#![forbid(unsafe_code)]
#[cfg(not(target_arch = "wasm32"))]
pub mod llm;
mod privacy;
pub mod report;
pub mod scanner;

#[cfg(not(target_arch = "wasm32"))]
pub use llm::{build_client, LlmClient, LlmSettings, NoopLlmClient, OpenAiClient};
pub use report::{render_report, OutputFormat};
pub use scanner::{
    default_scanner::DefaultScanner, file_repository::FileRuleRepository, ByteSpan,
    FamilyContribution, Finding, FindingLimit, FindingValidationError, InputLimit, InvalidValue,
    LlmVerdict, RiskBand, RiskConfig, RiskThresholds, Rule, RuleFamily, RuleId, RuleKind,
    RuleRepository, RuleSourceError, RuleValidationError, ScanError, ScanReport, Scanner, Score,
    ScoreBreakdown, Span, VerdictProvider, Weight,
};
