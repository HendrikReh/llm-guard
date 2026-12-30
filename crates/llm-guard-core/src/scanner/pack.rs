//! Explicit, versioned interchange for rules. Composition is separate from parsing.
mod composition;
use super::{Rule, RuleFamily, RuleId, RuleKind, ScanError, Weight};
pub use composition::{EffectivePack, PackIdentity, PackLayer, PackPin};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use thiserror::Error;

use super::budget::{FILE_BYTES as MAX_BYTES, PATTERN_BYTES as MAX_PATTERN, RULES as MAX_RULES};

/// Invalid pack diagnostics omit untrusted pattern and document contents.
#[non_exhaustive]
#[derive(Debug, Error)]
pub enum PackError {
    #[error("pack ID, version or content does not match pin")]
    Pin,
    #[error("duplicate layer or invalid override or disable operation")]
    Conflict,
    #[error("could not encode pack identity")]
    Encoding,
    #[error("could not read local pack")]
    Read,
    #[error("invalid rule pack JSON or fields at line {0}")]
    Json(usize),
    #[error("unsupported rule pack schema version {0}")]
    Version(u32),
    #[error("pack exceeds size or rule limits")]
    Limit,
    #[error("invalid pack metadata, detector options or tags")]
    Metadata,
    #[error("duplicate rule ID in pack")]
    Duplicate,
    #[error("at least one enabled rule is required")]
    Empty,
    #[error(transparent)]
    Rule(#[from] ScanError),
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Case {
    Sensitive,
    AsciiInsensitive,
    Pattern,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: RuleId,
    family: RuleFamily,
    description: String,
    detector: RuleKind,
    case: Case,
    pattern: String,
    weight: Weight,
    enabled: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<usize>,
}

/// Validated v1 pack. Parse with [RulePack::from_json] to enforce the byte ceiling.
#[derive(Serialize)]
pub struct RulePack {
    #[serde(skip)]
    source_bytes: usize,
    schema_version: u32,
    pack_id: String,
    pack_version: String,
    description: String,
    rules: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    schema_version: u32,
    pack_id: String,
    pack_version: String,
    description: String,
    rules: Vec<Entry>,
}

fn valid_key(s: &str) -> bool {
    super::domain::valid_id(s) && s.trim() == s
}

impl RulePack {
    pub fn bundled() -> Result<Self, PackError> {
        Self::from_json(include_bytes!("../../../../rules/bundled.v1.json"))
    }

    /// Enforce the input ceiling before buffering an entire file.
    pub fn read(reader: impl std::io::Read) -> Result<Self, PackError> {
        use std::io::Read;
        let mut bytes = Vec::new();
        reader
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| PackError::Read)?;
        Self::from_json(&bytes)
    }

    pub fn from_json(bytes: &[u8]) -> Result<Self, PackError> {
        if bytes.len() > MAX_BYTES {
            return Err(PackError::Limit);
        }
        let Wire {
            schema_version,
            pack_id,
            pack_version,
            description,
            rules,
        } = serde_json::from_slice(bytes).map_err(|e| PackError::Json(e.line()))?;
        Self {
            source_bytes: bytes.len(),
            schema_version,
            pack_id,
            pack_version,
            description,
            rules,
        }
        .checked()
    }

    /// Convert in repository order. No generated timestamps, random IDs or sorting.
    pub fn from_legacy(
        repo: &crate::FileRuleRepository,
        pack_id: &str,
        pack_version: &str,
    ) -> Result<Self, PackError> {
        let mut rules = Vec::new();
        for r in repo.load()? {
            let id = RuleId::new(r.id).map_err(ScanError::from)?;
            rules.push(Entry {
                family: id.legacy_family().map_err(ScanError::from)?,
                id,
                description: r.description,
                case: match r.kind {
                    RuleKind::Keyword => Case::Sensitive,
                    RuleKind::Regex => Case::Pattern,
                },
                detector: r.kind,
                pattern: r.pattern,
                weight: Weight::new(r.weight).map_err(ScanError::from)?,
                window: r.window,
                tags: Vec::new(),
                enabled: true,
            });
        }
        Self {
            source_bytes: 0,
            schema_version: 1,
            pack_id: pack_id.into(),
            pack_version: pack_version.into(),
            description: "Imported legacy detection rules".into(),
            rules,
        }
        .checked()
    }
    pub fn id(&self) -> &str {
        &self.pack_id
    }
    pub fn version(&self) -> &str {
        &self.pack_version
    }

    fn checked(mut self) -> Result<Self, PackError> {
        // Converted inputs have no original JSON. Charge their canonical representation.
        if self.source_bytes == 0 {
            self.source_bytes = serde_json::to_vec(&self)
                .map_err(|_| PackError::Encoding)?
                .len();
        }
        if self.source_bytes > MAX_BYTES {
            return Err(PackError::Limit);
        }
        if self.schema_version != 1 {
            return Err(PackError::Version(self.schema_version));
        }
        if self.rules.len() > MAX_RULES {
            return Err(PackError::Limit);
        }
        if !valid_key(&self.pack_id)
            || !valid_key(&self.pack_version)
            || self.description.trim().is_empty()
        {
            return Err(PackError::Metadata);
        }
        let mut seen = HashSet::new();
        let mut keyword_case = None;
        for e in &self.rules {
            if !seen.insert(e.id.get()) {
                return Err(PackError::Duplicate);
            }
            if e.pattern.len() > MAX_PATTERN {
                return Err(PackError::Limit);
            }
            let mut tags = HashSet::new();
            if !valid_key(e.id.get())
                || !valid_key(e.family.get())
                || e.description.trim().is_empty()
                || e.pattern.is_empty()
                || e.window == Some(0)
                || e.tags.iter().any(|t| !valid_key(t) || !tags.insert(t))
            {
                return Err(PackError::Metadata);
            }
            match e.detector {
                RuleKind::Keyword if e.case != Case::Pattern => {
                    if e.enabled
                        && keyword_case
                            .replace(e.case)
                            .is_some_and(|old| old != e.case)
                    {
                        return Err(PackError::Metadata);
                    }
                }
                RuleKind::Regex if e.case == Case::Pattern => {}
                _ => return Err(PackError::Metadata),
            }
        }
        if !self.rules.iter().any(|e| e.enabled) {
            return Err(PackError::Empty);
        }
        Ok(self)
    }

    pub(super) fn families(&self) -> impl Iterator<Item = (&str, &RuleFamily)> {
        self.rules.iter().map(|e| (e.id.get().as_str(), &e.family))
    }
    pub(super) fn enabled(&self) -> impl Iterator<Item = Rule> + '_ {
        self.rules.iter().filter(|e| e.enabled).map(|e| Rule {
            id: e.id.get().clone(),
            description: e.description.clone(),
            kind: e.detector.clone(),
            pattern: e.pattern.clone(),
            weight: *e.weight.get(),
            window: e.window,
        })
    }
    pub(super) fn fold_keywords(&self) -> bool {
        self.rules
            .iter()
            .any(|e| e.enabled && e.case == Case::AsciiInsensitive)
    }
}
