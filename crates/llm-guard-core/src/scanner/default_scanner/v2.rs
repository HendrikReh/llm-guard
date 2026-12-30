//! Candidate scoring, separate from the legacy report, LLM and caller policy.
use super::CompiledScanner;
use crate::{InvalidValue, PackIdentity, RiskBand, ScanError, Span};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, collections::BTreeMap};

/// Identifies both the reconciliation rules and the rounding convention.
pub const SCORING_V2: &str = "candidate-v2";
const MAX: u16 = 10_000;
// Half-up rounding of 10_000 / 2^15 is already zero. No later hit can score.
const RANKS: usize = 15;

/// Integer hundredths of one point, from 0 to 10,000 inclusive.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "u16")]
pub struct FixedScore(u16);

impl TryFrom<u16> for FixedScore {
    type Error = InvalidValue;

    fn try_from(units: u16) -> Result<Self, Self::Error> {
        if units > MAX {
            return Err(InvalidValue::FixedRange);
        }
        Ok(Self(units))
    }
}

impl FixedScore {
    pub fn hundredths(self) -> u16 {
        self.0
    }
}

/// Inclusive lower boundaries for classifying a completed fixed-point score.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct ScorePolicy {
    medium_hundredths: u16,
    high_hundredths: u16,
}

impl ScorePolicy {
    pub fn new(medium_hundredths: u16, high_hundredths: u16) -> Result<Self, InvalidValue> {
        if medium_hundredths >= high_hundredths || high_hundredths > MAX {
            return Err(InvalidValue::FixedThresholds);
        }
        Ok(Self {
            medium_hundredths,
            high_hundredths,
        })
    }

    /// Reclassify without rescanning or changing the numeric score.
    pub fn band(self, score: FixedScore) -> RiskBand {
        match score.0 {
            n if n >= self.high_hundredths => RiskBand::High,
            n if n >= self.medium_hundredths => RiskBand::Medium,
            _ => RiskBand::Low,
        }
    }
}

impl Default for ScorePolicy {
    fn default() -> Self {
        Self {
            medium_hundredths: 2500,
            high_hundredths: 6000,
        }
    }
}

impl<'de> Deserialize<'de> for ScorePolicy {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            medium_hundredths: u16,
            high_hundredths: u16,
        }
        let w = Wire::deserialize(d)?;
        Self::new(w.medium_hundredths, w.high_hundredths).map_err(serde::de::Error::custom)
    }
}

/// Complete totals, even when individual findings are omitted. Direct serialization excludes excerpts.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct V2Assessment<'a> {
    pub scoring: &'static str,
    pub rules_sha256: &'a str,
    pub custom_detectors: bool,
    pub pack: Option<&'a PackIdentity>,
    #[serde(rename = "score_hundredths")]
    pub score: FixedScore,
    /// Sum of contributions before the 100-point ceiling.
    pub adjusted_hundredths: u64,
    /// Number of reconciled groups across all families.
    pub total_findings: u64,
    pub suppressed_matches: u64,
    pub families: BTreeMap<&'a str, V2Family>,
    pub findings: Vec<V2Finding<'a>>,
}

/// Family totals count the winner of each distinct span once.
#[derive(Debug, Default, Serialize, PartialEq, Eq)]
pub struct V2Family {
    pub occurrences: u64,
    pub raw_hundredths: u64,
    pub adjusted_hundredths: u64,
}

/// A retained winner and the rules it suppressed at the same byte span.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct V2Finding<'a> {
    pub family: &'a str,
    pub rule_id: &'a str,
    pub span: Span,
    pub weight_hundredths: u16,
    pub contribution_hundredths: u16,
    pub suppressed: Vec<&'a str>,
    /// Only populated on explicit masked scans. The report writer controls disclosure.
    #[serde(skip)]
    pub excerpt: Option<String>,
}

// Legacy sources store f32. Read the shortest round-tripping decimal once per
// rule so e.g. 1.005 rounds to 101 despite its slightly smaller binary value.
fn quantize(weight: f32) -> u16 {
    let decimal = weight.to_string();
    let fraction = decimal.split_once('.').map_or("", |(_, f)| f);
    let thousandths = fraction
        .bytes()
        .map(|d| u16::from(d - b'0'))
        .chain(std::iter::repeat(0))
        .take(3)
        .fold(0u16, |n, d| 10 * n + d);
    // Validated rule weights are finite in 0..=100. Only three decimal digits matter.
    weight as u16 * 100 + (thousandths + 5) / 10
}

fn contribution(weight: u16, rank: usize) -> u16 {
    if rank >= RANKS {
        return 0;
    }
    // One division from the original quantized weight, never a rounded predecessor.
    let divisor = 1u32 << rank;
    ((u32::from(weight) + divisor / 2) / divisor) as u16
}

