mod stream;
pub use stream::{Disclosure, JsonFormat, ReportFailure, ReviewMode, REPORT_SCHEMA_VERSION};

use std::fmt::Write;

use serde::Serialize;

use crate::scanner::{FamilyContribution, Finding, RiskBand, ScanReport};

/// Format styles supported in default reporter implementations.
#[derive(Debug, Clone, Copy)]
pub enum OutputFormat {
    Human,
    Json,
    /// A single JSON record for streaming output.
    JsonLine,
}

/// Produce a report string from a `ScanReport` using the desired format.
pub fn render_report(report: &ScanReport, format: OutputFormat) -> anyhow::Result<String> {
    match format {
        OutputFormat::Human => render_human(report),
        OutputFormat::JsonLine => Ok(serde_json::to_string(&JsonReport::from(report))?),
        OutputFormat::Json => Ok(serde_json::to_string_pretty(&JsonReport::from(report))?),
    }
}

fn render_human(report: &ScanReport) -> anyhow::Result<String> {
    let mut out = String::new();
    writeln!(
        out,
        "Risk Score: {:.1} ({:?})",
        report.risk_score, report.risk_band
    )?;
    writeln!(out, "Normalized Length: {} chars", report.normalized_len)?;
    writeln!(out)?;

    if let Some(pack) = &report.pack {
        writeln!(out, "Effective pack {}", single_line(&pack.sha256))?;
        for source in &pack.sources {
            writeln!(
                out,
                "  {} @ {}",
                single_line(&source.id),
                single_line(&source.version)
            )?;
        }
    }
    if report.findings_truncated() {
        writeln!(
            out,
            "Showing {} of {} findings. All matches contributed to scoring.",
            report.retained_findings(),
            report.total_findings()
        )?;
    }
    if report.total_findings() == 0 {
        writeln!(out, "No findings detected.")?;
    } else {
        writeln!(out, "Findings:")?;
        for finding in &report.findings {
            writeln!(
                out,
                "  - {id} [{weight:.1}] @ {start}..{end}",
                id = finding.rule_id,
                weight = finding.weight,
                start = finding.span.0,
                end = finding.span.1,
            )?;
            if !finding.excerpt.trim().is_empty() {
                writeln!(out, "    \"{}\"", single_line(&finding.excerpt))?;
            }
        }
    }

    writeln!(out)?;
    writeln!(out, "Family Contributions:")?;
    for family in &report.score_breakdown.family_contributions {
        writeln!(
            out,
            "  - {family:>12}: raw {raw:.1}, adjusted {adj:.1} (occurrences: {count})",
            family = family.family,
            raw = family.raw_weight,
            adj = family.adjusted_weight,
            count = family.occurrences
        )?;
    }

    writeln!(
        out,
        "\nLength factor: {:.2} • Adjusted total: {:.1}",
        report.score_breakdown.length_factor, report.score_breakdown.adjusted_total
    )?;

    if let Some(verdict) = &report.llm_verdict {
        writeln!(out, "\nLLM Verdict: {}", single_line(&verdict.label))?;
        writeln!(out, "  Rationale: {}", single_line(&verdict.rationale))?;
        writeln!(out, "  Mitigation: {}", single_line(&verdict.mitigation))?;
    }

    Ok(out)
}

fn single_line(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            _ => c,
        })
        .collect()
}

#[derive(Debug, Serialize)]
struct JsonReport<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pack: Option<&'a crate::PackIdentity>,
    risk_score: f32,
    risk_band: RiskBand,
    normalized_len: usize,
    findings: &'a [Finding],
    #[serde(skip_serializing_if = "Option::is_none")]
    total_findings: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retained_findings: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    findings_truncated: Option<bool>,
    family_contributions: &'a [FamilyContribution],
    breakdown: &'a crate::scanner::ScoreBreakdown,
    llm_verdict: Option<&'a crate::scanner::LlmVerdict>,
}

impl<'a> From<&'a ScanReport> for JsonReport<'a> {
    fn from(report: &'a ScanReport) -> Self {
        Self {
            pack: report.pack.as_ref(),
            risk_score: report.risk_score,
            risk_band: report.risk_band,
            normalized_len: report.normalized_len,
            findings: &report.findings,
            total_findings: report.findings_truncated().then(|| report.total_findings()),
            retained_findings: report
                .findings_truncated()
                .then(|| report.retained_findings()),
            findings_truncated: report.findings_truncated().then_some(true),
            family_contributions: &report.score_breakdown.family_contributions,
            breakdown: &report.score_breakdown,
            llm_verdict: report.llm_verdict.as_ref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::{FamilyContribution, Finding, ScanReport, ScoreBreakdown};

    fn sample_report() -> ScanReport {
        let findings = vec![Finding {
            rule_id: "TEST_RULE".into(),
            span: (0, 10),
            excerpt: "example excerpt".into(),
            weight: 10.0,
        }];
        let breakdown = ScoreBreakdown {
            raw_total: 10.0,
            adjusted_total: 10.0,
            length_factor: 1.0,
            family_contributions: vec![FamilyContribution {
                family: "TEST".into(),
                occurrences: 1,
                raw_weight: 10.0,
                adjusted_weight: 10.0,
            }],
        };
        ScanReport::from_breakdown(
            findings,
            100,
            None,
            breakdown,
            &crate::scanner::RiskThresholds::default(),
        )
    }

    #[test]
    fn human_report_contains_findings() {
        let report = sample_report();
        let output = render_report(&report, OutputFormat::Human).unwrap();
        assert!(output.contains("Risk Score"));
        assert!(output.contains("TEST_RULE"));
        assert!(output.contains("Family Contributions"));
    }

    #[test]
    fn streaming_output_is_a_single_json_record() {
        let mut report = sample_report();
        report.findings[0].excerpt = "a\nb".into();
        let line = render_report(&report, OutputFormat::JsonLine).unwrap();
        assert_eq!(line.lines().count(), 1);
        let value: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["findings"][0]["excerpt"], "a\nb");
        assert!(value["breakdown"].is_object());
    }

    #[test]
    fn human_output_neutralizes_terminal_and_direction_controls() {
        assert_eq!(single_line("\u{1b}[1mabc\u{202e}\n"), " [1mabc  ");
    }

    #[test]
    fn json_report_serializes() {
        let report = sample_report();
        let output = render_report(&report, OutputFormat::Json).unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["risk_score"], serde_json::json!(report.risk_score));
        assert!(value["findings"].is_array());
    }
}
