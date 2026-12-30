# Moving from v0.10.0 to v1.0

Provider selection is implemented in the development branch. Pass `--providers-config ./llm_providers.yaml` for a project file. The CLI no longer assumes OpenAI. Inspector and CLI share the user store by default. Rust callers should use `ProviderProfiles::load_optional` only for first-run user storage, `load` for explicit files and fallible `select` in place of `profile`. Set `LLM_GUARD_PROVIDER` when calling `LlmSettings::from_env`.

Source builds limit all adapters to two retries, including Rig-backed requests. Explicitly set zero to disable retries. Public HTTP and HTTP hostnames other than `localhost` now fail. See [transport configuration](USAGE.md#configuration). Rust struct literals need `allow_private_http: None` on profiles and `private_http_endpoint: None` on settings unless you authorize a specific private address.

The source CLI and Inspector now read `keychain_account` and `api_key_env` references. Use [the Keychain setup guide](INSPECTOR.md#credentials-and-private-data). Rust profile literals need `keychain_account: None` unless using Keychain. Remove the old Rust profile field `api_key`. Both source applications now reject literal keys outside explicit migration. Startup never transfers credentials.

## Import a legacy credential

Close editors, inspect provider names and destinations yourself, and work in a private directory. Use one explicit file per invocation. Substitute `--config ./settings.toml` for general TOML, JSON or YAML with `llm.provider` and `llm.api_key`. The migration accepts named and bare-list provider YAML.

```sh
llm-guard-cli --providers-config ./providers.yaml config migrate --dry-run
llm-guard-cli --providers-config ./providers.yaml config migrate --apply --consent
llm-guard-cli --providers-config ./providers.yaml config migrate --rollback --consent
```

Preview is the default. It counts keys without opening Keychain or contacting a provider. Apply creates and verifies fresh endpoint-bound accounts, rewrites the file privately and atomically, and normalizes formatting, dropping comments. Keep the adjacent `.llm-guard-import` receipt. It stores a transaction ID and a digest of the sanitized replacement. Concurrent changes stop the operation. Do not edit the file between import and rollback.

Rollback after replacement switches imported accounts to environment references such as `LLM_GUARD_IMPORTED_KEY_1`, numbered by position. Supply these variables independently before using a provider again. Imported entries remain available in Keychain. After an interrupted import with an unchanged original, rollback removes only staged items matching the transaction label. If either file has changed, review it manually before proceeding. No command restores plaintext or erases existing backups.

The table summarizes the transition. Candidate scoring and canonical packs remain opt-in in source builds. Current flags are in the [CLI guide](USAGE.md).

## Transition contracts

| Surface | Shipped v0.10.0 | Target |
| --- | --- | --- |
| Rule loading | Embedded keywords and regex files, replacement directory | Pinned canonical JSON packs, explicit composition, legacy import with a comparison report |
| Scoring | Floating point, length scaling and family dampening | Versioned fixed point, evaluated evidence reconciliation and independent thresholds. Preserve legacy replay. |
| Provider choice | Working-directory YAML, ambient overrides and possible OpenAI fallback | Explicit review and trusted provider selection. Reserve noop. Missing, empty or unresolved explicit files fail before constructing a live client. |
| Credentials | Environment or plaintext settings | Keychain references preferred in Inspector, environment references for automation. Plaintext input limited to explicit migration. |
| Output | Unversioned reports with masked excerpts | Versioned schema, effective rules and scoring identities, completeness, provider status and retained counts. Standard disclosure by default. |
| Usage errors | Clap may return 2 for invalid syntax | Syntax errors exit 64. Completed low, medium and high scans retain 0, 2 and 3. Operational failures exit 1. |

## Configuration and secrets

Resolve each setting from explicit flags, environment, an explicitly trusted file, user-level configuration and safe defaults, in that order. Validate the final combination and credential binding. Reject unknown keys, ambiguous profiles and inappropriate endpoint overrides. Expose sanitized effective values with their source. Keep all resolution in memory without process-wide environment mutation.

1. Inventory explicit settings, pinned rules and downstream JSON consumers. Save sanitized effective settings and synthetic replay fixtures. Do not duplicate literal credentials.
2. Use [config validate and config show](USAGE.md#configuration) before enabling review. Add `schema_version = 1` at the root of general TOML files, above any table headers. Unknown fields now fail. Run a migration dry run separately for each file containing a literal key. Startup never rewrites files. Require separate affirmative consent before transferring any existing credential.
3. Stage validated replacements privately on the same filesystem. Resolve and verify the selected store entry first. Detect concurrent changes and reject symlink replacement. Abort cleanly on permission failure, cancellation or identity mismatch. Commit atomically and retain a secret-free rollback record.
4. On failure before replacement leave the source intact and clean up newly staged entries only when owned by this transaction. After replacement, roll back via compatible environment references and sanitized previous settings. Never reconstruct plaintext files or remove pre-existing Keychain entries.
5. Rehearse with synthetic credentials, offline mocks and both application entry points. Compare effective destinations, disclosure limits, pack identities and score changes before switching defaults.

## Streaming JSON in source builds

The source CLI and browser now omit finding excerpts by default. Allow an absent `excerpt` key or use `scan --json --disclosure masked` on the CLI. Accept the new [completeness and count fields](USAGE.md#finding-limits-in-source-builds). Only consume a fully parsed record with `status` equal to `complete` and a matching process exit for single scans. For tail mode, require a terminating newline and check each record separately. The [v1 producer schema](../schemas/scan-report-v1.schema.json) applies to successful scans and operational failures. Syntax errors exit 64 without JSON. A write error can leave incomplete output. Use the [exit and review tables](USAGE.md#scan-report-v1-in-source-builds) to handle each outcome.

Rust callers can pass `scanner.scan_with_disclosure(text, mode).as_ref()` to `JsonFormat::Pretty.write_report`. For candidate scoring use `score_v2_with_disclosure` and `JsonFormat::Line.write_v2` with a `ScorePolicy`. Candidate counts use reconciled winners. The separate `suppressed_matches` count covers duplicate evidence. Both formats write one newline-terminated record. Flush the destination and check the scan result separately from the write result. The writer can withhold prepared excerpts but cannot reconstruct omitted ones. Keep `scan` and `render_report` together for legacy replay.

The writer records `engine_version` from the core crate. For explicit packs, `rules_sha256` matches the effective pack digest. For legacy rules, it is the SHA-256 of compact JSON for the ordered, validated Rust rule slice before matcher compilation. Reordering those rules changes the digest even when scores match. The digest excludes custom detector code. Keep the extension revision separately when `custom_detectors` is true or `scoring` is `custom`.

The legacy writer includes the actual threshold policy. Detailed reports add `scoring_config`. The candidate uses integer `score_hundredths` and thresholds in hundredths. These units follow the scoring identity. The report major is independent of the scoring and pack versions.

Rust struct literals for `ScanReport` must migrate to `ScanReport::new` or `ScanReport::from_breakdown`. Scans carry private provenance from the compiled snapshot. Manual and deserialized legacy reports use `scoring: external` because they lack verified provenance. The Rust-internal serde representation remains separate from the machine report. Use `write_reviewed` with the actual `ReviewMode` and check `ReviewMode::exit_code` when integrating review. Use `write_failure` for typed pre-scan failures.

## Consumer changes

Use minimal disclosure for identity, policy, score, band and counts. Standard adds rule IDs, weights, spans and breakdown. Masked adds explicitly requested filtered excerpts. Provider sharing has its own controls. Consumers must check the schema major version, status and exit before trusting a score. Ignore additive fields within compatible versions.

| Condition | Target assessment | Local score |
| --- | --- | --- |
| Complete, including limited presentation | complete, with truncation indicator where applicable | Authoritative |
| Input over limit | rejected | Unavailable |
| Rule compilation or configuration error | failed | Unavailable |
| Detector could not finish | incomplete | Unavailable |
| Optional provider unavailable | complete with explicit warning | Authoritative |
| Required provider unavailable | failed operation with provider status | Retain completed local result separately |
| Interrupted operation | cancelled | Unavailable |

The source flag `--require-llm` requests a live review and requires an explicit `--provider`. An offline placeholder cannot satisfy it. Treat `failed` with `reason: required_verdict` as exit 1 even when `local.risk_band` is low. Treat a cancelled operation as unassessed. Tail remains snapshot-based and emits one JSON record per changed snapshot.

## Read v1 reports from automation

Use the [sample Node.js reader](../examples/read-report.mjs) with the source CLI. Run this from the checkout after `just migration-local`. Save the scanner's exit even when the shell uses `set -e`. A medium or high result also makes the reader return a nonzero exit.

```sh
scan_exit=0
report=$(target/debug/llm-guard-cli scan --json --disclosure minimal --file examples/prompt_safe.txt) || scan_exit=$?
printf '%s\n' "$report" | node examples/read-report.mjs "$scan_exit"
```

The example prints a low decision and exits 0. For a single scan, `readScan(json, processExit)` checks the report major, review state, scoring units, thresholds, band and both exits. It supports `legacy-v1` and `candidate-v2`. Supply a separate interpretation for custom or external scores. For tail output, buffer through the newline and call `readSnapshot(line)` for each record. Discard a partial last line. The final process exit cannot validate earlier snapshots.

| Input | Reader behavior |
| --- | --- |
| Known major with additional fields | Ignore unused fields, including new policy metadata |
| Completed scan, optional review unavailable | Return the local band and provider status |
| Rejected, incomplete, failed or cancelled | Return status and exit 1 without a band, even if a nested local result exists |
| Unversioned, unknown major, invalid decision or inconsistent exit | Reject the input. The command writes a generic diagnostic and exits 1. |
| CLI syntax error | Handle scanner exit 64 before parsing. No report exists. |

The reader checks the fields it uses. Keep [strict schema validation](../schemas/scan-report-v1.schema.json) in producer tests. A schema that forbids additional properties would reject compatible additions in downstream clients. Independently enforce any required review mode and approved rules for your deployment.

### Upgrade and roll back a local scanner

1. Save the original binary, its arguments, a secret-free configuration and the exact legacy rule files. Record the revision and hashes. The tag and current source can both report engine version `0.10.0`. Use the report major to select a reader. Keep unversioned input on an explicitly selected legacy path.
2. Stage the new binary alongside the old one. Run `config validate` and `config show` with the explicit [v1 example](../examples/settings-v1.toml). Check effective values and origins. Keep review disabled for replay. Test your upgraded reader before switching producers. The v0.10.0 browser can display a score from an unknown major or a failed record that still has legacy fields. Deploy the browser and its WASM together.
3. Replay the original files with `--rules-dir` first. Then [convert the directory](RULE_AUTHORING.md#versioned-json-packs) and compare `pack-pin --file` with an independently reviewed pin. Stage the file beside a [manifest](../examples/bundled.manifest.json) and set the layer's `file` to its relative path. Replace `--rules-dir` with `scan --pack-manifest PATH`. Verify `pack.sources` against the approved pins and `rules_sha256` against the effective pack digest. Legacy files and converted packs use different digest inputs.
4. Compare exits, scores, bands, counts and evidence on synthetic cases. Use masked disclosure only when comparing synthetic excerpts. On pin mismatch or unexpected drift, stop the upgrade. Restore the original binary, matching reader, arguments and unmodified files. Replay the same cases and require the original output. Keep live review disabled until destinations and credentials have been checked again. [Credential rollback](#import-a-legacy-credential) is separate.

`just migration-local` rehearses this switch in a temporary directory on Apple Silicon. It compares all legacy report fields for the six frozen pilot inputs and the medium and high regression fixtures, changes one rule to trigger a pin failure, then repeats the original v0.10.0 scans. It also checks the syntax exit change from 2 to 64. This is a local compatibility test. It does not install a package, modify user settings, access Keychain or contact a provider.

## Compatibility and rollout

The checked schema rejects undocumented output from this producer. Consumers should ignore additional fields in a known major and reject unknown major versions, states or inconsistent exits. During pre-1.0 releases publish migrations alongside each breaking change. At v1, follow semantic versioning for public Rust APIs, keep CLI flags and exit meanings stable within a major version and version JSON, configuration, pack and scoring contracts explicitly. Treat UI layout and human formatting as presentation. Ordinarily retain deprecated interfaces through at least one minor release and remove at a major boundary. Document accelerated security changes with a reason and recovery instructions.

Rehearse upgrade and rollback on Apple Silicon before distribution. Verify packaged rule availability, compiler floors, schema fixtures, CLI/Inspector/browser parity, signature and checksum results, and consumer behavior with both scoring versions. Record a release decision separately from authorization to publish.

## Rust scanner API

Source builds expose scanner and report types through the crate root. After migrating CLI, Inspector, WASM and the snapshot tests, the pre-1.0 development branch removes the redundant asynchronous scanner interfaces. Migrate before updating.

| Earlier surface | Source build |
| --- | --- |
| `scanner::default_scanner::DefaultScanner` and optional `prepare().await` | `llm_guard_core::CompiledScanner::bundled()?` or `CompiledScanner::builder().build(&rules)?` |
| Async `RuleRepository`, `Scanner::scan` | `FileRuleRepository::load()?` or a caller-owned slice, then `scanner.scan(text)?` |
| `report::render_report` | `llm_guard_core::render_report` |
| Unused `VerdictProvider` | `llm_guard_providers::ReviewService` in the native application |

Run `cargo run --locked -p llm-guard-core --example extend` for the [downstream example](../crates/llm-guard-core/examples/extend.rs). A trusted `Detector` replaces one named rule’s matcher and emits nonempty, ordered, non-overlapping byte spans. Invalid spans, duplicate bindings and missing IDs fail explicitly. Reload preserves bindings. A `ScoringStrategy` derives a checked final score from the complete breakdown. The configured thresholds map that score to the band. The breakdown still describes the built-in contributions and its own score method returns the baseline. Extensions are trusted in-process Rust code and must bound their own work.

Explicit v1 scans attach an optional `pack` identity to `ScanReport`. Use the constructors described above. For an unversioned representation of a legacy scan, call `render_report(&report, OutputFormat::Json)?`. The source CLI writes the versioned format. See [manifest semantics](RULE_AUTHORING.md#pin-and-compose-v1-packs).

### Trying candidate scoring

Keep `scanner.scan(text)?` for legacy replay. To compare both models locally, use the same compiled scanner and call `scanner.score_v2(text)?` independently. Read `assessment.score.hundredths()` in integer hundredths and classify with `ScorePolicy::default().band(assessment.score)`. For example, 4,000 means 40 points and is medium by default. With `ScorePolicy::new(4001, 8000)?` it is low. Propagate scan errors before applying policy. See [the arithmetic and retention rules](ADR/0006-evidence.md#candidate-v2-arithmetic).

## Provider requests in source builds

Use `ReviewService::new(&settings)?` and `prepare` for inspection or `review` for an explicitly authorized request. `PreparedReview::prepare` remains a convenience method. The offline provider has no outgoing request.

This pre-1.0 change removes the `LlmClient` trait, `build_client` and the public standalone clients. Replace `client.enrich(text, &report).await` with `service.review(text, &report).await`. Replace `NoopLlmClient::verdict()` with `ReviewService::offline_verdict()`. The compatibility module still re-exports shared reports and the service. Existing custom clients must use an application-owned interface.

Choose the profile explicitly. OpenAI uses Responses. For the former `OpenAiClient` chat protocol use a matching OpenRouter, Ollama, oMLX or Hermes profile and verify the endpoint and auth before sending. Gemini uses GenerateContent. Anthropic and Azure now use the same prepared requests as Inspector, including the configured API version, token limit and strict assistant role validation. Set the Azure deployment explicitly. Check model defaults and inspect the sealed request before switching. HTTP failures from these two adapters now use the generic Model diagnostic.

The provider crate drops its direct `async-trait` dependency. Other dependencies can still pull it in. Rig stays for typed conversion under the [comparison decision](ADR/0007-provider-boundaries.md).

Every live adapter requests at most 200 output tokens. Gemini now explicitly sets this field. Responses are capped at 1 MiB. The verdict must be a complete JSON object, optionally inside one closed code fence, containing only `label`, `rationale` and `mitigation`. Labels are case sensitive. Each explanation field requires 1–4,096 UTF-8 bytes with non-whitespace content. Only line feeds and tabs are permitted control characters. JSON5, automatic repair of truncated JSON and synthesized unknown verdicts have been removed from the review pipeline. A failed review leaves the local assessment intact.

## macOS packaging changes

Use `just package-macos-local` for local arm64 archives. The packaging script now requires explicit options for Developer ID signing and Apple submission. Remove implicit signing from automation that previously passed only environment variables. The new checksum manifest covers two ZIPs, two CycloneDX inventories and one unsigned provenance record. Download all five files for a full check. The published v0.10.0 manifest covers only its two ZIPs. See the [release checklist](RELEASE_CHECKLIST.md#packaging) for approval boundaries and the local rehearsal.

## Rehearse library packaging

Use `just packages-local` on a clean checkout with cached dependencies, Python 3.13 or newer, stable Rust and rustup toolchain 1.95.0. Cargo packages and verifies all three library archives offline. A separate consumer extracts the archives, verifies metadata, license and rule bytes, resolves the unpublished crates locally, checks the scanner dependency tree and runs each README example on both compilers. Keep the matching version alongside each provider path dependency on a version bump. The workspace version still describes a development build. Assign a release version before publication.

The workspace now declares MIT to match the shipped LICENSE, README and Inspector. The earlier workspace manifest also listed Apache-2.0 without a corresponding license file. Each library includes the project license. Cargo packages the linked rule sources in core as regular files. Preserve symlinks in source checkouts.

On 2026-12-30 the crates.io API returned no exact record for [llm-guard-core](https://crates.io/api/v1/crates/llm-guard-core), [llm-guard-credentials](https://crates.io/api/v1/crates/llm-guard-credentials) or [llm-guard-providers](https://crates.io/api/v1/crates/llm-guard-providers). Recheck ownership, name availability and version before any separately authorized release. Publish core and credentials before providers and wait for index propagation. CLI and web packages are excluded from registry publication.
