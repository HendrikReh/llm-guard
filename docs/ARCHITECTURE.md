# LLM-Guard Architecture Overview

This document summarises the moving pieces that turn raw prompt text into an actionable risk report. It complements the detailed ADRs under `docs/ADR/`.

## Provider changes in source builds

Scanner consumers depend only on `llm-guard-core`. It exports the rules, scanner, checked values, typed errors, reports and byte-preserving masking helper. The CLI and Inspector also depend on `llm-guard-providers`, which imports core and the native credentials adapter. This direction keeps Tokio, HTTP, Rig, YAML and Keychain out of the normal scanner graph. The WASM bridge uses only core.

Move provider imports from `llm_guard_core::llm` to `llm_guard_providers`. Legacy modules using both surfaces can use `use llm_guard_providers::compat as llm_guard_core;` during migration. The facade uses the same report types and request implementation as direct imports. For thresholds use `RiskThresholds::new(medium, high)?` and the matching accessors. See [migration guidance](MIGRATION.md) for credential changes.

The CLI and Inspector resolve one profile before preparing a live request. The [native credential adapter](../crates/llm-guard-credentials/src/lib.rs) reads the selected environment variable or an existing macOS Keychain generic password scoped to the endpoint and account. The scanner never receives a credential store. The WebAssembly dependency graph excludes the adapter.

The CLI, health checks and Inspector use [ReviewService](../crates/llm-guard-providers/src/llm/service.rs). It selects one adapter from the [capability table](../crates/llm-guard-providers/src/llm/capabilities.rs), reuses its HTTP client and never resolves credentials itself. Inspector prepares a request for confirmation. The CLI runs the same preparation immediately before sending. Both paths use [strict verdict validation](../crates/llm-guard-providers/src/llm/verdict.rs). Model output never changes local scoring, policy or exit bands.

