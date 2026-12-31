# Performance qualification

Use the local Apple Silicon machine for release comparisons. Hosted CI can check functionality. Results from other machines are informational.

## First production release baseline

Use the two idle runs of `7288d48` on the local M4 Pro as the v1.0 reference for CLI performance and warm candidate v2 scoring. Both runs met the three numerical release gates on 2026-12-30 UTC. Keep both runs for comparison. The [release criteria](../PRD.md#release-criteria) still apply to the actual candidate, including separate checks for Inspector and the browser.

| CLI measure | [Pass 02](performance/cli-7288d48-pass-02.json) | [Pass 03](performance/cli-7288d48-pass-03.json) | Release criterion |
| --- | ---: | ---: | --- |
| Startup p95 | 6.51 ms | 6.59 ms | Below 50 ms |
| 10,000 scalars p95 | 10.80 ms | 8.57 ms | Below 100 ms |
| 1 MB p95 | 13.64 ms | 14.39 ms | Below 100 ms is an investigation target |
| Peak RSS | 11.04 MB | 10.98 MB | Below 50 MB for 1 MB inputs |

Each pass used the default bundled rules, legacy scoring and no provider. The [CLI harness](../scripts/bench_cli.py) measured 12 inputs across stdin and file reads with JSON and human output, giving 48 cases. After a cold launch and one warm-up, each case used 30 fresh processes. Each timing row reports the highest case p95 in its category, using the 29th sorted observation per case. Peak RSS is the largest timed child across all cases in decimal MB. Both peaks occurred on dense 1 MB file input with human output.

| Warm candidate v2 scan | Pass 02 | Pass 03 |
| --- | ---: | ---: |
| 10 rules | 10.13 µs | 9.90 µs |
| 100 rules | 12.54 µs | 12.78 µs |
| 1,000 rules | 37.20 µs | 36.33 µs |

The [warm scanner benchmark](#candidate-v2-scoring) uses 10,000 ASCII characters and 100 matches. The table shows Criterion slope estimates per scan from 30 samples. See the [CPU readings, CLI checksums and Criterion samples](performance/m4-pro-7288d48.json) for both passes. Criterion times and slopes in that file use nanoseconds.

### Comparing a release candidate

Build both binaries on the [reference Mac](#reference-environment) with AC power before checking idle time. Record environment changes. Die temperature and drive link speed were unavailable for the baseline.

```sh
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --release -p llm-guard-cli
cargo bench --locked -p llm-guard-core --features bench-internals --bench scanner --no-run
```

To match the baseline conditions, sample CPU idle time and competing builds about once per second throughout each pass. Apply the following criteria to each phase separately.

| Phase | Minimum average idle | Minimum average over any five consecutive readings |
| --- | ---: | ---: |
| 30 readings immediately before the pass | 80% | 70% |
| CLI measurements | 70% | 55% |
| Warm scanner measurements | 70% | 55% |

Exclude a pass if a competing build appears or a condition fails. Pass 01 was excluded because warm scoring averaged 67.4% idle. Passes 02 and 03 started at 80.03% and 87.77% average idle with no competing builds detected.

1. Run `python3 -B scripts/bench_cli.py --runs 30` followed by the [candidate benchmark](#candidate-v2-scoring). Save `target/cli-baseline.json`, the three `target/criterion/candidate_v2_*/new/` directories and the CPU readings before starting another pass.
2. Collect two accepted passes. Match CLI cases by input, source and output mode. Check exit codes, findings, retention and output size before interpreting latency. Match warm scans by rule count.
3. Report changes against each baseline pass and apply the [release gates](#gates-and-investigation-targets) independently. Keep the two reference runs fixed until the team explicitly adopts a new baseline.

The two earlier busy runs of the identical CLI binary had worst startup p95 values of 10.39 and 19.85 ms. Across the 48 matched cases, the median reduction in p95 was 67.0% when comparing the average of each pair of idle and busy measurements. This difference shows sensitivity to machine load. Earlier revisions below provide historical context.

## Scheduled checks

The [CI workflow](../.github/workflows/ci.yml) runs the CLI protocol and the candidate Criterion group in sequence on Monday at 06:17 UTC, on manual dispatch and on version tags. It uses a dedicated hosted arm64 job, default bundled rules for the CLI, synthetic inputs, no live review and 30 measured samples per case. The CLI checks report consistency, counts and limits. Inspect the 30-day performance artifact for raw CLI measurements, host metadata and Criterion results. Compare like workloads and environments. A change of hosted hardware requires fresh context.

For release qualification, repeat the full protocol on the quiet reference Mac and review the limits below. A hosted pass provides diagnostic evidence only. Keep the local Mac isolated from untrusted workflow code.

## Reference environment

Verified during planning on 2026-12-30. Apple M4 Pro, 10 performance and 4 efficiency cores, 64 GiB unified memory, macOS 27.3 (26C62), aarch64-apple-darwin, Homebrew rustc and Cargo 1.100.1, LLVM 23.1.8. The checkout and target reside on the external OWC Envoy Ultra volume. Include the drive and connection in file benchmarks. Record any environment changes before comparing runs.

## Observations at 5b27698

These are exploratory measurements of the v0.10.0 release CLI. Timing includes spawning the process, feeding stdin, scanning, draining pretty JSON and waiting for exit. One warm-up was discarded per workload. Peak RSS is the final measured child process value from macOS wait4, in decimal MB. The measurements do not establish an engine-only latency or a qualified release baseline.

| ASCII input | Timed runs | Median ms | p95 ms | Peak RSS MB | JSON bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| 10,000 ordinary | 30 | 10.00 | 17.61 | 9.72 | 272 |
| 10,000 dense | 30 | 7.69 | 8.54 | 10.49 | 340,959 |
| 1,000,000 ordinary | 3 | 13.56 | — | 10.83 | 274 |
| 1,000,000 dense | 3 | 79.66 | — | 90.14 | 34,597,227 |

Generate ordinary text by repeating `ordinary` plus one ASCII space, dense text by repeating `api key` plus one ASCII space. Truncate to the stated size. The dense 1 MB case has 125,000 matches and exceeds the 50 MB limit. Retaining a subset of findings must leave the complete score intact. See [ADR 0006](ADR/0006-evidence.md).

## Repeatable protocol

1. Record revision, dependency locks, engine and pack versions, policy, output mode, OS, compiler, flags, power settings, temperature conditions and storage. Use a quiet machine with no competing builds. Keep provider review off. Build with `cargo build --locked --release -p llm-guard-cli` in the scoped target.
2. Generate fixtures before timing. Include the two exact workloads above, sparse and moderate matches, UTF-8 including multi-byte scalars, and 1 KB, 10 KB, 100 KB and 1 MB lengths. Record both byte and scalar counts. Use separate 10,000-scalar Unicode fixtures for latency. Verify at-limit acceptance and over-limit rejection separately.
3. Run fresh processes for CLI startup and scans. Measure startup with empty stdin through first complete report. Time stdin and file workloads separately with a monotonic clock. Drain stdout, verify JSON, exit and totals, and measure each child's peak RSS. Record cold launch, then a warm-up and at least 30 timed trials per qualification case. Retain raw samples, median, nearest-rank p95, maximum RSS and output bytes. Repeat anomalous runs with an explanation.
4. Benchmark rule compilation for 10, 100 and 1,000 rules, repeated warm scans, scoring, allocation counts and rendering separately with Criterion. Include human, JSON and JSON Lines. Measure WASM module size, first and repeated scans, plus Inspector responsiveness on the same fixtures within their limits.
5. Compare the same inputs and settings with the prior baseline. Report any changed rule or scoring behavior with the timing. Store measurements with release evidence. Rebaseline intentionally after toolchain or hardware changes.

## Gates and investigation targets

Require p95 CLI startup below 50 ms, p95 10,000-character CLI scans below 100 ms and maximum RSS below 50,000,000 bytes for the default pack and CLI settings across the 1 MB qualification scenarios. Check both human and JSON reporting. Timing goals for investigation are startup and 10K below 20 ms, warm core 10K below 1 ms, 1 MB CLI below 100 ms, repeated WASM below 10 ms and peak RSS below 30 MB. Assess UI stalls separately. These tighter goals remain provisional.

## Release CLI measurement at a66b0e3

Run `CARGO_TARGET_DIR="$PWD/target" cargo build --locked --release -p llm-guard-cli` from the checkout root and then `python3 scripts/bench_cli.py`. Use a fresh release build from the recorded revision. The script writes `target/cli-baseline.json`. Use `--runs 1` for a smoke check or `--output PATH` to retain evidence. The [reference run](performance/cli-a66b0e3.json) covers 48 combinations on the reference M4 Pro with AC power and no competing build. Drive link speed and die temperature were not recorded.

Each case saves the first process as `cold`, discards one warm-up, then records 30 fresh processes. System caches are not flushed. Each pair is elapsed nanoseconds and child peak resident bytes from macOS wait4. Timing ends after stdout drains and the process exits. The parent checks the first report and compares subsequent bytes and exit codes outside the timed interval. No provider settings are inherited. All inputs are synthetic.

| stdin case | Median ms | p95 ms | Peak RSS MB | Output bytes |
| --- | ---: | ---: | ---: | ---: |
| Empty JSON | 7.01 | 7.93 | 10.16 | 268 |
| 10K ordinary JSON | 6.07 | 6.90 | 9.85 | 272 |
| 10K Unicode scalars JSON | 7.44 | 8.26 | 9.96 | 272 |
| 10K dense JSON | 7.94 | 8.62 | 10.67 | 340,959 |
| 1 MB ordinary JSON | 13.40 | 14.24 | 10.80 | 274 |
| 1 MB dense JSON | 74.18 | 75.70 | 91.80 | 34,597,227 |
| 1 MB dense human | 91.74 | 94.12 | 79.28 | 22,596,872 |

The dense JSON case reproduces the original 125,000 matches and output size. Both formats exceed the 50 MB memory gate. Keep this baseline for bounded-retention comparisons.

## Scanner and WASM measurements on the M4 Pro

Run `CARGO_NET_OFFLINE=true just bench-local` after fetching locked dependencies. The root workspace enables the `bench-internals` feature only for explicit feature builds such as this recipe. Criterion 0.8 is a development dependency, with default features disabled. The [30-sample measurements](performance/criterion-m4-pro.json) use a 300 ms warm-up and a one-second target per case. Each observation contains an iteration count and elapsed nanoseconds. Compare like-for-like builds and repeat longer runs for release decisions.

The synthetic packs are 90% literals and 10% regexes. Each matches the same 100 spans in 10,000 ASCII characters. Preparation clones the in-memory rules and compiles both matchers. Matching includes excerpt creation, masking, sorting and validation. Warm scans add counting and scoring. Rendering uses an existing report.

| Rules | Preparation | Matching | Warm scan |
| ---: | ---: | ---: | ---: |
| 10 | 57.48 µs | 42.54 µs | 47.29 µs |
| 100 | 516.98 µs | 44.47 µs | 48.71 µs |
| 1,000 | 5.17 ms | 66.91 µs | 71.76 µs |

For the 100-rule pack, scoring existing findings took 3.60 µs. Human rendering took 45.11 µs, pretty JSON 16.87 µs and JSON Lines 11.77 µs. These are Criterion point estimates. The synthetic pack differs from the bundled CLI rules.

Build Pages with the Rust toolchain that has the WASM target installed, then run `node scripts/bench_wasm.mjs`. The [Node 22 run](performance/wasm-m4-pro.json) loaded 1,328,118 WASM bytes from disk. Initialization took 15.30 ms excluding disk I/O. The first ordinary scan took 12.11 ms. Each 4,096-scalar case records its first scan separately, skips one warm-up and measures 30 scans including JSON generation. Repeated p95 was 3.05 ms ordinary, 2.66 ms Unicode and 3.11 ms dense. These historical measurements include per-call scanner construction and exclude browser rendering and asset downloads.

## Bounded retention on the reference Mac

At 2d910f0 the [CLI run](performance/cli-2d910f0.json) used the same 48 scenarios and 30 timed trials per scenario as a66b0e3. Every total count and exit code matched. Each report retained the smaller of 100 or the complete count. The dense 1 MB case counted 125,000 matches. Separate tests compare every family contribution and the exact floating-point score to the full legacy calculation at multiple caps.

| stdin case | Median ms | p95 ms | Peak RSS MB | Output bytes |
| --- | ---: | ---: | ---: | ---: |
| Empty JSON | 11.24 | 12.65 | 10.19 | 268 |
| 10K ordinary JSON | 11.95 | 14.35 | 10.22 | 272 |
| 10K Unicode scalars JSON | 10.47 | 13.17 | 9.93 | 272 |
| 10K dense JSON | 13.52 | 16.57 | 10.52 | 27,423 |
| 1 MB ordinary JSON | 17.72 | 21.96 | 10.80 | 274 |
| 1 MB dense JSON | 19.36 | 27.30 | 11.12 | 27,443 |
| 1 MB dense human | 18.21 | 20.95 | 11.17 | 17,470 |

Maximum measured RSS was 11,403,264 bytes. The slowest startup p95 was 24.84 ms and the slowest 10,000-scalar p95 was 20.83 ms. These observations meet the numerical gates. Startup and short cases took longer than in the historical run. The build jobs for this checkout had finished, but system load remained elevated (one-minute average 47.13 at start and 38.57 at finish). Temperature and link speed were unrecorded. Treat latency comparisons as provisional and repeat on a quiet machine before release qualification.

The [Node 22.22.3 run](performance/wasm-2d910f0.json) loaded 1,296,962 WASM bytes. Initialization took 34.04 ms and the first ordinary scan took 15.54 ms. With the compiled scanner cached, repeated p95 was 0.45 ms ordinary, 0.21 ms Unicode and 0.66 ms dense. The dense case retained 100 of 512 matches.

## Compiled pack budgets

On Apple Silicon M4 Pro, Rust 1.100.1, the [calibration example](../crates/llm-guard-core/examples/measure_packs.rs) reported the following built-in automaton heap bytes in two local runs. The bundled v1 pack used 156,950 bytes. Reproduce with `cargo run --locked -p llm-guard-core --example measure_packs`. The timing printed by this debug command is a local diagnostic.

| Rule count | Literal keywords | Case-insensitive regexes |
| ---: | ---: | ---: |
| 10 | 1,040 | 214,840 |
| 100 | 3,068 | 2,148,400 |
| 1,000 | 23,456 | 21,484,000 |

The regex fixture uses 21,484 bytes per rule. The 1 MiB single-regex allowance permits larger expressions, and the 32 MiB total leaves roughly 12 MiB above this 1,000-rule workload. Recheck with representative packs before changing the default importer. The keyword source ceiling bounds trie growth before construction. NFA, one-pass and DFA limits interrupt regex expansion during construction. The aggregate check uses the engines’ memory estimates before accepting each matcher.

`CompiledScanner::matcher_bytes()` excludes allocator overhead, temporary compilation buffers, caller-owned detectors and per-search working memory. It does not bound process RSS. Search caches have a separate lazy DFA capacity of 256 KiB per regex. Keep the [source limits](RULE_AUTHORING.md#resource-limits-for-source-builds) and dense-scan measurements under review together.

## Candidate v2 scoring

An earlier M4 Pro run of the [candidate benchmark](../crates/llm-guard-core/benches/scanner.rs) measured 11.88 µs with 10 rules, 16.32 µs with 100 and 80.92 µs with 1,000. These historical estimates used 30 samples per size. The 1,000-rule estimate had a wide interval of 67.60–97.65 µs. Use a quiet machine for comparisons.

Every case scans the same 10,000 ASCII characters with 100 reconciled groups. One rule in ten uses a regex. Timings include matching, reconciliation, scoring and the retained explanations. They exclude pack compilation, the first conversion of weights, excerpt rendering and JSON. The legacy warm scan also builds masked excerpts, so the two workloads differ.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo bench --locked -p llm-guard-core --features bench-internals --bench scanner -- 'candidate_v2/'
```

## Streaming reports on the reference Mac

The [full run at 91422a7](performance/cli-91422a7.json) covered 48 CLI scenarios with 30 timed trials each on the M4 Pro. All totals, retained counts and exits matched 2d910f0. Dense 1 MB scans counted 125,000 matches and retained 100. Standard JSON now omits excerpts and adds explicit status and counts. These changes reduced dense JSON output from 27,443 to 12,184 bytes. Both runs use legacy scoring. Candidate v2 remains opt-in through Rust.

| Dense 1 MB case | Median ms | p95 ms | Peak RSS MB | Output bytes |
| --- | ---: | ---: | ---: | ---: |
| stdin JSON | 27.88 | 36.53 | 10.81 | 12,184 |
| file JSON | 28.23 | 33.78 | 10.86 | 12,184 |
| stdin human | 27.82 | 38.34 | 11.35 | 17,470 |
| file human | 28.34 | 79.94 | 11.42 | 17,470 |

Maximum RSS was 11,419,648 bytes across the full run, below the 50,000,000-byte limit. The slowest 10,000-scalar p95 was 76.02 ms. File startup exceeded the 50 ms gate in both modes, reaching 58.60 ms. Ordinary 1 MB file JSON reached 143.89 ms p95.

The [repeat](performance/cli-91422a7-repeat.json) used the same binary and harness for all four startup and eight 1 MB scenarios. Peak RSS was 11,354,112 bytes. The slowest startup p95 fell to 44.89 ms, while dense file JSON reached 156.19 ms p95. All output sizes, counts and exits matched the first run. Builds had finished but system load was high. The one-minute load average reached 95.42 during the first run and fell from 76.56 to 70.19 during the repeat. Temperature and drive link speed were unrecorded. The [first production release baseline](#first-production-release-baseline) supersedes these loaded runs for latency comparisons.
