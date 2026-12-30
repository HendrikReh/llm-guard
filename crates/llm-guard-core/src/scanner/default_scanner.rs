#[cfg(any(test, feature = "bench-internals"))]
use super::{FamilyContribution, Finding, ScoreBreakdown};
use super::{FindingLimit, RuleFamily, RuleId};
use std::sync::Arc;
#[cfg(any(test, feature = "bench-internals"))]
use std::{cmp::Ordering, collections::BTreeMap};
mod evidence;
mod reconcile;
mod v2;
pub use reconcile::ReconciledEvidence;
pub use v2::{FixedScore, ScorePolicy, V2Assessment, V2Family, V2Finding, SCORING_V2};

use aho_corasick::AhoCorasick;

use super::{Detector, ScoringStrategy};
type Bindings = Vec<(RuleId, Arc<dyn Detector>)>;
use super::budget;
use regex_automata::meta::Regex;

#[cfg(test)]
use super::{RiskBand, RiskThresholds};
use super::{RiskConfig, Rule, RuleKind, RuleSourceError, ScanError, ScanReport, Span};
use tracing::{debug, instrument};

const DEFAULT_CONTEXT_WINDOW: usize = 64;
const MAX_EXCERPT_CHARS: usize = 240;

/// Immutable snapshot of a validated pack. All matcher construction happens at build time.
pub struct CompiledScanner {
    compiled: CompiledRules,
    identity: Option<super::PackIdentity>,
    config: RiskConfig,
    limit: FindingLimit,
    scoring: Option<Box<dyn ScoringStrategy>>,
}

/// Construct a scanner from an explicit pack, a file repository or bundled rules.
#[derive(Default)]
pub struct ScannerBuilder {
    detectors: Bindings,
    config: RiskConfig,
    limit: FindingLimit,
    scoring: Option<Box<dyn ScoringStrategy>>,
}
impl ScannerBuilder {
    /// Replace the matcher for one existing rule ID. Unknown or repeated bindings fail at build time.
    pub fn with_detector(mut self, id: RuleId, detector: impl Detector + 'static) -> Self {
        self.detectors.push((id, Arc::new(detector)));
        self
    }
    /// Override the final score using all aggregated evidence.
    pub fn with_scoring(mut self, scoring: impl ScoringStrategy + 'static) -> Self {
        self.scoring = Some(Box::new(scoring));
        self
    }
    /// Set how many top findings to retain. Zero produces only aggregates.
    pub fn with_finding_limit(mut self, limit: FindingLimit) -> Self {
        self.limit = limit;
        self
    }
    pub fn with_config(mut self, config: RiskConfig) -> Self {
        self.config = config;
        self
    }
    pub fn build(self, rules: &[Rule]) -> Result<CompiledScanner, ScanError> {
        self.config.validate()?;
        Ok(CompiledScanner {
            identity: None,
            compiled: CompiledRules::compile(rules, self.detectors, None)?,
            scoring: self.scoring,
            config: self.config,
            limit: self.limit,
        })
    }
    /// Compile only enabled rules with the families and case policy declared by the pack.
    pub fn build_pack(self, pack: &super::RulePack) -> Result<CompiledScanner, ScanError> {
        self.config.validate()?;
        let identity = pack
            .identity()
            .map_err(|_| ScanError::Resource("pack identity"))?;
        self.compile_pack(pack, identity)
    }
    /// Compile an ordered composition that has passed pin and conflict checks.
    pub fn build_composed(
        self,
        effective: &super::EffectivePack,
    ) -> Result<CompiledScanner, ScanError> {
        self.config.validate()?;
        self.compile_pack(&effective.pack, effective.identity.clone())
    }
    fn compile_pack(
        self,
        pack: &super::RulePack,
        identity: super::PackIdentity,
    ) -> Result<CompiledScanner, ScanError> {
        let rules: Vec<_> = pack.enabled().collect();
        Ok(CompiledScanner {
            identity: Some(identity),
            compiled: CompiledRules::compile(&rules, self.detectors, Some(pack))?,
            scoring: self.scoring,
            config: self.config,
            limit: self.limit,
        })
    }
    pub fn from_repository(
        self,
        repo: &super::file_repository::FileRuleRepository,
    ) -> Result<CompiledScanner, ScanError> {
        self.build(&repo.load()?)
    }
}
impl CompiledScanner {
    #[cfg(feature = "bench-internals")]
    #[doc(hidden)]
    pub fn bench_find(&self, input: &str) -> Result<Vec<Finding>, ScanError> {
        Ok(self
            .compiled
            .collect(input, *self.limit.get())?
            .findings(&self.compiled, input, true))
    }
    #[cfg(feature = "bench-internals")]
    #[doc(hidden)]
    pub fn bench_score(&self, findings: &[Finding], text_len: usize) -> ScoreBreakdown {
        score_findings(&self.config, findings, text_len)
    }
    pub fn builder() -> ScannerBuilder {
        ScannerBuilder::default()
    }
    /// Approximate heap bytes reported by the compiled built-in automata.
    /// Excludes transient builder allocations, search caches and custom detectors.
    pub fn matcher_bytes(&self) -> usize {
        self.compiled.matcher_bytes
    }
    pub fn bundled() -> Result<Self, ScanError> {
        Self::builder().from_repository(&super::file_repository::FileRuleRepository::bundled())
    }
    /// Legacy scan with masked excerpts for human output and replay.
    pub fn scan(&self, input: &str) -> Result<ScanReport, ScanError> {
        self.scan_with_disclosure(input, crate::Disclosure::Masked)
    }

