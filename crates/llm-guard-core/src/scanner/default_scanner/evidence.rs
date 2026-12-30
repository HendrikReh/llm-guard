//! Merge detector cursors by offset and ID, then replay legacy scoring by weight.
//! Storage scales with the pack and requested output, even on dense input.
use super::{extract_excerpt, CompiledRules};
use crate::{ByteSpan, FamilyContribution, Finding, RiskConfig, ScanError, ScoreBreakdown, Span};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

type Cursor<'a> = Box<dyn Iterator<Item = (usize, Span)> + 'a>;
// Smaller tuples are better. The largest tuple is the first candidate to evict.
type Ranked<'a> = (Reverse<u32>, usize, &'a str, usize, usize);

#[derive(Default)]
struct WeightGroup<'a> {
    total: usize,
    // Family -> (position of its first match within this weight, count).
    families: BTreeMap<&'a str, (usize, usize)>,
}

#[derive(Default)]
pub(super) struct Evidence<'a> {
    weights: BTreeMap<Reverse<u32>, WeightGroup<'a>>,
    retained: BinaryHeap<Ranked<'a>>,
}
impl CompiledRules {
    pub(super) fn collect<'a>(
        &'a self,
        input: &str,
        cap: usize,
    ) -> Result<Evidence<'a>, ScanError> {
        let mut streams = self.cursors(input, false)?;
        // All iterators are nonoverlapping and advance in start order. Keep
        // just one pending hit per iterator, including the shared keyword cursor.
        let mut ready = BinaryHeap::new();
        let advance = |stream: &mut Cursor<'_>, source, ready: &mut BinaryHeap<_>| {
            if let Some((index, (start, end))) = stream.next() {
                ready.push(Reverse((
                    start,
                    self.rules[index].id.as_str(),
                    source,
                    index,
                    end,
                )));
            }
        };
        for (source, stream) in streams.iter_mut().enumerate() {
            advance(stream, source, &mut ready)
        }
        let mut result = Evidence::default();
        while let Some(Reverse((start, id, source, index, end))) = ready.pop() {
            ByteSpan::in_text(input, (start, end)).map_err(|_| ScanError::Detector)?;
            // Nonnegative finite f32 bit patterns sort numerically. Unify signed zeros.
            let weight = Reverse(self.rules[index].weight.abs().to_bits());
            let group = result.weights.entry(weight).or_default();
            let family = self.families[index].get().as_str();
            let entry = group.families.entry(family).or_insert((group.total, 0));
            group.total = group
                .total
                .checked_add(1)
                .ok_or(ScanError::Resource("match count"))?;
            entry.1 += 1;
            let candidate = (weight, start, id, index, end);
            if result.retained.len() < cap {
                result.retained.push(candidate);
            } else if let Some(mut worst) = result.retained.peek_mut() {
                if candidate < *worst {
                    *worst = candidate;
                }
            }
            advance(&mut streams[source], source, &mut ready);
        }
        Ok(result)
    }

    // Overlapping keyword matches are ordered by end offset. Regex and custom
    // cursors are individually non-overlapping, so both merge orders work.
    pub(super) fn cursors<'a>(
        &'a self,
        input: &'a str,
        overlaps: bool,
    ) -> Result<Vec<Cursor<'a>>, ScanError> {
        let mut streams: Vec<Cursor<'_>> = Vec::new();
        if let Some(ac) = &self.keywords {
            let hit = |m: aho_corasick::Match| (m.pattern().as_usize(), (m.start(), m.end()));
            if overlaps {
                streams.push(Box::new(ac.find_overlapping_iter(input).map(hit)));
            } else {
                streams.push(Box::new(ac.find_iter(input).map(hit)));
            }
        }
        for (regex, index) in &self.patterns {
            streams.push(Box::new(
                regex
                    .find_iter(input)
                    .filter(|m| !m.is_empty())
                    .map(move |m| (*index, (m.start(), m.end()))),
            ));
        }

        for ((_, detector), &index) in self.bindings.iter().zip(&self.custom) {
            let mut end = 0;
            streams.push(Box::new(detector.matches(input)?.map(move |span| {
                // Invalid spans are rejected by the same check as built-in hits.
                let valid = span.0 >= end;
                end = span.1;
                (index, if valid { span } else { (0, 0) })
            })));
        }

        Ok(streams)
    }
}
impl Evidence<'_> {
    pub(super) fn findings(
        self,
        compiled: &CompiledRules,
        input: &str,
        excerpts: bool,
    ) -> Vec<Finding> {
        if self.retained.is_empty() {
            return Vec::new();
        }
        let masked = excerpts.then(|| crate::privacy::mask_sensitive(input));
        self.retained
            .into_sorted_vec()
            .into_iter()
            .map(|(_, start, id, index, end)| {
                let rule = &compiled.rules[index];
                Finding {
                    rule_id: id.to_owned(),
                    weight: rule.weight,
                    span: (start, end),
                    excerpt: masked
                        .as_deref()
                        .map(|text| extract_excerpt(text, (start, end), rule.window))
                        .unwrap_or_default(),
                }
            })
            .collect()
    }

    pub(super) fn score(&self, config: &RiskConfig, text_len: usize) -> ScoreBreakdown {
        let mut families = BTreeMap::new();
        let mut result = ScoreBreakdown {
            length_factor: config.length_factor(text_len),
            ..Default::default()
        };
        for (&Reverse(bits), group) in &self.weights {
            let weight = f32::from_bits(bits);
            let discounted = weight * config.family_dampening;
            let mut firsts = Vec::new();
            for (&family, &(rank, count)) in &group.families {
                let item = families
                    .entry(family)
                    .or_insert_with(|| FamilyContribution {
                        family: family.to_owned(),
                        ..Default::default()
                    });
                if item.occurrences == 0 {
                    firsts.push(rank);
                }
                for _ in 0..count {
                    item.raw_weight += weight;
                    item.adjusted_weight += if item.occurrences == 0 {
                        weight
                    } else {
                        discounted
                    };
                    item.occurrences += 1;
                }
            }
            // Repeated f32 addition is order sensitive. Only the first full
            // contribution of each family differs from the discounted value.
            firsts.sort_unstable_by(|a, b| b.cmp(a));
            for rank in 0..group.total {
                result.raw_total += weight;
                if firsts.last() == Some(&rank) {
                    firsts.pop();
                    result.adjusted_total += weight;
                } else {
                    result.adjusted_total += discounted;
                }
            }
        }
        result.family_contributions = families.into_values().collect();
        result.family_contributions.sort_by(|a, b| {
            b.adjusted_weight
                .total_cmp(&a.adjusted_weight)
                .then_with(|| b.raw_weight.total_cmp(&a.raw_weight))
        });
        result
    }
}

