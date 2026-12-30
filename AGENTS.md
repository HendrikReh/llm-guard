# Working on LLM-Guard

Read [PRD.md](PRD.md), [PLAN.md](PLAN.md) and the [decision register](docs/DECISIONS.md) before changing a contract. Current behavior is documented in [docs](docs/README.md). The target is macOS on Apple Silicon, with the existing local WebAssembly demo retained. Keep the portable core independent of the platform.

## Track and isolate work

- Use the Beads skill and `bd prime` when context is missing. Run `bd ready --type task`, inspect `bd show <id>`, then claim with `bd update <id> --claim`. Record discovered work and prerequisites in Beads. Close work after verifying acceptance and recording evidence. Keep durable facts in `bd remember`.
- Beads uses shared local Dolt storage. Linked worktrees must resolve the same database via `bd where`. A JSONL export is a passive view. Sync uses the separate Dolt remote. A Git commit alone does not publish issues.
- Reserve the main checkout for review, merges and services. Use one branch and worktree per task or agent. Create them together with `git worktree add -b <branch> "/Volumes/OWC Envoy Ultra/Worktrees/llm-guard/<task>"` and attach the checkout when supported. Keep external-drive concurrency at two or three worktrees.
- Work only in the assigned checkout. Use worktree-local Cargo targets and isolated temporary profiles. Share integration services only when their data and operations are isolated. Push branches, open PRs, publish releases and sync externally only with authorization. Clean up finished manual worktrees using `git worktree remove <dir>` after preserving work.

## Engineering expectations

1. Characterize existing behavior first. Add a regression test for fixes. Keep changes focused and independently reviewable. Follow domain responsibilities and dependency direction in the [engine ADR](docs/ADR/0005-engine.md).
2. Use rustfmt defaults, idiomatic names, typed errors for reusable code and contextual errors at application boundaries. Validate constructors and deserialization. Keep unsafe code out of portable crates. Avoid production unwraps and panics on external data. Explain unavoidable invariants and lint exceptions.
3. Review cohesion when a module grows past roughly 400 lines. Move unrelated responsibilities apart. Keep public types deliberate and documented. Add abstractions for supported use cases or meaningful boundaries.
4. Treat prompts, rules, configuration and model output as untrusted. Never log raw input, credentials or provider bodies. Use synthetic fixtures and local mocks. Accept credentials through environment references or the approved macOS credential adapter. Plaintext imports require explicit migration consent. Follow the [threat model](docs/THREAT_MODEL.md).
5. Preserve byte offsets, Unicode behavior, deterministic ordering, score independence and explicit failure states. Compare CLI, browser and Inspector on shared fixtures. Update schemas, migration notes and user guides when contracts change.
6. Review new dependencies for licensing, maintenance, advisories, footprint, duplicate versions and feature isolation. Keep both lockfiles reproducible. Document exceptions with owner, reason and review date.

## Release engineering targets

Set each published crate’s `rust-version` from actual compilation with its dependencies. Test that compiler and stable. Keep the floor fixed across patches and document increases. Inspector can have a separate tested minimum.

At each PR, verify formatting, lint, locked builds, tests, relevant UI and browser parity, dependency policy and documentation examples. Check schema compatibility and evaluation deltas when their inputs change. Schedule dependency audits and controlled benchmark runs. Collect measured results for both workspaces at release. See [the release criteria](PRD.md#release-criteria) for the promotion decision.

## Review requirements

Reviewers check module cohesion, dependency direction, validated invariants and testability against the [engine ADR](docs/ADR/0005-engine.md). For trust-boundary changes, update the [threat model](docs/THREAT_MODEL.md) and obtain independent review of failure behavior and privacy regressions. For policy, schema, scoring or coverage changes, explain baseline changes and include before and after evidence. Follow the [security response policy](SECURITY.md) for private handling. Keep sensitive evidence out of Beads and CI.

## Verification

Run `just verify-local` from the assigned checkout. It checks both workspaces, synthetic pilot deltas, schemas, migration and documentation examples. Run `just coverage-local`, `just policy-local`, `just msrv-local` and `just pages-local` separately for the [CI gates](docs/TESTING_GUIDE.md#github-actions-gates). Use `just check-local`, `just clippy-local` and `just test-local` for focused checks. The recipes scope Cargo output separately to `target/` and `inspector/target/`. See [the testing guide](docs/TESTING_GUIDE.md#worktree-recipes) for direct commands.

The full suite needs local sockets. Use [the testing guide](docs/TESTING_GUIDE.md) for Pages, coverage and packaging. Run appropriate checks for each change and report gaps. Verify links and examples for documentation. Record evaluation and local benchmark evidence for detection and performance changes.
