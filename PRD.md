# LLM-Guard product requirements

**Accepted direction for v1.0, 2026-12-30.** The current release is v0.10.0. Use the [CLI guide](docs/USAGE.md), [Inspector guide](docs/INSPECTOR.md) and [data handling notes](docs/SECURITY.md) for what ships today. The [roadmap](PLAN.md) explains how to reach these requirements.

## Users and scope

Developers need a reproducible scan in an application or build. Analysts need to inspect which parts of a prompt contributed to a result, compare revisions and review exactly what they would send to a model. Rule authors need to test policies against labeled examples before changing defaults.

LLM-Guard identifies evidence of prompt injection, instruction manipulation and sensitive information requests. It reports uncertainty and leaves enforcement to the caller. A low score cannot establish safety. Exclude automatic rewriting, autonomous remediation, proxying, enterprise policy administration and general data loss prevention.

**Native support is limited to macOS on Apple Silicon.** The local reference Mac determines performance qualification. The library, CLI and GPUI Inspector are release-critical. Inspector is the primary graphical application. Retain the existing local WebAssembly demo, its 4,096-scalar limit, Pages deployment and CLI parity checks. Defer other native targets, container distribution and a browser compatibility matrix. Existing hosted build jobs do not expand support.

## Required behavior

| Area | Acceptance contract |
| --- | --- |
| Local scanning | A synchronous, reusable Rust engine accepts UTF-8. Invalid configuration or rules fail before input processing. The core requires no network client, async runtime, credentials or macOS services. |
| Input | The CLI reads stdin or a file with a default ceiling of 1,000,000 bytes enforced while reading. Tail mode compares whole snapshots, skips unchanged content and emits one record per changed snapshot. Restart to reload rules. |
| Evidence | Each match carries rule and family identity, original half-open UTF-8 byte offsets and weight. Display the contribution, reduction or suppression. Keep highlight positions correct after masking, normalization and UTF-16 conversion. |
| Scoring | Produce a bounded, reproducible score and independent policy band. Model output never changes them. Default thresholds start at 25 and 60. Promote new scoring only after [evaluation](docs/EVALUATION.md). |
| Rules | Ship an embedded, pinnable, versioned pack. Allow validated local composition and explicit overrides. Keep the engine, scoring, policy and effective pack identifiable for replay. |
| Privacy | Local scanning and validation remain offline. No telemetry, crash uploads, automatic downloads or background discovery. Separate reporting preferences from consent for provider requests. See the [threat model](docs/THREAT_MODEL.md). |
| CLI and automation | Versioned JSON and JSON Lines distinguish incomplete scans, truncated presentation and unavailable model verdicts. Human diagnostics go to stderr in JSON mode. See [migration and exits](docs/MIGRATION.md). |
| Inspector | Preserve local editing, highlighted evidence, five in-memory revisions, comparison and editable confirmation. A changed draft must be revalidated and the confirmed body must match the request sent. |
| Resources | Retain at most 100 findings by default, in deterministic priority order. Report total and retained counts. Complete scoring across all evidence or return an explicit failure without an authoritative score. |

## Release criteria

1. Run the [performance protocol](docs/PERFORMANCE.md#repeatable-protocol) on the local M4 Pro and compare the candidate with [both idle baseline passes](docs/PERFORMANCE.md#first-production-release-baseline) at `7288d48`. Require p95 below 100 ms for 10,000 characters, startup below 50 ms and peak CLI RSS below 50 MB for the specified 1 MB scenarios.
2. Publish the evaluation protocol, reviewed dataset version, thresholds, metrics, regressions and limitations. Require at least 1,000 permitted labeled examples. Record threshold decisions before the held-out comparison.
3. Pass library, CLI, Inspector and browser parity tests, privacy regressions, locked dependency checks, compiler compatibility, documentation builds and downstream contract tests. Resolve critical and high release blockers. Record other exceptions with owners and review dates.
4. Verify the migration and rollback rehearsal, arm64 packages, checksums, signatures, notarization, Homebrew, SBOM, available provenance and release notes. Prepare reusable crates for separate publication approval.

[Architecture](docs/ARCHITECTURE.md) · [Decision register](docs/DECISIONS.md) · [Engineering conventions](AGENTS.md)