#[cfg(test)]
mod tests {
    use super::super::score_findings;
    use super::*;
    use crate::{render_report, CompiledScanner, FindingLimit, OutputFormat, Rule, RuleKind};

    // Deliberately materialize and sort every hit as the v0.10 implementation did.
    fn legacy(compiled: &CompiledRules, input: &str) -> Vec<Finding> {
        let masked = crate::privacy::mask_sensitive(input);
        let mut findings = Vec::new();
        let mut push = |index: usize, span: Span| {
            if span.0 == span.1 {
                return;
            }
            let rule = &compiled.rules[index];
            findings.push(Finding {
                rule_id: rule.id.clone(),
                weight: rule.weight,
                span,
                excerpt: extract_excerpt(&masked, span, rule.window),
            });
        };
        if let Some(ac) = &compiled.keywords {
            for m in ac.find_iter(input) {
                push(m.pattern().as_usize(), (m.start(), m.end()));
            }
        }
        for (regex, index) in &compiled.patterns {
            for m in regex.find_iter(input) {
                push(*index, (m.start(), m.end()));
            }
        }
        findings.sort_by(|a, b| {
            b.weight
                .partial_cmp(&a.weight)
                .unwrap()
                .then_with(|| a.span.0.cmp(&b.span.0))
                .then_with(|| a.rule_id.cmp(&b.rule_id))
        });
        findings
    }

