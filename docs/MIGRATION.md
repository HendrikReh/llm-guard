# Moving from v0.10.0 to v1.0

Provider selection is implemented in the development branch. Pass `--providers-config ./llm_providers.yaml` for a project file. The CLI no longer assumes OpenAI. Inspector and CLI share the user store by default. Rust callers should use `ProviderProfiles::load_optional` only for first-run user storage, `load` for explicit files and fallible `select` in place of `profile`. Set `LLM_GUARD_PROVIDER` when calling `LlmSettings::from_env`.

Source builds limit all adapters to two retries, including Rig-backed requests. Explicitly set zero to disable retries. Public HTTP and HTTP hostnames other than `localhost` now fail. See [transport configuration](USAGE.md#configuration). Rust struct literals need `allow_private_http: None` on profiles and `private_http_endpoint: None` on settings unless you authorize a specific private address.

The source CLI and Inspector now read `keychain_account` and `api_key_env` references. Use [the Keychain setup guide](INSPECTOR.md#credentials-and-private-data). Rust profile literals need `keychain_account: None` unless using Keychain. Legacy plaintext keys remain readable but are omitted from serialization. The profile save operation refuses to write any remaining plaintext credentials. No automatic transfer or rewrite occurs. The migration commands below are still planned.

The table describes the migration design. Current flags remain documented in the [CLI guide](USAGE.md). New configuration commands, schemas and exit behavior below require implementation and verification before use.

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
2. Planned commands are `config validate`, `config show`, `config migrate --dry-run` and `config migrate`. Dry run reports only keys, origins and proposed operations. Startup never rewrites files. Require separate affirmative consent before transferring any existing credential.
3. Stage validated replacements privately on the same filesystem. Resolve and verify the selected store entry first. Detect concurrent changes and reject symlink replacement. Abort cleanly on permission failure, cancellation or identity mismatch. Commit atomically and retain a secret-free rollback record.
4. On failure before replacement leave the source intact and clean up newly staged entries only when owned by this transaction. After replacement, roll back via compatible environment references and sanitized previous settings. Never reconstruct plaintext files or remove pre-existing Keychain entries.
5. Rehearse with synthetic credentials, offline mocks and both application entry points. Compare effective destinations, disclosure limits, pack identities and score changes before switching defaults.

## Consumer changes

Use minimal disclosure for score, band and counts. Standard adds rule IDs, weights, spans and breakdown. Masked adds explicitly requested filtered excerpts. Provider sharing has its own controls. Consumers must check the schema major version, status and exit before trusting a score. Ignore additive fields within compatible versions.

| Condition | Target assessment | Local score |
| --- | --- | --- |
| Complete, including limited presentation | complete, with truncation indicator where applicable | Authoritative |
| Input over limit | rejected | Unavailable |
| Rule compilation or configuration error | failed | Unavailable |
| Detector could not finish | incomplete | Unavailable |
| Optional provider unavailable | complete with explicit warning | Authoritative |
| Required provider unavailable | failed operation with provider status | Retain completed local result separately |

Support the planned `--require-llm` mode only with an explicit trusted destination. Cancellation must be distinguishable from a completed low result. Tail remains snapshot-based and emits one JSON record per changed snapshot.

## Compatibility and rollout

During pre-1.0 releases publish migrations alongside each breaking change. At v1, follow semantic versioning for public Rust APIs, keep CLI flags and exit meanings stable within a major version and version JSON, configuration, pack and scoring contracts explicitly. Treat UI layout and human formatting as presentation. Ordinarily retain deprecated interfaces through at least one minor release and remove at a major boundary. Document accelerated security changes with a reason and recovery instructions.

Rehearse upgrade and rollback on Apple Silicon before distribution. Verify packaged rule availability, compiler floors, schema fixtures, CLI/Inspector/browser parity, signature and checksum results, and consumer behavior with both scoring versions. Record a release decision separately from authorization to publish.
