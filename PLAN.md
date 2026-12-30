# Roadmap to LLM-Guard 1.0

The [requirements](PRD.md) define the target. [Decisions Q1–Q68](docs/DECISIONS.md) capture the rationale. This roadmap gives the integration order. Beads holds ownership, dependencies and current status. Use `bd ready --type task`, then `bd show <id>`. The issue prefix is `llmg`.

## Delivery sequence

Each change should leave a working main branch. The version numbers are planning targets. Begin characterization, privacy regressions, corpus design and dependency checks early. A security correction can ship as soon as its affected paths are verified.

| Phase | Candidate release | Outcome and evidence |
| --- | --- | --- |
| 0 · Baseline | Before changing behavior | Capture shipped CLI and scanner fixtures, startup and dense-input RSS, local recipes and platform metadata. Establish specifications, evaluation protocol and documentation checks. |
| 1 · Safety | 0.11 | Close the offline alias and missing-file gaps. Verify zero outbound requests, sanitized diagnostics, provider defaults, transport and credential migration. |
| 2 · Engine | 0.12 | Extract provider dependencies and compile a validated, synchronous scanner once. Prove parity in all callers. Start compact evidence and retention work against the original score. |
| 3 · Detection | 0.13–0.14 | Introduce bounded versioned packs and evidence reconciliation. Compare legacy and candidate scoring on the same corpus. Require a reviewed promotion decision. |
| 4 · Integration | 0.15–0.16 | Verify bounded reporting, versioned configuration, CLI contracts and migrations. Compare Rig with direct HTTP before consolidating providers. Verify Inspector and browser behavior. |
| 5 · Qualification | 1.0 RC → 1.0 | Rehearse rollback and collect the [release evidence](PRD.md#release-criteria) on Apple Silicon. Document a go or no-go decision before authorizing distribution. |

## Backlog map

| Epic | Beads | Scope |
| --- | --- | --- |
| E01 | `llmg-blb` | Characterization and Apple Silicon baselines |
| E02 | `llmg-dps` | Offline selection and configuration trust |
| E03 | `llmg-j9d` | Credentials and transport safety |
| E04 | `llmg-6gu` | Product documentation and portal |
| E05 | `llmg-tuk` | Domain invariants and library errors |
| E06 | `llmg-ma8` | Compiled synchronous core |
| E07 | `llmg-4a0` | Rule schema and composition |
| E08 | `llmg-wa2` | Labeled detection evaluation |
| E09 | `llmg-xcl` | Evidence reconciliation and scoring v2 |
| E10 | `llmg-kb2` | Bounded findings and streaming reports |
| E11 | `llmg-bfc` | Provider pipeline and Rig comparison |
| E12 | `llmg-3mi` | Configuration and report compatibility |
| E13 | `llmg-gxb` | Inspector and browser parity |
| E14 | `llmg-hc7` | Verification and dependency policy |
| E15 | `llmg-6pm` | Apple Silicon release artifacts |
| E16 | `llmg-tca` | Release qualification and migration |
| E17 | `llmg-ui0` | Additional distribution channels after v1 |
| E18 | `llmg-e29` | Evidence-backed detectors after v1 |

E01–E16 cover release work. E17 and E18 are post-release investigations. Additional native platforms, Docker, new detector technologies and incremental log processing are outside the current delivery commitment.

## Integration gates

- Measure before optimizing. Compare bounded retention with exhaustive reference scoring, then repeat against the candidate policy.
- Resolve security-critical provider behavior independently of the SDK comparison. Require equivalent wire requests and error handling before retiring any supported path.
- Keep the legacy reader and scoring replay available during migration. Verify examples, schemas, exit statuses and rollback before switching defaults.
- Keep the product demo at the Pages root. Stage Zensical under `/docs/` and generated Rust API docs under `/api/`. Check links, examples and navigation together before deployment.
- Publish only after explicit release authorization. GitHub Releases, Homebrew formula and cask, signed arm64 archives and reusable crate packages are the initial distribution targets.

The [historical baseline](docs/archive/README.md) preserves the hackathon plan and original assumptions.
