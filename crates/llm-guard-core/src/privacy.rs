use once_cell::sync::Lazy;
use regex::{Captures, Regex};
use std::borrow::Cow;

// Mask before taking windows so a boundary cannot expose part of a recognized value.
// Keep the UTF-8 byte length unchanged: findings still point into the original input.
/// Replace recognized secrets while preserving byte offsets.
pub fn mask_sensitive(input: &str) -> Cow<'_, str> {
    static SENSITIVE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(concat!(
            r"(?i)[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}",
            r"|\b(?:sk-|gh[pousr]_|github_pat_|AIza)[a-z0-9_-]{8,}",
            r"|\bbearer\s+[a-z0-9._~+/-]+=*",
            r#"|\b(?:api[ _-]?key|(?:access[ _-]?)?token|password)["']?\s*[:=]\s*"#,
            r#"(?:bearer\s+[a-z0-9._~+/-]+=*|"(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?|[^\s"',;}]+)"#,
        ))
        .expect("static redaction regex must compile")
    });
    SENSITIVE.replace_all(input, |captures: &Captures<'_>| {
        "*".repeat(captures[0].len())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_common_secrets_without_shifting_byte_offsets() {
        for value in [
            "person@example.org",
            "sk-test-123456789",
            "ghp_abc123456789",
            "Bearer abc.def.ghi",
            "api_key = private123",
            "token: Bearer sensitive.abc.xyz",
            "password='several sensitive words'",
            r#""token": "very sensitive words""#,
            r#""token":"sensitive-é""#,
        ] {
            let text = format!("🦀 {value} test");
            let masked = mask_sensitive(&text);
            assert_eq!(masked.len(), text.len());
            assert!(masked.ends_with(" test"));
            assert!(!masked.contains(value));
            assert!(!masked.contains("sensitive"));
        }
    }
}