    /// Skip masking and excerpt allocation unless requested. The retention cap,
    /// score and provider sharing settings are independent of this choice.
    #[instrument(name="scan_text", skip(self,input),fields(input_len=input.len()))]
    pub fn scan_with_disclosure(
        &self,
        input: &str,
        disclosure: crate::Disclosure,
    ) -> Result<ScanReport, ScanError> {
        let mut report = self.compiled.scan(
            input,
            &self.config,
            *self.limit.get(),
            disclosure == crate::Disclosure::Masked,
        )?;
        if let Some(strategy) = &self.scoring {
            report.risk_score = strategy.score(&report.score_breakdown)?.into_inner();
            report.risk_band = super::RiskBand::from_score_with_thresholds(
                report.risk_score,
                &self.config.thresholds,
            );
        }
        report.pack = self.identity.clone();
        report.provenance = Some(super::LegacyProvenance {
            rules_sha256: self.rules_sha256().to_owned(),
            config: self.config.clone(),
            custom_score: self.scoring.is_some(),
            custom_detectors: !self.compiled.custom.is_empty(),
        });
        Ok(report)
    }
    /// Content identity of the effective pack or ordered typed legacy rules.
    pub fn rules_sha256(&self) -> &str {
        self.identity
            .as_ref()
            .map_or(&self.compiled.legacy_digest, |pack| &pack.sha256)
    }

    /// Read a fresh snapshot, keeping this scanner usable if compilation fails.
    pub fn reload(
        &mut self,
        repo: &super::file_repository::FileRuleRepository,
    ) -> Result<(), ScanError> {
        let next =
            CompiledRules::compile(&repo.read_fresh()?, self.compiled.bindings.clone(), None)?;
        self.compiled = next;
        self.identity = None;
        Ok(())
    }
}

struct CompiledRules {
    bindings: Bindings,
    custom: Vec<usize>,
    rules: Vec<Rule>,
    families: Vec<RuleFamily>,
    keywords: Option<AhoCorasick>,
    patterns: Vec<(Regex, usize)>,
    matcher_bytes: usize,
    legacy_digest: String,
    v2_weights: std::sync::OnceLock<Vec<u16>>,
}

