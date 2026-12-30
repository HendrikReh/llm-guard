//! Native review clients. The scanner can be used without this crate.
#![forbid(unsafe_code)]
pub mod llm;
pub use llm::*;
use llm_guard_core::{self as scanner, privacy};
#[cfg(test)]
use llm_guard_core::{RiskThresholds, ScoreBreakdown};

/// Transitional facade for applications that imported the old combined API.
/// Use `use llm_guard_providers::compat as llm_guard_core;` in legacy modules.
pub mod compat {
    pub use crate::{build_client, llm, LlmClient, LlmSettings, NoopLlmClient, OpenAiClient};
    pub use llm_guard_core::*;
}
