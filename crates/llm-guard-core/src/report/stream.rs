//! Serialize borrowed reports directly. A scan error has no score-bearing fields.
use crate::{Finding, ScanError, ScanReport, ScorePolicy, V2Assessment, V2Finding};
use serde::{ser::SerializeMap, Serialize, Serializer};
use std::io::Write;

/// Local machine output only. Does not change scoring, retention or provider requests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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

/// Major version of the machine scan report, independent of the crate version.
pub const REPORT_SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewMode {
    Off,
    Optional,
    Required,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ProviderStatus {
    NotRequested,
    NotRun,
    Cancelled,
    Offline,
    Available,
    Unavailable,
}

impl ReviewMode {
    fn provider(self, report: Option<&ScanReport>) -> ProviderStatus {
        if self == Self::Off {
            return ProviderStatus::NotRequested;
        }
        let Some(report) = report else {
            return ProviderStatus::NotRun;
        };
        match report.llm_verdict.as_ref().map(|v| v.label.as_str()) {
            Some("safe" | "suspicious" | "malicious") => ProviderStatus::Available,
            Some("unavailable") => ProviderStatus::Offline,
            _ => ProviderStatus::Unavailable,
        }
    }

    /// The operation fails if a required review did not return a live verdict.
    pub fn exit_code(self, report: &ScanReport) -> i32 {
        if self == Self::Required && self.provider(Some(report)) != ProviderStatus::Available {
            return 1;
        }
        band_exit(report.risk_band)
    }
}

fn band_exit(band: crate::RiskBand) -> i32 {
    match band {
        crate::RiskBand::Low => 0,
        crate::RiskBand::Medium => 2,
        crate::RiskBand::High => 3,
    }
}

/// Safe failure codes only. No path, input, configuration or provider error text.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportFailure {
    Configuration,
    Rules,
    InputIo,
    InputLimit,
    InvalidUtf8,
    Cancelled,
    ResourceLimit,
    Detector,
    ScanError,
}

impl ReportFailure {
    fn status(self) -> &'static str {
        match self {
            Self::InputLimit | Self::InvalidUtf8 => "rejected",
            Self::ResourceLimit | Self::Detector | Self::ScanError => "incomplete",
            Self::Cancelled => "cancelled",
            Self::Configuration | Self::Rules | Self::InputIo => "failed",
        }
    }
}

impl From<&ScanError> for ReportFailure {
    fn from(error: &ScanError) -> Self {
        match error {
            ScanError::Resource(_) => Self::ResourceLimit,
            ScanError::Detector => Self::Detector,
            ScanError::Configuration(_) => Self::Configuration,
            ScanError::Source(_)
            | ScanError::Compilation(_)
            | ScanError::Keywords
            | ScanError::Rule(_) => Self::Rules,
        }
    }
}

impl JsonFormat {
    /// Write a local assessment. Use [Self::write_reviewed] when a provider was requested.
    pub fn write_report(
        self,
        out: impl Write,
        scan: Result<&ScanReport, &ScanError>,
        disclosure: Disclosure,
    ) -> std::io::Result<()> {
        let review = if scan.is_ok_and(|r| r.llm_verdict.is_some()) {
            ReviewMode::Optional
        } else {
            ReviewMode::Off
        };
        self.write_reviewed(out, scan, disclosure, review)
    }

    /// A successful write can carry a failed operation. Check [ReviewMode::exit_code].
    pub fn write_reviewed(
        self,
        out: impl Write,
        scan: Result<&ScanReport, &ScanError>,
        disclosure: Disclosure,
        review: ReviewMode,
    ) -> std::io::Result<()> {
        self.write(
            out,
            scan.map(Assessment::Legacy).map_err(Into::into),
            disclosure,
            review,
        )
    }

