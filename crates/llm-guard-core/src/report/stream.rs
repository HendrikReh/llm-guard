//! Serialize borrowed reports directly. A scan error has no score-bearing fields.
use crate::{Finding, ScanError, ScanReport, ScorePolicy, V2Assessment, V2Finding};
use serde::{ser::SerializeMap, Serialize, Serializer};
use std::io::Write;

/// Local machine output only. Does not change scoring, retention or provider requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Disclosure {
    /// Score, band and counts only.
    Minimal,
    /// Include explanations without local excerpts.
    #[default]
    Standard,
    /// Also include masked excerpts if the scanner prepared them.
    Masked,
}

/// Each call writes one newline-terminated document. The caller owns buffering
/// and flushing. Discard a partial document after any write or flush error.
///
/// ```
/// use llm_guard_core::{CompiledScanner, Disclosure, JsonFormat, ScorePolicy};
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let scanner = CompiledScanner::bundled()?;
/// let scan = scanner.score_v2("ordinary text");
/// let mut output = Vec::new();
/// JsonFormat::Line.write_v2(&mut output, scan.as_ref(), ScorePolicy::default(), Disclosure::Standard)?;
/// let completed = scan?; // Propagate scan failure separately from the write.
/// assert_eq!(completed.total_findings, 0);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, Debug)]
pub enum JsonFormat {
    Pretty,
    Line,
}

impl JsonFormat {
    /// Pass a completed scan or the error returned while scanning. Writing an
    /// incomplete record successfully does not turn the scan into a success.
    pub fn write_report(
        self,
        out: impl Write,
        scan: Result<&ScanReport, &ScanError>,
        disclosure: Disclosure,
    ) -> std::io::Result<()> {
        self.write(out, scan.map(Assessment::Legacy), disclosure)
    }

    /// Apply the chosen policy only to a successful candidate assessment.
    pub fn write_v2(
        self,
        out: impl Write,
        scan: Result<&V2Assessment<'_>, &ScanError>,
        policy: ScorePolicy,
        disclosure: Disclosure,
    ) -> std::io::Result<()> {
        self.write(
            out,
            scan.map(|r| Assessment::Candidate(r, policy)),
            disclosure,
        )
    }

    fn write(
        self,
        mut out: impl Write,
        scan: Result<Assessment<'_>, &ScanError>,
        disclosure: Disclosure,
    ) -> std::io::Result<()> {
        let record = Record { scan, disclosure };
        match self {
            Self::Pretty => serde_json::to_writer_pretty(&mut out, &record)?,
            Self::Line => serde_json::to_writer(&mut out, &record)?,
        }
        out.write_all(b"\n")
    }
}

#[derive(Clone, Copy)]
enum Assessment<'a> {
    Legacy(&'a ScanReport),
    Candidate(&'a V2Assessment<'a>, ScorePolicy),
}

struct Record<'a> {
    scan: Result<Assessment<'a>, &'a ScanError>,
    disclosure: Disclosure,
}

impl Serialize for Record<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        let assessment = match self.scan {
            Ok(report) => report,
            Err(error) => {
                let reason = match error {
                    ScanError::Resource(_) => "resource_limit",
                    ScanError::Detector => "detector",
                    _ => "scan_error",
                };
                map.serialize_entry("status", "incomplete")?;
                map.serialize_entry("reason", reason)?;
                return map.end();
            }
        };
        let details = self.disclosure != Disclosure::Minimal;
        let masked = self.disclosure == Disclosure::Masked;
        let (total, retained) = match assessment {
            Assessment::Legacy(r) => {
                map.serialize_entry("risk_score", &r.risk_score)?;
                map.serialize_entry("risk_band", &r.risk_band)?;
                if details {
                    if let Some(pack) = &r.pack {
                        map.serialize_entry("pack", pack)?;
                    }
                    map.serialize_entry("normalized_len", &r.normalized_len)?;
                    map.serialize_entry("findings", &Rows(&r.findings, masked))?;
                    map.serialize_entry(
                        "family_contributions",
                        &r.score_breakdown.family_contributions,
                    )?;
                    map.serialize_entry("breakdown", &r.score_breakdown)?;
                    map.serialize_entry("llm_verdict", &r.llm_verdict)?;
                }
                (r.total_findings() as u64, r.retained_findings() as u64)
            }
            Assessment::Candidate(r, policy) => {
                map.serialize_entry("scoring", r.scoring)?;
                map.serialize_entry("score_hundredths", &r.score)?;
                map.serialize_entry("risk_band", &policy.band(r.score))?;
                map.serialize_entry("suppressed_matches", &r.suppressed_matches)?;
                if details {
                    map.serialize_entry("policy", &policy)?;
                    map.serialize_entry("pack", &r.pack)?;
                    map.serialize_entry("adjusted_hundredths", &r.adjusted_hundredths)?;
                    map.serialize_entry("families", &r.families)?;
                    map.serialize_entry("findings", &Rows(&r.findings, masked))?;
                }
                (r.total_findings, r.findings.len() as u64)
            }
        };
        map.serialize_entry("total_findings", &total)?;
        map.serialize_entry("retained_findings", &retained)?;
        map.serialize_entry("findings_truncated", &(total > retained))?;
        map.serialize_entry("disclosed_findings", &if details { retained } else { 0 })?;
        map.serialize_entry("status", "complete")?;
        map.end()
    }
}

// Project one row at a time, even when a caller narrows a masked scan to standard.
struct Rows<'a, T>(&'a [T], bool);

impl Serialize for Rows<'_, Finding> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Row<'a> {
            rule_id: &'a str,
            span: crate::Span,
            weight: f32,
            #[serde(skip_serializing_if = "Option::is_none")]
            excerpt: Option<&'a str>,
        }
        s.collect_seq(self.0.iter().map(|f| Row {
            rule_id: &f.rule_id,
            span: f.span,
            weight: f.weight,
            excerpt: (self.1 && !f.excerpt.is_empty()).then_some(&f.excerpt),
        }))
    }
}

impl Serialize for Rows<'_, V2Finding<'_>> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Row<'a> {
            #[serde(flatten)]
            evidence: &'a V2Finding<'a>,
            #[serde(skip_serializing_if = "Option::is_none")]
            excerpt: Option<&'a str>,
        }
        s.collect_seq(self.0.iter().map(|f| Row {
            evidence: f,
            excerpt: f.excerpt.as_deref().filter(|_| self.1),
        }))
    }
}
