#![forbid(unsafe_code)]
use std::sync::Arc;

use llm_guard_core::{render_report, DefaultScanner, FileRuleRepository, OutputFormat, Scanner};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn max_input_chars() -> usize {
    4096
}

/// Return the CLI's JSON report. Keep the synchronous work on the browser's main thread small.
#[wasm_bindgen]
pub async fn scan(input: String) -> Result<String, JsError> {
    if input.chars().count() > max_input_chars() {
        return Err(JsError::new("Prompt exceeds the browser size limit."));
    }
    let scanner = DefaultScanner::new(Arc::new(FileRuleRepository::bundled()));
    let report = scanner
        .scan(&input)
        .await
        .map_err(|error| JsError::new(&error.to_string()))?;
    render_report(&report, OutputFormat::Json).map_err(|error| JsError::new(&error.to_string()))
}
