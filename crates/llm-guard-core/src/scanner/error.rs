use thiserror::Error;

/// Errors from portable scanning. Never retain prompts or regex source text.
#[derive(Clone, Debug, Error)]
#[non_exhaustive]
pub enum ScanError {
    #[error("invalid scanner configuration: {0}")]
    Configuration(#[from] super::InvalidValue),
    #[error("invalid rule: {0}")]
    Rule(#[from] super::RuleValidationError),
    #[error(transparent)]
    Source(#[from] RuleSourceError),
    #[error("invalid regex pattern for rule {0}")]
    Compilation(String),
    #[error("failed to compile keyword automaton")]
    Keywords,
    #[error("scanner resource limit exceeded: {0}")]
    Resource(&'static str),
    #[error("invalid detector output")]
    Detector,
}

/// Rule source errors are safe to translate into CLI or Inspector diagnostics.
#[derive(Clone, Debug, Error)]
#[non_exhaustive]
pub enum RuleSourceError {
    #[error("failed to read {file} ({kind})")]
    Read {
        file: &'static str,
        kind: std::io::ErrorKind,
    },
    #[error("invalid keyword rule at keywords.txt:{0} (expected id|weight|description|pattern)")]
    Keyword(usize),
    #[error("invalid weight at keywords.txt:{0}")]
    Weight(usize),
    #[error("invalid JSON structure in patterns.json at line {0}")]
    Json(usize),
    #[error("duplicate rule id `{0}`")]
    Duplicate(String),
    #[error("no rules found, supply keywords.txt or patterns.json")]
    Empty,
    #[error("rule repository unavailable")]
    Unavailable,
}

impl super::InputLimit {
    pub fn check(&self, bytes: usize) -> Result<(), ScanError> {
        if bytes > *self.get() {
            return Err(ScanError::Resource("input bytes"));
        }
        Ok(())
    }
}
