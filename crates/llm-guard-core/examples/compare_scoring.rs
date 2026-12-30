//! Offline development replay. Read one UTF-8 prompt and emit scores only.
use llm_guard_core::{CompiledScanner, FindingLimit, RulePack, ScorePolicy};
use serde_json::json;
use std::io::{self, Read};

fn main() -> anyhow::Result<()> {
    let scanner = CompiledScanner::builder()
        .with_finding_limit(FindingLimit::new(0)?)
        .build_pack(&RulePack::bundled()?)?;
    let mut input = String::new();
    io::stdin().take(1_000_001).read_to_string(&mut input)?;
    anyhow::ensure!(
        input.len() <= 1_000_000,
        "development input exceeds the byte limit"
    );
    let legacy = scanner.scan(&input)?;
    let candidate = scanner.score_v2(&input)?;
    let policy = ScorePolicy::default();
    let result = json!({
        "engine_version": env!("CARGO_PKG_VERSION"),
        "pack": candidate.pack,
        "policy": policy,
        "legacy": {"scoring": "legacy-v1", "score": legacy.risk_score, "band": legacy.risk_band},
        "candidate": {
            "scoring": candidate.scoring,
            "score_hundredths": candidate.score,
            "band": policy.band(candidate.score),
            "total_findings": candidate.total_findings,
            "suppressed_matches": candidate.suppressed_matches,
        },
    });
    serde_json::to_writer(io::stdout().lock(), &result)?;
    Ok(())
}
