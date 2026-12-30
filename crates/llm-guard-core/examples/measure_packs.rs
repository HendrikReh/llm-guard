//! Synthetic compilation fixtures. No prompt text or network.
use llm_guard_core::{CompiledScanner, Rule, RuleKind, RulePack};
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let packaged = CompiledScanner::builder().build_pack(&RulePack::bundled()?)?;
    println!("bundled {}", packaged.matcher_bytes());
    for n in [10, 100, 1000] {
        for kind in [RuleKind::Keyword, RuleKind::Regex] {
            let rules = (0..n)
                .map(|id| {
                    let p = match kind {
                        RuleKind::Keyword => format!("example phrase {id:04}"),
                        RuleKind::Regex => format!(r"(?i)example[ ]+phrase[ ]+{id:04}\b"),
                    };
                    Rule::new(format!("TEST_{id}"), "fixture", kind.clone(), p, 1.0, None)
                })
                .collect::<Result<Vec<_>, _>>()?;
            let start = Instant::now();
            let scanner = CompiledScanner::builder().build(&rules)?;
            println!(
                "{kind:?} {n} {} bytes {:?}",
                scanner.matcher_bytes(),
                start.elapsed()
            );
        }
    }
    Ok(())
}