fn add(total: &mut u64, amount: u64) -> Result<(), ScanError> {
    *total = total
        .checked_add(amount)
        .ok_or(ScanError::Resource("v2 aggregation"))?;
    Ok(())
}

#[derive(Default)]
struct FamilyState {
    totals: V2Family,
    strongest: [u16; RANKS],
    displayed: usize,
}

impl FamilyState {
    fn record(&mut self, weight: u16) -> Result<(), ScanError> {
        add(&mut self.totals.occurrences, 1)?;
        add(&mut self.totals.raw_hundredths, u64::from(weight))?;
        if weight > self.strongest[RANKS - 1] {
            let at = self.strongest.partition_point(|&w| w >= weight);
            self.strongest.copy_within(at..RANKS - 1, at + 1);
            self.strongest[at] = weight;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<V2Family, ScanError> {
        for (rank, weight) in self.strongest.into_iter().enumerate() {
            add(
                &mut self.totals.adjusted_hundredths,
                u64::from(contribution(weight, rank)),
            )?;
        }
        Ok(self.totals)
    }
}

impl CompiledScanner {
    /// Opt in to the v2 candidate. Uses the scanner's rules, detectors and finding
    /// limit. Legacy scaling, custom legacy scoring and thresholds do not apply.
    /// Classify the result separately with [ScorePolicy::band].
    pub fn score_v2(&self, input: &str) -> Result<V2Assessment<'_>, ScanError> {
        self.score_v2_with_disclosure(input, crate::Disclosure::Standard)
    }

    /// Compute the same candidate score, optionally preparing masked windows
    /// after reconciliation and selection of the top findings.
    pub fn score_v2_with_disclosure(
        &self,
        input: &str,
        disclosure: crate::Disclosure,
    ) -> Result<V2Assessment<'_>, ScanError> {
        let c = &self.compiled;
        let weights = c
            .v2_weights
            .get_or_init(|| c.rules.iter().map(|r| quantize(r.weight)).collect());
        let cap = *self.limit.get();
        let mut states = BTreeMap::<&str, FamilyState>::new();
        let mut retained = BTreeMap::new();
        let mut total_findings = 0;
        let mut suppressed_matches = 0;
        self.visit_groups(input, |span, group| {
            let index = group[0].1;
            let family = c.families[index].get().as_str();
            let weight = weights[index];
            add(&mut total_findings, 1)?;
            add(&mut suppressed_matches, (group.len() - 1) as u64)?;
            states.entry(family).or_default().record(weight)?;

            let rule_id = c.rules[index].id.as_str();
            let key = (Reverse(weight), span.0, rule_id, span.1);
            if cap == 0
                || (retained.len() == cap
                    && retained
                        .last_key_value()
                        .is_some_and(|(worst, _)| key >= *worst))
            {
                return Ok(());
            }
            if retained.len() == cap {
                retained.pop_last();
            }
            retained.insert(
                key,
                (
                    c.rules[index].window,
                    V2Finding {
                        excerpt: None,
                        family,
                        rule_id,
                        span,
                        weight_hundredths: weight,
                        contribution_hundredths: 0,
                        suppressed: group[1..]
                            .iter()
                            .map(|&(_, i)| c.rules[i].id.as_str())
                            .collect(),
                    },
                ),
            );
            Ok(())
        })?;

        // The global prefix is also a prefix in each family, so every retained
        // row has exactly the same rank it would have without a display limit.
        let masked = (disclosure == crate::Disclosure::Masked && !retained.is_empty())
            .then(|| crate::privacy::mask_sensitive(input));
        for (window, finding) in retained.values_mut() {
            finding.excerpt = masked
                .as_deref()
                .map(|text| super::extract_excerpt(text, finding.span, *window));
            let state = states.get_mut(finding.family).ok_or(ScanError::Detector)?;
            finding.contribution_hundredths =
                contribution(finding.weight_hundredths, state.displayed);
            state.displayed += 1;
        }
        let mut adjusted_hundredths = 0;
        let mut families = BTreeMap::new();
        for (family, state) in states {
            let totals = state.finish()?;
            add(&mut adjusted_hundredths, totals.adjusted_hundredths)?;
            families.insert(family, totals);
        }
        Ok(V2Assessment {
            scoring: SCORING_V2,
            rules_sha256: self.rules_sha256(),
            custom_detectors: !c.custom.is_empty(),
            pack: self.identity.as_ref(),
            score: FixedScore(adjusted_hundredths.min(u64::from(MAX)) as u16),
            adjusted_hundredths,
            total_findings,
            suppressed_matches,
            families,
            findings: retained.into_values().map(|(_, f)| f).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