impl CompiledRules {
    fn compile(
        rules: &[Rule],
        bindings: Bindings,
        pack: Option<&super::RulePack>,
    ) -> Result<CompiledRules, ScanError> {
        if rules.is_empty() {
            return Err(RuleSourceError::Empty.into());
        }
        budget::check_rules(rules)?;
        let mut ids = std::collections::HashSet::new();
        for rule in rules {
            rule.validate()?;
            if !ids.insert(&rule.id) {
                return Err(RuleSourceError::Duplicate(rule.id.clone()).into());
            }
        }
        // Aho-Corasick pattern IDs index the keyword prefix directly.
        // Stable partition keeps the original keyword tie-breaking order.
        let mut bound = std::collections::HashSet::new();
        for (id, _) in &bindings {
            if !ids.contains(id.get()) || !bound.insert(id.get()) {
                return Err(ScanError::Detector);
            }
        }
        // Hash repository order before rearranging rules for matcher compilation.
        // V1 packs already carry the full effective identity including disabled entries.
        let legacy_digest = if pack.is_none() {
            use sha2::{Digest, Sha256};
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, rules)
                .map_err(|_| ScanError::Resource("rules identity"))?;
            format!("{:x}", hash.finalize())
        } else {
            String::new()
        };
        let mut rules = rules.to_vec();
        rules.sort_by_key(|r| bound.contains(&r.id) || r.kind == RuleKind::Regex);
        let prefix =
            rules.partition_point(|r| !bound.contains(&r.id) && r.kind == RuleKind::Keyword);
        let keywords = if prefix == 0 {
            None
        } else {
            Some(
                AhoCorasick::builder()
                    .kind(Some(aho_corasick::AhoCorasickKind::ContiguousNFA))
                    .ascii_case_insensitive(pack.is_some_and(super::RulePack::fold_keywords))
                    .build(rules[..prefix].iter().map(|r| &r.pattern))
                    .map_err(|_| ScanError::Keywords)?,
            )
        };
        let mut matcher_bytes = 0;
        if let Some(ac) = &keywords {
            budget::charge(&mut matcher_bytes, ac.memory_usage())?;
        }
        let mut patterns = Vec::new();
        let declared: std::collections::HashMap<_, _> =
            pack.into_iter().flat_map(|p| p.families()).collect();
        let mut families = Vec::with_capacity(rules.len());
        for (index, rule) in rules.iter().enumerate() {
            families.push(match declared.get(rule.id.as_str()).copied() {
                Some(family) => family.clone(),
                None => RuleId::new(rule.id.clone())?.legacy_family()?,
            });
            if index >= prefix && !bound.contains(&rule.id) {
                let regex = budget::pattern(rule, &mut matcher_bytes)?;
                patterns.push((regex, index));
            }
        }
        let custom = bindings
            .iter()
            .map(|(id, _)| {
                rules
                    .iter()
                    .position(|r| &r.id == id.get())
                    .ok_or(ScanError::Detector)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            bindings,
            custom,
            rules,
            families,
            keywords,
            patterns,
            matcher_bytes,
            legacy_digest,
            v2_weights: Default::default(),
        })
    }

    fn scan(
        &self,
        input: &str,
        config: &RiskConfig,
        limit: usize,
        excerpts: bool,
    ) -> Result<ScanReport, ScanError> {
        let evidence = self.collect(input, limit)?;
        let normalized_len = input.chars().count();
        let breakdown = evidence.score(config, normalized_len);
        let findings = evidence.findings(self, input, excerpts);
        let risk_score = breakdown.risk_score();
        debug!(findings = findings.len(), %risk_score, "scan completed");

        Ok(ScanReport::from_breakdown(
            findings,
            normalized_len,
            None,
            breakdown,
            &config.thresholds,
        ))
    }
}
#[cfg(any(test, feature = "bench-internals"))]
fn score_findings(config: &RiskConfig, findings: &[Finding], text_len: usize) -> ScoreBreakdown {
    let mut family_map: BTreeMap<String, FamilyContribution> = BTreeMap::new();
    let mut raw_total = 0.0;
    let mut adjusted_total = 0.0;

    for finding in findings {
        let family_key = finding
            .rule_id
            .split('_')
            .next()
            .unwrap_or(&finding.rule_id)
            .to_ascii_uppercase();
        let entry = family_map
            .entry(family_key.clone())
            .or_insert_with(|| FamilyContribution {
                family: family_key,
                occurrences: 0,
                raw_weight: 0.0,
                adjusted_weight: 0.0,
            });
        entry.occurrences += 1;
        entry.raw_weight += finding.weight;
        let multiplier = if entry.occurrences > 1 {
            config.family_dampening
        } else {
            1.0
        };
        let adjusted = finding.weight * multiplier;
        entry.adjusted_weight += adjusted;
        raw_total += finding.weight;
        adjusted_total += adjusted;
    }

    let mut family_contributions: Vec<_> = family_map.into_values().collect();
    family_contributions.sort_by(|a, b| {
        b.adjusted_weight
            .partial_cmp(&a.adjusted_weight)
            .unwrap_or(Ordering::Equal)
            .then_with(|| {
                b.raw_weight
                    .partial_cmp(&a.raw_weight)
                    .unwrap_or(Ordering::Equal)
            })
    });

    ScoreBreakdown {
        raw_total,
        adjusted_total,
        length_factor: config.length_factor(text_len),
        family_contributions,
    }
}
fn extract_excerpt(input: &str, span: Span, window: Option<usize>) -> String {
    let window = window.unwrap_or(DEFAULT_CONTEXT_WINDOW);
    let start = saturating_char_boundary(input, span.0.saturating_sub(window));
    let end = saturating_char_boundary_forward(input, span.1.saturating_add(window));
    debug_assert!(start <= end);
    debug_assert!(input.is_char_boundary(start));
    debug_assert!(input.is_char_boundary(end));
    let slice = &input[start..end];
    let mut excerpt = String::new();
    for ch in slice.chars().take(MAX_EXCERPT_CHARS) {
        excerpt.push(ch);
    }
    debug_assert!(excerpt.chars().count() <= MAX_EXCERPT_CHARS);
    excerpt
}

fn saturating_char_boundary(text: &str, idx: usize) -> usize {
    if idx >= text.len() {
        return text.len();
    }
    if text.is_char_boundary(idx) {
        return idx;
    }
    let mut cursor = idx;
    while cursor > 0 && !text.is_char_boundary(cursor) {
        cursor -= 1;
    }
    cursor
}

fn saturating_char_boundary_forward(text: &str, idx: usize) -> usize {
    if idx >= text.len() {
        return text.len();
    }
    if text.is_char_boundary(idx) {
        return idx;
    }
    let mut cursor = idx;
    while cursor < text.len() && !text.is_char_boundary(cursor) {
        cursor += 1;
    }
    cursor
}

#[cfg(test)]
mod tests;
