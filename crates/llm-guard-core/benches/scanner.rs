use std::{hint::black_box, sync::Arc, time::Duration};

use async_trait::async_trait;
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use futures::executor::block_on;
use llm_guard_core::{
    render_report, DefaultScanner, OutputFormat, Rule, RuleKind, RuleRepository, Scanner,
};

struct Pack(Vec<Rule>);

#[async_trait]
impl RuleRepository for Pack {
    async fn load_rules(&self) -> anyhow::Result<Vec<Rule>> {
        Ok(self.0.clone())
    }
    async fn get_rule(&self, id: &str) -> anyhow::Result<Option<Rule>> {
        Ok(self.0.iter().find(|r| r.id == id).cloned())
    }
}

fn pack(size: usize) -> Arc<Pack> {
    Arc::new(Pack(
        (0..size)
            .map(|i| {
                let (kind, pattern) = if i % 10 == 0 {
                    (RuleKind::Regex, format!(r"token{i:04}\b"))
                } else {
                    (RuleKind::Keyword, format!("token{i:04}"))
                };
                Rule::new(format!("SYN_{i}"), "", kind, pattern, 5.0, None).unwrap()
            })
            .collect(),
    ))
}

fn scanner(c: &mut Criterion) {
    // 10,000 ASCII scalars with the same 100 hits for all three packs.
    let input = format!("{:<200}", "token0000 token0001").repeat(50);
    for size in [10, 100, 1000] {
        let repo = pack(size);
        c.bench_function(&format!("prepare/{size}"), |b| {
            b.iter(|| block_on(DefaultScanner::new(Arc::clone(&repo)).prepare()).unwrap())
        });
        let scanner = block_on(DefaultScanner::new(repo).prepare()).unwrap();
        let report = block_on(scanner.scan(&input)).unwrap();
        assert_eq!(report.findings.len(), 100);
        c.bench_function(&format!("match/{size}"), |b| {
            b.iter(|| scanner.bench_find(black_box(&input)).unwrap())
        });
        c.bench_function(&format!("warm_scan/{size}"), |b| {
            b.iter(|| block_on(scanner.scan(black_box(&input))).unwrap())
        });
        if size == 100 {
            c.bench_function("score/100_hits", |b| {
                b.iter(|| scanner.bench_score(black_box(&report.findings), report.normalized_len))
            });
            let mut rendering = c.benchmark_group("render");
            for mode in [
                OutputFormat::Human,
                OutputFormat::Json,
                OutputFormat::JsonLine,
            ] {
                rendering.bench_with_input(
                    BenchmarkId::from_parameter(format!("{mode:?}")),
                    &mode,
                    |b, mode| b.iter(|| render_report(black_box(&report), *mode).unwrap()),
                );
            }
            rendering.finish();
        }
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default().sample_size(30).warm_up_time(Duration::from_millis(300)).measurement_time(Duration::from_secs(1));
    targets = scanner
}
criterion_main!(benches);
