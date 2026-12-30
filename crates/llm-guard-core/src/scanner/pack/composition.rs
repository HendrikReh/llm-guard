use super::{Entry, PackError, RulePack, MAX_RULES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// Exact content pin over compact typed v1 JSON, independent of source whitespace.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackPin {
    pub id: String,
    pub version: String,
    pub sha256: String,
}

/// One local input and the complete list of IDs it is authorized to replace.
pub struct PackLayer {
    pub pack: RulePack,
    pub pin: PackPin,
    pub overrides: Vec<String>,
}

/// Source pins in application order, with changes in rule order.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PackIdentity {
    pub schema_version: u32,
    pub sources: Vec<PackPin>,
    pub overrides: Vec<(String, String)>,
    pub disabled: Vec<String>,
    /// Hash of the final ordered v1 entries, including disabled entries.
    pub sha256: String,
}

/// Immutable composition. Only checked layers can produce a scanner.
pub struct EffectivePack {
    pub(in crate::scanner) pack: RulePack,
    pub(in crate::scanner) identity: PackIdentity,
}

fn digest(value: &impl Serialize) -> Result<String, PackError> {
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, value).map_err(|_| PackError::Encoding)?;
    Ok(format!("{:x}", hash.finalize()))
}

impl RulePack {
    pub fn pin(&self) -> Result<PackPin, PackError> {
        Ok(PackPin {
            id: self.id().into(),
            version: self.version().into(),
            sha256: digest(self)?,
        })
    }

    pub(in crate::scanner) fn identity(&self) -> Result<PackIdentity, PackError> {
        PackIdentity::new(&self.rules, vec![self.pin()?], vec![])
    }
}

impl PackIdentity {
    fn new(
        rules: &[Entry],
        sources: Vec<PackPin>,
        overrides: Vec<(String, String)>,
    ) -> Result<Self, PackError> {
        Ok(Self {
            schema_version: 1,
            sources,
            overrides,
            disabled: rules
                .iter()
                .filter(|e| !e.enabled)
                .map(|e| e.id.get().clone())
                .collect(),
            sha256: digest(&(1, rules))?,
        })
    }
}

impl EffectivePack {
    pub fn identity(&self) -> &PackIdentity {
        &self.identity
    }

    /// Apply layers left to right. Replacement preserves position. Disables run last.
    pub fn compose(
        layers: impl IntoIterator<Item = PackLayer>,
        disable: &[String],
    ) -> Result<Self, PackError> {
        let mut sources = Vec::new();
        let mut overrides = Vec::new();
        let mut names = HashSet::new();
        let mut positions = HashMap::new();
        let mut rules = Vec::new();
        let mut count = 0;
        let mut source_bytes = 0;
        if disable.len() > MAX_RULES {
            return Err(PackError::Limit);
        }
        for PackLayer {
            pack,
            pin,
            overrides: allowed,
        } in layers
        {
            source_bytes += pack.source_bytes;
            if source_bytes > super::MAX_BYTES || sources.len() >= 16 {
                return Err(PackError::Limit);
            }
            count += pack.rules.len();
            if count > MAX_RULES || allowed.len() > pack.rules.len() {
                return Err(PackError::Limit);
            }
            if pack.pin()? != pin {
                return Err(PackError::Pin);
            }
            if !names.insert(pin.id.clone()) {
                return Err(PackError::Conflict);
            }
            let mut replace = HashSet::new();
            for id in allowed {
                if !replace.insert(id) {
                    return Err(PackError::Conflict);
                }
            }
            for rule in pack.rules {
                let id = rule.id.get();
                if let Some(&slot) = positions.get(id) {
                    if !replace.remove(id) {
                        return Err(PackError::Duplicate);
                    }
                    overrides.push((pin.id.clone(), id.clone()));
                    rules[slot] = rule;
                } else {
                    positions.insert(id.clone(), rules.len());
                    rules.push(rule);
                }
            }
            if !replace.is_empty() {
                return Err(PackError::Conflict);
            }
            sources.push(pin);
        }
        for id in disable {
            let slot = positions.remove(id).ok_or(PackError::Conflict)?;
            if !rules[slot].enabled {
                return Err(PackError::Conflict);
            }
            rules[slot].enabled = false;
        }
        let pack = RulePack {
            source_bytes,
            schema_version: 1,
            pack_id: "effective".into(),
            pack_version: "1".into(),
            description: "Local composition".into(),
            rules,
        }
        .checked()?;
        let identity = PackIdentity::new(&pack.rules, sources, overrides)?;
        Ok(Self { pack, identity })
    }
}
