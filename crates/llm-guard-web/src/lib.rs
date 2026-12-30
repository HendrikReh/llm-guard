#![forbid(unsafe_code)]
use std::cell::OnceCell;

use llm_guard_core::{render_report, CompiledScanner, OutputFormat, ScanError};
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
    thread_local! {
        static SCANNER: OnceCell<Result<CompiledScanner, ScanError>> = const { OnceCell::new() };
    }
    let report = SCANNER.with(|cell| {
        let scanner = cell
            .get_or_init(CompiledScanner::bundled)
            .as_ref()
            .map_err(|e| JsError::new(&e.to_string()))?;
        scanner
            .scan(&input)
            .map_err(|e| JsError::new(&e.to_string()))
    })?;
    render_report(&report, OutputFormat::Json).map_err(|error| JsError::new(&error.to_string()))
}