Both applications use [prepared requests](../crates/llm-guard-providers/src/llm/review.rs) and a [bounded transport](../crates/llm-guard-providers/src/llm/transport.rs). Rig supplies request conversion for OpenAI, Anthropic and Azure with its HTTP and streaming adapters disabled. See the [direct Anthropic comparison](ADR/0007-provider-boundaries.md#anthropic-comparison-on-apple-silicon-2026-12-30) for the retention decision and measurements. The response decoder reads only assistant text from bounded JSON. The same HTTP layer enforces destination policy, timeouts, redirects, retry limits and the 1 MiB body cap for all providers, including the standalone clients. Inspector retains the handoff from preview to confirmation. Local scans and the offline provider skip credential resolution.

## CLI data flow

The implementation below describes v0.10.0. See the [target architecture](#target-architecture-for-v1) for the planned changes.

```
        ┌────────────┐
        │ CLI Inputs │  (stdin | file | --tail)
        └─────┬──────┘
              │ UTF-8, 1 MB by default
              ▼
┌────────────────────────┐
│ llm-guard-core::scanner│
│ - FileRuleRepository   │───┐  embedded rules or --rules-dir
│ - CompiledScanner      │   │
└────────┬───────────────┘   │
         │ findings (rule id, span, excerpt, weight)
         ▼                   │
┌────────────────────────┐   │
│ Risk Scoring           │   │
│ - family dampening     │   │
│ - length normalisation │   │
└────────┬───────────────┘   │
         │ ScoreBreakdown    │
         ▼                   │
┌────────────────────────┐   │
│ Optional LLM verdict   │<──┘ (Rig for OpenAI, Anthropic and Azure. HTTP clients for Gemini, OpenRouter, Ollama, oMLX and Hermes)
└────────┬───────────────┘
         │
         ▼
┌────────────────────────┐
│ Reporting              │
│ - Human / JSON output  │
│ - Exit code 0/2/3      │
└────────────────────────┘
```

## Desktop and browser

[Inspector](INSPECTOR.md) runs the core scanner in a separate GPUI workspace. The editor keeps up to five recent scans in memory. Standard disclosure preserves original UTF-8 byte spans without allocating per-finding excerpts. Only preview preparation masks the prompt for a provider. The [request preview](../inspector/src/providers/preview.rs) works on a separate draft, so editing the excerpt leaves the prompt and the scan report intact. Only confirmation sends the prepared request.

The [Inspector review controller](../inspector/src/providers/review.rs) resolves explicit references through the same provider settings code as the CLI. A background Keychain lookup receives the profile and credential store only. The callback checks the profile generation and current revision before opening a preview, or compares the current form before showing a validation result. The dialog rechecks the draft, disclosure switch and displayed JSON on confirmation. Moving the prepared request into the send task preserves its body and authentication. Dropping the cancellation sender stops the local HTTP future, including retry waits. A generation check discards stale completions even if the response and cancellation race.

The [browser entry point](../crates/llm-guard-web/src/lib.rs) prepares the bundled scanner on the first input within the 4,096 Unicode scalar limit. A `LazyLock` shares the initialization result across calls in that WebAssembly instance. Each call runs synchronously on the browser thread behind the existing Promise API and writes a fresh standard JSON report. The scanner caches neither prompts nor reports. Cargo excludes the LLM adapters and their HTTP dependencies from the WebAssembly build.

The [demo](../site/app.js) checks the schema version, completion status, local review policy and score before rendering. In a standard report the disclosed count and retained count must both equal the number of rows. When the total is larger, the page shows how many matches it can display. It checks UTF-8 byte boundaries before mapping a selected span to the UTF-16 offsets the editor needs.

## Crate Responsibilities

| Location                              | Responsibility
|---------------------------------------|-----------------------------------------------------------------------------------------------
| `crates/llm-guard-cli`                | Parses CLI flags, enforces the configured input limit, tails files, and orchestrates health checks.
| `crates/llm-guard-web`                | Exposes the local scanner and its input limit to the GitHub Pages demo.
| `inspector`                           | Provides the native macOS editor, revision comparison, profile settings and request preview.
| `crates/llm-guard-core/src/scanner`   | Normalises rule data, performs keyword/regex scanning, and scores findings.
| `crates/llm-guard-core/src/report.rs` | Renders human-readable and JSON summaries, including the risk band.
| `crates/llm-guard-providers/src/llm`       | Handles provider-specific verdict enrichment and rig.rs integration.

## Key Design Choices

- **Rule loading** — `FileRuleRepository::load` caches a snapshot. To use another source, supply a validated slice of rules to `ScannerBuilder::build`.
- **Scoring Heuristics** — `ScoreBreakdown` tracks raw vs. adjusted weight, a per-family contribution list, and the length normalisation factor. A dampening factor (default `0.5`) reduces the impact of repeated hits in the same rule family.
- **Input limit** — The CLI reads stdin and files in 8 KB chunks and rejects oversized or invalid UTF-8 input. Tail mode uses the same [configurable limit](USAGE.md#input-limit), which defaults to 1,000,000 bytes.
- **Provider requests** — [ReviewOptions](../crates/llm-guard-providers/src/llm/review.rs) masks the full input before applying `max_excerpt_chars` (default 800). It takes the first `max_findings` matches in descending weight order (default eight). A zero limit leaves an empty list. With `include_scan_details: false`, the serialized scan context contains only the excerpt. The local report retains the highest-priority 100 findings by default and counts all matches.
- **Model verdicts** — The Rig adapter falls back to `unknown` for some malformed responses. A failed call produces a warning and a local CLI report with a null verdict.
- **Exit Codes** — Risk bands map to `0` (low), `2` (medium), and `3` (high). CI/CD pipelines can gate deployments by capturing these codes.

## File Structure Cheatsheet

```
inspector/               # Standalone GPUI workspace
site/                    # GitHub Pages source and Inspector screenshots
crates/
  llm-guard-web/          # WebAssembly bridge for the Pages demo
  llm-guard-cli/
    src/main.rs           # CLI entrypoint
    tests/health.rs       # Provider health integration test
  llm-guard-core/
    src/scanner/mod.rs    # Domain model & traits
    src/scanner/default_scanner.rs
    src/report.rs
  llm-guard-credentials/  # macOS Keychain and environment adapter
  llm-guard-providers/
    src/llm/              # Providers and settings
rules/
  keywords.txt            # pipe-delimited keyword rules
  patterns.json           # JSON regex rules
docs/
  ARCHITECTURE.md         # this file
  RULE_AUTHORING.md       # rule authoring guidance
```

## Bounded local evidence

The [collector](../crates/llm-guard-core/src/scanner/default_scanner/evidence.rs) merges one Aho-Corasick cursor with the regex cursors in byte order. A bounded heap keeps the best spans and rule references. The scorer records counts and the first position of each family within a weight group. Replaying those groups in descending weight order preserves the legacy floating-point addition order, including full versus dampened contributions. Memory for evidence depends on the compiled rules and retention limit. Input and its masked representation still scale with input bytes.

Masking runs once after selection when at least one finding survives. Local reports preserve the original UTF-8 byte offsets. See [finding limits](USAGE.md#finding-limits-in-source-builds).

## Target architecture for v1

Source builds use `CompiledScanner::bundled()?` or `CompiledScanner::builder().from_repository(&repo)?` before scanning. Call `scanner.scan(text)?` synchronously. A shared instance supports concurrent scans. The CLI compiles before reading input, Inspector stores the initialization result, and the browser shares one immutable snapshot per WebAssembly instance. Explicit `scanner.reload(&repo)?` rereads files and swaps matchers only after successful compilation. See [Rust API migration](MIGRATION.md#rust-scanner-api) for the synchronous replacements and extension points.

```text
CLI / Inspector ──→ configuration, credentials and policy
         │                       │
         ▼                       ▼
WASM → compiled scanner ──→ complete assessment ──→ local reporting
         ▲                       │
         │                       ▼ explicit consent in native apps
   validated packs        disclosure policy → prepared request
                                              ↓
                                provider transport → validated verdict
```

The [engine](ADR/0005-engine.md) owns validated input, immutable matchers and [scoring](ADR/0006-evidence.md). Interpreting a score, choosing credentials, reading files and making network requests belong to consumers. Keep the existing browser demo local. Native applications share [provider preparation](ADR/0007-provider-boundaries.md). Inspector additionally requires preview confirmation. The optional verdict is attached after scoring.

## Streaming reports in source builds

The [JSON writer](../crates/llm-guard-core/src/report/stream.rs) takes the result of a finished scan. Legacy and candidate scoring use the same completion and [disclosure rules](USAGE.md#local-json-disclosure-in-source-builds). A detector can fail on its last hit. The writer emits a score only after all matching and aggregation succeed. A zero retention cap preserves the totals. Minimal disclosure can hide rows even when the caller retained them for another purpose.

Standard and minimal scans skip masking and window extraction. Masked scans filter the input once before slicing the retained spans. The CLI writes borrowed rows to a buffered output stream, then flushes once per report. Tail still reads whole snapshots. The WASM boundary returns a string to JavaScript. Provider review has its own input preparation and sharing controls.

The [scan report contract](USAGE.md#scan-report-v1-in-source-builds) separates local assessment from the review requirement. The core writer and CLI share `ReviewMode::exit_code`. The CLI tags preparation failures before writing, so it never appends a second failure object to a partially written document. Only a completed local assessment carries a score. If a required verdict is unavailable, the writer puts that assessment under `local` and returns a failed operation at the root.

## Further Reading

- [ADR 0002 — Workspace Architecture](./ADR/0002-workspace-architecture.md)
- [ADR 0004 — Aho-Corasick + Regex Detection](./ADR/0004-aho-corasick-regex-detection.md)
- [docs/RULE_AUTHORING.md](./RULE_AUTHORING.md)
