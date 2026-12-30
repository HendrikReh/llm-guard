//! Bound source expansion before building automata and charge their reported heap usage.
use super::{Rule, RuleKind, ScanError};
use regex_automata::meta::Regex;

pub(super) const FILE_BYTES: usize = 5 * 1024 * 1024;
pub(super) const RULES: usize = 1000;
pub(super) const PATTERN_BYTES: usize = 4096;
const KEYWORD_BYTES: usize = 256 * 1024;
const REGEX_BYTES: usize = 1024 * 1024;
const TOTAL_BYTES: usize = 32 * 1024 * 1024;

pub(super) fn check_rules(rules: &[Rule]) -> Result<(), ScanError> {
    if rules.len() > RULES {
        return Err(ScanError::Resource("rule count"));
    }
    let mut keywords = 0;
    let mut source = 0;
    for rule in rules {
        if rule.pattern.len() > PATTERN_BYTES {
            return Err(ScanError::Resource("pattern bytes"));
        }
        if rule.kind == RuleKind::Keyword {
            keywords += rule.pattern.len();
        }
        source += rule.pattern.len() + rule.description.len() + rule.id.len();
        if keywords > KEYWORD_BYTES || source > FILE_BYTES {
            return Err(ScanError::Resource("rule source bytes"));
        }
    }
    Ok(())
}

pub(super) fn charge(used: &mut usize, bytes: usize) -> Result<(), ScanError> {
    if bytes > TOTAL_BYTES - *used {
        return Err(ScanError::Resource("compiled matcher bytes"));
    }
    *used += bytes;
    Ok(())
}

pub(super) fn pattern(rule: &Rule, used: &mut usize) -> Result<Regex, ScanError> {
    let limit = REGEX_BYTES.min(TOTAL_BYTES - *used);
    let regex = Regex::builder()
        .configure(
            Regex::config()
                .nfa_size_limit(Some(limit))
                .onepass_size_limit(Some(limit))
                .dfa_size_limit(Some(limit))
                .hybrid_cache_capacity(256 * 1024),
        )
        .build(&rule.pattern)
        .map_err(|error| {
            if error.size_limit().is_some() {
                ScanError::Resource("regex compilation bytes")
            } else {
                ScanError::Compilation(rule.id.clone())
            }
        })?;
    let bytes = regex.memory_usage();
    if bytes > REGEX_BYTES {
        return Err(ScanError::Resource("compiled regex bytes"));
    }
    charge(used, bytes)?;
    Ok(regex)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_compiled_limit_and_one_byte_over() {
        let mut used = 0;
        charge(&mut used, TOTAL_BYTES - 1).unwrap();
        charge(&mut used, 1).unwrap();
        assert!(charge(&mut used, 1).is_err());
        assert_eq!(used, TOTAL_BYTES);
    }
}
