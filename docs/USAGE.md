# LLM-Guard CLI guide

[Install the CLI](../README.md#quick-start) or substitute `cargo run --locked -p llm-guard-cli --` for `llm-guard-cli` from the workspace. Run `llm-guard-cli scan --help` for all scan options.

## Local scans

```sh
llm-guard-cli list-rules --json
llm-guard-cli scan --file examples/prompt_safe.txt
llm-guard-cli scan --json < examples/prompt_suspicious.txt
llm-guard-cli --rules-dir ./rules scan --file examples/chat.txt
```

Omit `--file` to read stdin until EOF. Input must be UTF-8. Both paths enforce the byte limit as the stream is read. By default the CLI uses the rules compiled into the binary. An explicit `--rules-dir` replaces the bundled rules. It must contain at least one rule in `keywords.txt` or `patterns.json`. See the [rule authoring guide](RULE_AUTHORING.md).

### Input limit

The first supplied value wins.

1. `--max-input-bytes 2000000`
2. `LLM_GUARD_MAX_INPUT_BYTES=2000000`
3. `scanner.max_input_bytes` in a file passed with `--config`
4. The default of 1,000,000 bytes

For example, save this as `limits.toml`, then run `llm-guard-cli --config limits.toml scan --file examples/chat.txt`.

```toml
[scanner]
max_input_bytes = 2000000
```

### Tail mode

```sh
llm-guard-cli scan --file examples/chat.txt --tail --json
```

The scanner checks the whole file every two seconds and skips unchanged content. The first nonempty snapshot produces a report. A change to an empty file after that also produces a report. Each JSON report occupies one line. Human reports include a file banner. Ctrl+C returns the most recent exit code, or zero if no scan ran.

The byte limit applies to the whole file on every poll. Restart the scanner to reload a custom rule pack. With a live model, each changed snapshot can incur another request.

## JSON and exit codes

A single `scan --json` writes one formatted JSON object to stdout. Diagnostics go to stderr. The report includes the following fields.

| Field | Meaning |
| --- | --- |
| `risk_score`, `risk_band` | Heuristic score and lowercase band |
| `normalized_len` | Unicode scalar count used for length normalization |
| `findings` | Matched rule IDs, original weights, excerpts and half-open UTF-8 byte spans `[start, end)` |
| `family_contributions` | Per-family counts and raw and adjusted weights |
| `breakdown` | Totals, length factor and family breakdown |
| `llm_verdict` | `null` or a model response with `label`, `rationale` and `mitigation` |

The default bands are low below 25 (exit 0), medium from 25 to below 60 (exit 2), and high from 60 (exit 3). Runtime errors exit with 1. Invalid arguments can exit with 2 before producing a report.

This shell example requires `jq` and handles nonzero scan results even with `set -e`. Keep any reports containing prompt excerpts private.

```sh
scan_status=0
report=$(llm-guard-cli scan --file examples/chat.txt --json) || scan_status=$?
band=$(printf '%s\n' "$report" | jq -er '.risk_band') || exit 1
case "$scan_status/$band" in
  0/low)    echo "Low score" ;;
  2/medium) echo "Review the prompt" ; exit 2 ;;
  3/high)   echo "High score" ; exit 3 ;;
  *)        echo "Scan failed" >&2 ; exit 1 ;;
esac
```

## Optional providers

Use `noop` to test how your pipeline handles a model verdict without making a network call.

```sh
llm-guard-cli health --provider noop --dry-run
llm-guard-cli scan --file examples/prompt_safe.txt --with-llm --provider noop --json
```

For live calls, select `openai`, `anthropic`, `azure` or `gemini`. Choose a model available to your account. Set `LLM_GUARD_API_KEY` through your environment or secret manager. Only run provider commands from a trusted directory. Inspect the active configuration and endpoint before supplying a key.

```sh
# Validate a configured provider without sending a prompt.
llm-guard-cli health --provider openai --dry-run

# This makes a live request with a prompt excerpt and may incur charges.
llm-guard-cli scan --file examples/prompt_safe.txt --with-llm --provider openai
```

`health` without `--dry-run` makes a live call for each selected provider. Specify `--provider` to check just one. When a shared environment key would be used in a multi-profile live check, the CLI requires a single provider. Otherwise, health checks use configured profiles or the provider environment variable.

### Configuration

For `scan`, explicit provider flags take precedence over `LLM_GUARD_*` variables. An explicit `--config` file fills unset variables from its `llm` section, then the selected provider profile fills remaining defaults. The default provider is OpenAI. `health` reads the profiles directly and corresponding profile values can override environment settings for that check.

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
| `LLM_GUARD_MAX_RETRIES` | Retry limit for the standalone HTTP clients, including Gemini. The CLI’s Rig adapters do not use this setting. |

See the [example YAML](../llm_providers.example.yaml). The CLI reads `llm_providers.yaml` from its working directory for live and simulated provider operations. Use `--providers-config FILE` to select a different file. Legacy `api_key` fields are literal values. The CLI does not expand environment variable names stored in YAML. Leave these fields out and set the key via the environment.

### Troubleshooting

- If the report says `unknown`, the provider returned an empty or unparseable response. If a live call fails, the CLI warns on stderr and returns the local scan with a null verdict. Invalid provider configuration fails before scanning. Verify your provider, endpoint and model.
- `--debug` may log raw model responses to stderr. Use synthetic inputs for troubleshooting. See [data handling](SECURITY.md).
- For a local-only scan, omit `--with-llm`. To list the compiled rules, use `llm-guard-cli list-rules`.
