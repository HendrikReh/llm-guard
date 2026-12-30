#![forbid(unsafe_code)]
use std::sync::LazyLock;

use llm_guard_core::{CompiledScanner, Disclosure, JsonFormat, ScanError};
use wasm_bindgen::prelude::*;

#[cfg(test)]
static BUILDS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// One immutable snapshot per loaded WASM instance. Share only compiled rules,
// including a deterministic initialization failure, never a prompt or report.
static SCANNER: LazyLock<Result<CompiledScanner, ScanError>> = LazyLock::new(|| {
    #[cfg(test)]
    BUILDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    CompiledScanner::bundled()
});

#[wasm_bindgen]
pub fn max_input_chars() -> usize {
    4096
}

/// Preserve the Promise API. Matching runs synchronously on the browser thread.
#[wasm_bindgen]
pub async fn scan(input: String) -> Result<String, JsError> {
    scan_json(&input).map_err(JsError::new)
}

fn scan_json(input: &str) -> Result<String, &'static str> {
    // Reject at the first excess Unicode scalar, before initializing the engine.
    if input.chars().nth(max_input_chars()).is_some() {
        return Err("Prompt exceeds the browser size limit.");
    }
    let scanner = SCANNER
        .as_ref()
        .map_err(|_| "Bundled scanner unavailable.")?;
    let report = scanner
        .scan_with_disclosure(input, Disclosure::Standard)
        .map_err(|_| "Local scan incomplete.")?;
    let mut out = Vec::new();
    JsonFormat::Pretty
        .write_report(&mut out, Ok(&report), Disclosure::Standard)
        .map_err(|_| "Could not write the scan report.")?;
    String::from_utf8(out).map_err(|_| "Could not encode the scan report.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn only_valid_scans_initialize_the_shared_engine() {
        let boundary = "🦀".repeat(max_input_chars());
        let oversized = format!("{boundary}a");
        assert!(scan_json(&oversized).is_err());
        assert_eq!(BUILDS.load(Ordering::Relaxed), 0);

        let clean = scan_json(&boundary).unwrap();
        let dense = scan_json(&"api key ".repeat(512)).unwrap();
        assert_ne!(clean, dense);
        assert!(scan_json(&oversized).is_err());
        assert_eq!(scan_json(&boundary).unwrap(), clean);
        assert_eq!(BUILDS.load(Ordering::Relaxed), 1);
    }
}