    pub fn write_failure(
        self,
        out: impl Write,
        failure: ReportFailure,
        disclosure: Disclosure,
        review: ReviewMode,
    ) -> std::io::Result<()> {
        self.write(out, Err(failure), disclosure, review)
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
            scan.map(|r| Assessment::Candidate(r, policy))
                .map_err(Into::into),
            disclosure,
            ReviewMode::Off,
        )
    }

    fn write(
        self,
        mut out: impl Write,
        scan: Result<Assessment<'_>, ReportFailure>,
        disclosure: Disclosure,
        review: ReviewMode,
    ) -> std::io::Result<()> {
        let record = Record {
            scan,
            disclosure,
            review,
        };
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
    scan: Result<Assessment<'a>, ReportFailure>,
    disclosure: Disclosure,
    review: ReviewMode,
}

impl Serialize for Record<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("schema_version", &REPORT_SCHEMA_VERSION)?;
        map.serialize_entry("engine_version", env!("CARGO_PKG_VERSION"))?;
        map.serialize_entry("disclosure", &self.disclosure)?;
        map.serialize_entry("review", &self.review)?;
        let legacy = match self.scan {
            Ok(Assessment::Legacy(r)) => Some(r),
            _ => None,
        };
        let provider = match (self.review, self.scan) {
            (ReviewMode::Optional | ReviewMode::Required, Err(ReportFailure::Cancelled)) => {
                ProviderStatus::Cancelled
            }
            _ => self.review.provider(legacy),
        };
        map.serialize_entry("provider_status", &provider)?;
        match self.scan {
            Err(error) => {
                map.serialize_entry("status", error.status())?;
                map.serialize_entry("reason", &error)?;
                map.serialize_entry("exit_code", &1)?;
            }
            Ok(assessment) => {
                let code = match assessment {
                    Assessment::Legacy(r) => self.review.exit_code(r),
                    Assessment::Candidate(r, policy) => band_exit(policy.band(r.score)),
                };
                map.serialize_entry("exit_code", &code)?;
                let local = Local {
                    assessment,
                    disclosure: self.disclosure,
                    provider,
                };
                if code == 1 {
                    map.serialize_entry("status", "failed")?;
                    map.serialize_entry("reason", "required_verdict")?;
                    map.serialize_entry("local", &local)?;
                } else {
                    local.entries(&mut map)?;
                }
            }
        }
        map.end()
    }
}

struct Local<'a> {
    assessment: Assessment<'a>,
    disclosure: Disclosure,
    provider: ProviderStatus,
}

impl Serialize for Local<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        self.entries(&mut map)?;
        map.end()
    }
}

impl Local<'_> {
    fn entries<M: SerializeMap>(&self, map: &mut M) -> Result<(), M::Error> {
        let details = self.disclosure != Disclosure::Minimal;
        let masked = self.disclosure == Disclosure::Masked;
        let (total, retained) = match self.assessment {
            Assessment::Legacy(r) => {
                if let Some(id) = &r.provenance {
                    map.serialize_entry("rules_sha256", &id.rules_sha256)?;
                    map.serialize_entry("custom_detectors", &id.custom_detectors)?;
                    map.serialize_entry(
                        "scoring",
                        if id.custom_score {
                            "custom"
                        } else {
                            "legacy-v1"
                        },
                    )?;
                    map.serialize_entry("policy", &id.config.thresholds)?;
                    if details {
                        map.serialize_entry("scoring_config", &id.config)?;
                    }
                } else {
                    map.serialize_entry("scoring", "external")?;
                }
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
                    let verdict = r.llm_verdict.as_ref().filter(|_| {
                        matches!(
                            self.provider,
                            ProviderStatus::Available | ProviderStatus::Offline
                        )
                    });
                    map.serialize_entry("llm_verdict", &verdict)?;
                }
                (r.total_findings() as u64, r.retained_findings() as u64)
            }
            Assessment::Candidate(r, policy) => {
                map.serialize_entry("rules_sha256", r.rules_sha256)?;
                map.serialize_entry("custom_detectors", &r.custom_detectors)?;
                map.serialize_entry("policy", &policy)?;
                map.serialize_entry("scoring", r.scoring)?;
                map.serialize_entry("score_hundredths", &r.score)?;
                map.serialize_entry("risk_band", &policy.band(r.score))?;
                map.serialize_entry("suppressed_matches", &r.suppressed_matches)?;
                if details {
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
        Ok(())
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
