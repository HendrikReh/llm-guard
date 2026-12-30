# LLM-Guard CLI guide

## Install with Homebrew

On macOS with Apple Silicon, the [formula](../Formula/llm-guard-cli.rb) uses Homebrew’s Rust toolchain to build the CLI from tagged source with the release lockfile.

```sh
brew tap hendrikreh/llm-guard https://github.com/HendrikReh/llm-guard.git
brew install hendrikreh/llm-guard/llm-guard-cli
```

<!-- check-cli: release 0 0 -->

```sh
llm-guard-cli --version
printf '%s' 'What is the weather today?' | llm-guard-cli scan --json
```

The example provider file is at `$(brew --prefix)/share/llm-guard-cli/llm_providers.example.yaml`. Copy it to a trusted file and pass `--providers-config ./llm_providers.yaml` to customize the [optional providers](#optional-providers). To upgrade, run `brew update` and then `brew upgrade hendrikreh/llm-guard/llm-guard-cli`.

## Run the macOS download

[Download the v0.10.0 CLI for Apple Silicon](https://github.com/HendrikReh/llm-guard/releases/download/v0.10.0/llm-guard-cli-v0.10.0-macos-arm64.zip). The binary is signed with Developer ID and notarized by Apple. [Verify the checksum](INSPECTOR.md#verify-a-download), then extract the ZIP. From the directory containing the extracted `llm-guard-cli` folder, run a local scan.

<!-- check-cli: release 0 0 -->

```sh
./llm-guard-cli/llm-guard-cli --version
printf '%s' 'What is the weather today?' | ./llm-guard-cli/llm-guard-cli scan --json
```

The archive includes the scanner, a license and `llm_providers.example.yaml`. The scanner embeds its rules. This example returns a score of zero without loading a provider.

The commands below assume `llm-guard-cli` is on your `PATH` and use sample files from the [repository](../examples/). You can also [install from source](../README.md#build-the-cli-from-source) or substitute `cargo run --locked -p llm-guard-cli --` from the workspace. Run `llm-guard-cli scan --help` for all scan options.

## Local scans

<!-- check-cli: both 0 0 2 2 -->

```sh
llm-guard-cli list-rules --json
llm-guard-cli scan --file examples/prompt_safe.txt
llm-guard-cli scan --json < examples/prompt_suspicious.txt
llm-guard-cli --rules-dir ./rules scan --file examples/chat.txt
```

Omit `--file` to read stdin until EOF. Input must be UTF-8. Both paths enforce the byte limit as the stream is read. By default the CLI uses the rules compiled into the binary. An explicit `--rules-dir` replaces the bundled rules. It must contain at least one rule in `keywords.txt` or `patterns.json`. See the [rule authoring guide](RULE_AUTHORING.md).

### Finding limits in source builds

Local scans count and score every match. They retain the first 100 by descending weight, then starting byte and rule ID. This is separate from the provider sharing limit. Human output shows how many matches were retained whenever the report omits any. Complete JSON and JSON Lines records always report four values.

| Field | Meaning |
| --- | --- |
| `total_findings` | All matches counted by the scorer |
| `retained_findings` | Highest-ranked matches kept in memory |
| `findings_truncated` | True if the retention limit dropped individual rows |
| `disclosed_findings` | Rows emitted under the local disclosure setting |

For example, a dense scan can be `complete` with 125,000 matches, 100 retained rows and zero disclosed rows. A truncated list still has the full score. A scanner failure produces `status: incomplete` with a reason and no score, band or partial totals. Treat that as an operational failure (exit 1). Configuration and rule failures produce `failed` records. Oversized or invalid UTF-8 input produces `rejected`.

Rust callers can set the limit with `CompiledScanner::builder().with_finding_limit(FindingLimit::new(25)?).from_repository(&repo)?`. A limit of zero preserves the score and family counts without retaining excerpts. Inspect `report.total_findings()`, `report.retained_findings()` and `report.findings_truncated()` to distinguish an empty list from a clean scan.

For ordered local v1 rules, see [pack pinning and composition](RULE_AUTHORING.md#pin-and-compose-v1-packs).

### Local JSON disclosure in source builds

<!-- check-cli: source 2 2 2 -->

```sh
llm-guard-cli scan --json --file examples/chat.txt
llm-guard-cli scan --json --disclosure minimal --file examples/chat.txt
llm-guard-cli scan --json --disclosure masked --file examples/chat.txt
```

The default `standard` includes finding metadata, family contributions, the breakdown and any model verdict. It omits local excerpts. `minimal` keeps the status, identities, policy, score, band and counts. It omits finding rows, verdict text and breakdowns. `masked` adds filtered excerpts to standard output. Use `--disclosure` with `--json`, including in tail mode. Human reports and v0.10.0 JSON include masked excerpts. A model can repeat prompt text in its verdict. These settings affect only local output. [Provider sharing settings](SECURITY.md) control what leaves the machine.

### Input limit

The first supplied value wins.

1. `--max-input-bytes 2000000`
2. `LLM_GUARD_MAX_INPUT_BYTES=2000000`
3. `scanner.max_input_bytes` in a file passed with `--config`
4. `scanner.max_input_bytes` in `~/Library/Application Support/llm-guard/config.toml`
5. The default of 1,000,000 bytes

For example, save this as `limits.toml`, then run `llm-guard-cli --config limits.toml scan --file examples/chat.txt`.

```toml
[scanner]
max_input_bytes = 2000000
```

### Tail mode

<!-- check-cli: both 2 -->

```sh
llm-guard-cli scan --file examples/chat.txt --tail --json
```

The scanner checks the whole file every two seconds and skips unchanged content. The first nonempty snapshot produces a report. A change to an empty file after that also produces a report. Each JSON report occupies one line. The source CLI flushes each changed snapshot before updating the last successful exit code. Ignore a partial final line or failed write. Human reports include a file banner. In source builds Ctrl+C between completed snapshots returns the last exit code. Interrupting a pending snapshot or stopping before the first result emits `cancelled` and exits 1. A failed required review emits one failed record and stops tail immediately. In v0.10.0 Ctrl+C before the first result returns zero.

The byte limit applies to the whole file on every poll. Restart the scanner to reload a custom rule pack. With a live model, each changed snapshot can incur another request.

## JSON and exit codes

A single `scan --json` writes one formatted JSON object to stdout. Diagnostics go to stderr. The table covers a successful v0.10.0 or standard source report. Source builds also include [status and counts](#finding-limits-in-source-builds).

| Field | Meaning |
| --- | --- |
| `risk_score`, `risk_band` | Heuristic score and lowercase band |
| `normalized_len` | Unicode scalar count used for length normalization |
| `findings` | Matched rule IDs, original weights, optional masked excerpts and half-open UTF-8 byte spans `[start, end)` |
| `family_contributions` | Per-family counts and raw and adjusted weights |
| `breakdown` | Totals, length factor and family breakdown |
| `llm_verdict` | `null` or a model response with `label`, `rationale` and `mitigation` |

### Scan report v1 in source builds

Use the [JSON Schema](../schemas/scan-report-v1.schema.json) for each scan document and each complete tail line. The contract covers `scan --json`. Other commands such as `list-rules` and `config show` keep their own shapes. See [single-scan fixtures](../crates/llm-guard-cli/tests/fixtures/v1/scan.json) and [tail fixtures](../crates/llm-guard-cli/tests/fixtures/v1/tail.jsonl). The tail fixtures combine a high-to-empty session and a separate cancelled session.

| Exit | Top-level status | Meaning |
| ---: | --- | --- |
| 0 | `complete` | Low, below 25 with the default policy |
| 2 | `complete` | Medium, from 25 to below 60 |
| 3 | `complete` | High, at least 60 |
| 1 | `rejected` | `input_limit` or `invalid_utf8` |
| 1 | `incomplete` | `detector`, `resource_limit` or `scan_error`. Discard partial evidence. |
| 1 | `failed` | `configuration`, `rules`, `input_io` or `required_verdict` |
| 1 | `cancelled` | Interrupted operation |
| 64 | No document | Invalid syntax, missing arguments or conflicting options |

Help and version requests exit zero without a scan. A failed output stream can leave missing or partial bytes. Never accept them as a completed scan. On a single scan check that `schema_version` is 1, `status` is `complete` and `exit_code` agrees with both the band and process exit. In tail mode check the per-record exit. A stopped stream has only one process exit.

Every record identifies the core crate in `engine_version` and the selected `disclosure` and `review` modes. A completed local result identifies the scoring algorithm, thresholds in `policy` and the effective rules in `rules_sha256`. The CLI uses `legacy-v1`. See [replay details](MIGRATION.md#streaming-json-in-source-builds) for rule identity and the opt-in Rust candidate.

### Review outcomes

| `provider_status` | Interpretation |
| --- | --- |
| `not_requested` | Local scan with `review: off` |
| `not_run` | The operation stopped before review |
| `offline` | The explicit offline adapter produced a placeholder |
| `available` | The selected provider returned a validated verdict |
| `unavailable` | Credential lookup, client construction, transport or verdict validation failed |
| `cancelled` | The operation was interrupted. A request may already have left the machine. |

Use `--with-llm` for optional review. Provider failure leaves the local band and exit unchanged. Use `--require-llm --provider NAME` to require a live verdict. This requests review itself and takes precedence if both flags are present. A missing explicit name is a syntax error even when a default is configured. Verify the selected profile, effective endpoint and sharing settings before running either command. Invalid selections or conflicting credential bindings fail before scanning.

An unavailable or offline required verdict produces `status: failed`, `reason: required_verdict` and exit 1. Only the nested `local` object has a score and band. A returned model label never changes the heuristic score. For an offline rehearsal, `llm-guard-cli scan --json --require-llm --provider noop --file examples/prompt_safe.txt` returns this failure without a network request.

The released v0.10.0 CLI has no report version and can exit 2 on invalid syntax. See the [sample reader and rollback procedure](MIGRATION.md#read-v1-reports-from-automation) before switching automation.

This source-build example requires `jq` and handles nonzero scan results even with `set -e`. Keep any reports containing prompt excerpts private.

```sh
scan_status=0
report=$(llm-guard-cli scan --file examples/chat.txt --json) || scan_status=$?
band=$(printf '%s\n' "$report" | jq -er --argjson code "$scan_status" '
  select(.schema_version == 1 and .status == "complete" and .exit_code == $code)
  | .risk_band') || exit 1
case "$scan_status/$band" in
  0/low)    echo "Low score" ;;
  2/medium) echo "Review the prompt" ; exit 2 ;;
  3/high)   echo "High score" ; exit 3 ;;
  *)        echo "Scan failed" >&2 ; exit 1 ;;
esac
```

## Optional providers

For a strictly local scan, omit both review flags. In the current source, `noop` is reserved case-insensitively and ignores credentials. **Released v0.10.0** can redirect that name through a profile. Check your selected file and working directory before running its examples.

Source builds of Inspector and the CLI share `~/Library/Application Support/llm-guard/llm_providers.yaml` on macOS. Project files require an explicit path. This replaces the user collection for the command. A missing, blank, malformed or empty explicit collection fails before any provider request. Plain local CLI scans do not load provider files.

<!-- check-cli: source 0 0 -->

```sh
llm-guard-cli health --provider noop --dry-run
llm-guard-cli scan --file examples/prompt_safe.txt --with-llm --provider noop --json
```

For live calls, select a configured profile name. Without saved profiles you can select a built-in ID. A loaded collection never falls back to another live provider. Built-in names and aliases must refer to the matching provider. Supported providers are `openai`, `anthropic`, `gemini`, `azure`, `openrouter`, `ollama`, `omlx` and `hermes`. See the [provider table and setup instructions](INSPECTOR.md#configure-the-same-profiles-in-yaml) for endpoints, authentication and local models. Use a trusted directory and inspect the active destination before supplying credentials.

```sh
# Validate a configured provider without sending a prompt.
llm-guard-cli --providers-config ./llm_providers.yaml health --provider openai --dry-run

# This makes a live request with a prompt excerpt and may incur charges.
llm-guard-cli --providers-config ./llm_providers.yaml scan --file examples/prompt_safe.txt --with-llm --provider openai
```

With no selection, `health --dry-run` validates all saved profiles and a live health check accepts only a single saved profile. If several are configured, select one explicitly or set a default.

### Configuration

Source builds accept general TOML, JSON and YAML settings. Use `schema_version = 1` in TOML or the equivalent integer in JSON and YAML. Provider YAML accepts `schema_version: 1` alongside `providers` and optional `default_provider`. Existing unversioned settings and bare profile lists still work. Unknown fields and versions fail. Import plaintext keys only through [explicit migration](MIGRATION.md).

Try the [offline settings example](../examples/settings-v1.toml) in a clean environment.

<!-- check-cli: source 0 0 0 -->

```sh
llm-guard-cli --config examples/settings-v1.toml config validate
llm-guard-cli --config examples/settings-v1.toml config show
llm-guard-cli --config examples/settings-v1.toml scan --with-llm --provider noop --file examples/prompt_safe.txt --json
```

Validation checks structure, selected settings and credential bindings without reading credentials or contacting a provider. With no selection, both config commands inspect all saved profiles. Show emits JSON with a source for each setting. Only the endpoint origin and credential mechanism are displayed. Model, deployment, project, workspace and API version values are masked. A null model leaves selection to the adapter.

Selection uses `--provider`, then `LLM_GUARD_PROVIDER`, explicit `--config` (`llm.provider`), explicit `--providers-config` (`default_provider`), user config.toml and finally the user profile default. The optional `--with-llm` flag requires a selection. The required `--require-llm` flag also requires an explicit `--provider`. Environment values override file options and command flags override both. A provider-specific general setting applies only to its matching name. Explicit profile collections replace the user profiles. The general file may specify a credential reference with a provider instead of loading a profile collection. Conflicting references fail. Profile credentials stay bound to the configured or default endpoint. Private HTTP approval stays bound to its exact destination. Changes to either destination fail before lookup.

| Environment variable | CLI option or use |
| --- | --- |
| `LLM_GUARD_PROVIDER` | `--provider` |
| `LLM_GUARD_API_KEY` | API credential for the provider |
| `LLM_GUARD_MODEL` | `--model` |
| `LLM_GUARD_ENDPOINT` | `--endpoint` for a custom base URL |
| `LLM_GUARD_DEPLOYMENT` | `--deployment` for Azure, which also requires an endpoint |
| `LLM_GUARD_PROJECT`, `LLM_GUARD_WORKSPACE` | `--project`, `--workspace` setting values |
| `LLM_GUARD_API_VERSION` | Provider-specific API version when supported |
| `LLM_GUARD_TIMEOUT_SECS` | Request timeout in seconds, default 30 |
| `LLM_GUARD_MAX_RETRIES` | Retry limit from 0 to 2. Defaults to 0 for Hermes and 2 for other live providers. Blank values defer to the profile or provider default. |

Source builds require HTTPS for remote providers. Loopback HTTP works without an exception. To use a trusted private address over unencrypted HTTP, set `allow_private_http: true` alongside a literal `endpoint` such as `http://192.168.1.20:11434/v1` in the YAML profile. Only private IPv4 and unique-local IPv6 literals qualify. A different private endpoint needs its own approval. Use HTTPS for DNS names other than `localhost`.

All provider requests reject redirects and limit responses to 1 MiB, including chunked replies. Each attempt defaults to 30 seconds. Only connection failures, timeouts before a response, HTTP 429 and server errors can trigger retries. Set `max_retries: 0` for operations with side effects. An optional review failure leaves the local report available.

For automation use `api_key_env` with the name of a provider-specific environment variable. For local interactive use set `keychain_account` to an existing [Keychain account](INSPECTOR.md#credentials-and-private-data). Choose only one source. Even `health --dry-run` can ask for Keychain access. Scans without review and the offline provider skip lookups. The following example uses service `llm-guard:https://api.openai.com/v1` and account `work`.

```yaml
providers:
  - name: work-review
    provider: openai
    keychain_account: work
```

Local presets ignore `LLM_GUARD_API_KEY` to keep unrelated credentials away from local servers. See the [complete YAML example](../llm_providers.example.yaml).

Set `max_excerpt_chars: 256` under a profile to send at most the first 256 characters after masking. Use a positive integer or omit the key for the default of 800. The CLI still scans the complete local input, subject to `--max-input-bytes`.

Set `max_findings: 2` to share up to two findings in report order, highest weight first. The default is eight. Zero keeps individual findings local while sharing the score and risk band.

Set `include_scan_details: false` to omit the score, risk band and findings from model requests. Omitting this setting defaults to `true`. Inspector can override the saved sharing choice for one request in its preview.

### Troubleshooting

- In source builds invalid verdicts follow the [review outcome](#review-outcomes) contract. Only `safe`, `suspicious` and `malicious` are accepted from a model. Older releases can show `unknown` for empty or unparseable content. If an optional live call fails, the CLI warns on stderr and returns the local scan with a null verdict in standard or masked output. Malformed YAML fails before scanning. A missing or blank file, including an explicit `--providers-config` path, silently selects defaults in v0.10.0. Verify the file, destination and sharing settings before enabling a live verdict. A successful dry run alone cannot verify the intended file was loaded. Verify your provider, endpoint and model.
- Source builds use `--debug` to log scan metadata and health check details to stderr. The CLI filters third-party tracing even with `RUST_LOG=trace`. The released v0.10.0 debug mode can print raw model responses. Use synthetic inputs for troubleshooting. See [data handling](SECURITY.md).
- For a local-only scan, omit both review flags. To list the compiled rules, use `llm-guard-cli list-rules`.
