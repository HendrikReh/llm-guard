# Modernization decision register

All 68 decisions are accepted as design direction on 2026-12-30. An accepted experiment authorizes a comparison, without preselecting its outcome. The Apple Silicon amendment supersedes earlier platform proposals. Consult [current usage](USAGE.md) before running commands and the [roadmap](../PLAN.md) for Beads epic IDs.

## Product principles

| ID | Agreement | Epic |
| --- | --- | --- |
| Q1 | Build a production-quality, explainable assessment tool. Enforcement stays with the caller. | E16 |
| Q2 | Prioritize privacy guarantees even when configuration compatibility breaks. | E02, E03 |
| Q3 | Equivalent evidence should survive irrelevant capitalization, duplication and padding consistently. | E09 |
| Q4 | Provide a lightweight independent Rust library. | E06 |
| Q5 | Bound resource consumption even when many matches occur. | E10 |
| Q6 | Maintain product specifications and engineering standards beyond the hackathon. | E04 |

## Architecture and security

| ID | Agreement | Epic |
| --- | --- | --- |
| Q7 | Extract providers first. Split rule and reporting crates where dependency evidence warrants it. | E06 |
| Q8 | Use an immutable synchronous scanner supporting Send and Sync. | E06 |
| Q9 | Extend through declarative packs and documented Rust traits. Defer runtime plugins. | E06, E07 |
| Q10 | Require explicit trust for project-local provider settings. | E02 |
| Q11 | Share one request preparation and execution path across Inspector and CLI. | E11 |
| Q12 | Enforce HTTPS with limited local exceptions, reject redirects and disable agent retries by default. | E03 |
| Q13 | Version scoring and preserve legacy replay during migration. | E09 |
| Q14 | Stage detection, original offset mapping, evidence reconciliation and scoring. | E09 |
| Q15 | Establish labeled evaluation before substantial default rule expansion. | E08 |
| Q16 | Apply input, findings, excerpt, response and retry budgets. | E03, E10 |
| Q17 | Version JSON, validate schemas and assign syntax errors exit 64. | E12 |
| Q18 | Automate PR, scheduled and release verification for both workspaces. | E14 |

## Technical choices

| ID | Agreement | Epic |
| --- | --- | --- |
| Q19 | Compile once at construction. Reload by replacing a valid scanner. | E06 |
| Q20 | Validate identifiers, spans, limits, weights, scores and secrets at boundaries. | E05 |
| Q21 | Return typed library errors and sanitized application diagnostics. | E05 |
| Q22 | Adopt canonical JSON packs and import the two legacy formats. | E07 |
| Q23 | Compose packs deterministically with explicit overrides and disable rules by ID. | E07 |
| Q24 | Limit external pack parsing, compilation and aggregate resource consumption. | E07 |
| Q25 | Use fixed-point arithmetic and documented rounding. | E09 |
| Q26 | Evaluate diminishing contributions within each family. | E09 |
| Q27 | Separate observations, numeric score and caller policy. | E09 |
| Q28 | Require at least 1,000 curated examples with a locked evaluation split. | E08 |
| Q29 | Compare Rig and direct HTTP on one provider before deciding whether to remove Rig. | E11 |
| Q30 | Centralize authentication, endpoint, deployment, output and retry capabilities. | E11 |
| Q31 | Default machine output to standard disclosure. Make masked excerpts opt-in. | E10, E12 |
| Q32 | Use compact evidence and deferred excerpts. Measure sequential performance first. | E10 |
| Q33 | Keep snapshot-based tail semantics for v1. | E01 |
| Q34 | Keep reproducible engine and end-to-end benchmarks. | E01 |
| Q35 | Use pre-1.0 releases for incremental breaking changes and migrations. | E16 |
| Q36 | Use a single PRD, versioned decisions, release history and a historical archive. | E04 |

## Compatibility and distribution

| ID | Agreement | Epic |
| --- | --- | --- |
| Q37 | Focus on prompt security assessment and explanation. | E04 |
| Q38 | Support core, CLI, native Inspector and the existing secondary demo. | E13 |
| Q39 | Identify engine, rule pack and scoring versions independently. | E07, E12 |
| Q40 | Native support is macOS on Apple Silicon only. All other native targets are deferred. | E15 |
| Q41 | Prepare documented reusable crates for separately approved crates.io publication. | E15 |
| Q42 | Prioritize GitHub Releases, Homebrew and signed arm64 archives. Defer containers. | E15, E17 |
| Q43 | Keep the stable Rust surface small, with deliberate extension points. | E06 |
| Q44 | Define compatibility, security exceptions and deprecation windows. | E12 |
| Q45 | Version configuration, validate unknown fields, expose sanitized effective values and origins. | E12 |
| Q46 | Review dependency health, licenses, advisories, footprint and exceptions. | E14 |
| Q47 | Establish a tested compiler floor. Permit a separate Inspector floor. | E14 |
| Q48 | Forbid unsafe first-party portable code. Isolate reviewed platform bindings. | E05 |
| Q49 | Maintain a threat model and private security response process. | E14 |
| Q50 | Distinguish incomplete scans, optional provider failures and required verdict failures. | E12 |
| Q51 | Keep telemetry and background network activity absent. | E02 |
| Q52 | Use incremental PRs and characterization tests. | E01 |
| Q53 | Track dependency-ordered epics and acceptance criteria in Beads. | E04 |
| Q54 | Require recorded release evidence and a go or no-go decision. | E16 |

## Execution choices

| ID | Agreement | Epic |
| --- | --- | --- |
| Q55 | Retain the local WebAssembly demo and Pages deployment with parity checks. | E13 |
| Q56 | Keep GPUI Inspector as the primary graphical product. Future features require separate scope. | E13 |
| Q57 | Prioritize high-band precision and combined medium/high recall. | E08, E09 |
| Q58 | Require measured benefit, explanation and resource evidence for additional detectors. | E18 |
| Q59 | Use the local M4 Pro as the authoritative performance reference. | E01 |
| Q60 | Report exhaustion separately from presentation truncation. | E10 |
| Q61 | Prefer macOS Keychain in Inspector, use environment references for automation. | E03 |
| Q62 | Require local, explicit, reversible configuration migration. | E03, E12 |
| Q63 | Retire obsolete abstractions after parity and migration verification. | E06, E11 |
| Q64 | Review cohesion, dependency direction, invariants and testability. | E05, E14 |
| Q65 | Stage Zensical under /docs/ and rustdoc under /api/ alongside the demo. | E04 |
| Q66 | Use Beads for durable work status. | E04 |
| Q67 | Use isolated worktrees, scoped Cargo output and focused PRs. | E01 |
| Q68 | Sequence characterization, safety, engine extraction, evaluation, integration and qualification. | E16 |

[Target architecture](ARCHITECTURE.md#target-architecture-for-v1) · [Decision records](ADR/README.md) · [Migration](MIGRATION.md)