    #[test]
    fn exact_scores_and_tied_prefixes_at_every_cap() {
        let rules = [
            Rule::new("A_SECOND", "", RuleKind::Regex, "🦀|api", 0.31, None).unwrap(),
            Rule::new("B_FIRST", "", RuleKind::Keyword, "api key", 0.31, None).unwrap(),
            Rule::new("A_FIRST", "", RuleKind::Keyword, "🦀", 0.31, None).unwrap(),
            Rule::new("C_LOW", "", RuleKind::Regex, "key", 0.017, None).unwrap(),
            Rule::new("B_STRONG", "", RuleKind::Regex, "secret", 1.01, None).unwrap(),
            Rule::new("ZERO_WIDTH", "", RuleKind::Regex, "^", 40., None).unwrap(),
        ];
        let config = RiskConfig {
            family_dampening: 0.33333,
            ..Default::default()
        };
        let scanner = CompiledScanner::builder()
            .with_config(config.clone())
            .build(&rules)
            .unwrap();
        for input in [
            "api key 🦀 api key ".repeat(1200),
            "api key 🦀 api key secret ".repeat(15),
            String::new(),
        ] {
            let full = legacy(&scanner.compiled, &input);
            let breakdown = score_findings(&config, &full, input.chars().count());
            for cap in [0, 1, 2, 7, 100, full.len(), full.len() + 1] {
                let scan = CompiledScanner::builder()
                    .with_config(config.clone())
                    .with_finding_limit(FindingLimit::new(cap).unwrap())
                    .build(&rules)
                    .unwrap();
                let report = scan.scan(&input).unwrap();
                assert_eq!(report.total_findings(), full.len());
                assert_eq!(report.retained_findings(), cap.min(full.len()));
                assert_eq!(
                    report.risk_score.to_bits(),
                    breakdown.risk_score().to_bits()
                );
                assert_eq!(
                    serde_json::to_value(&report.score_breakdown).unwrap(),
                    serde_json::to_value(&breakdown).unwrap()
                );
                assert_eq!(
                    serde_json::to_value(&report.findings).unwrap(),
                    serde_json::to_value(&full[..cap.min(full.len())]).unwrap()
                );
                let mut out = Vec::new();
                crate::JsonFormat::Pretty
                    .write_report(&mut out, Ok(&report), crate::Disclosure::Masked)
                    .unwrap();
                let record: serde_json::Value = serde_json::from_slice(&out).unwrap();
                assert_eq!(record["status"], "complete");
                assert_eq!(record["total_findings"], full.len());
                assert_eq!(record["retained_findings"], cap.min(full.len()));
                // Compare f32 values after the same JSON decimal round trip.
                let reference: serde_json::Value = serde_json::from_slice(
                    &serde_json::to_vec(&(&breakdown, &full[..cap.min(full.len())])).unwrap(),
                )
                .unwrap();
                assert_eq!(record["breakdown"], reference[0]);
                assert_eq!(record["findings"], reference[1]);
                if cap < full.len() {
                    let json: serde_json::Value = serde_json::from_str(
                        &render_report(&report, OutputFormat::JsonLine).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(json["findings_truncated"], true);
                    assert_eq!(json["total_findings"], full.len());
                    assert_eq!(json["retained_findings"], cap);
                    assert!(!render_report(&report, OutputFormat::Human)
                        .unwrap()
                        .contains("No findings detected."));
                }
            }
        }
    }

    #[test]
    fn dense_default_pack_keeps_complete_counts() {
        let report = CompiledScanner::bundled()
            .unwrap()
            .scan(&"api key ".repeat(125_000))
            .unwrap();
        assert_eq!(report.total_findings(), 125_000);
        assert_eq!(report.retained_findings(), 100);
        assert_eq!(report.risk_score, 100.);
    }
}
