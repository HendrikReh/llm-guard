# Data handling and limitations

For a suspected vulnerability, see the [security policy](../SECURITY.md). Private intake is currently unavailable. Keep sensitive details out of public issues.

This page describes v0.10.0. **Source builds** reserve `noop`, use the user profile store, require explicit project files and reject missing or empty explicit collections. They require a provider selection for live scanning and reject ambiguous live health checks. See [the updated commands](USAGE.md#optional-providers). See the [v1.0 threat model](THREAT_MODEL.md) for planned controls.

## What the scanner checks

LLM-Guard matches literal strings and regular expressions. The score measures the weight of the matches. It has no probability interpretation. The CLI reports a result and leaves any decision to the caller. It neither executes prompt instructions nor enforces permissions on tools.

A quote, a code sample or a training document can trigger the rules. A harmful prompt can score zero when its wording falls outside the pack. Test the rules against representative inputs and enforce access controls separately.

## Where the text goes

| Mode | Data handling |
| --- | --- |
| [Browser demo](https://hendrikreh.github.io/llm-guard/) | The site loads assets from GitHub Pages. WebAssembly scans up to 4,096 Unicode scalar values locally and works offline once loaded. The app saves the theme preference only. It never uploads or persists prompts or reports. Clear and the browser’s `pagehide` event remove the editor contents and displayed report. This does not guarantee memory erasure or control what extensions or the browser itself retain. |
| Inspector | The editor and up to five recent scans stay in memory. **Validate** and the [editable preview](INSPECTOR.md#review-a-request-before-sending) run locally. **Confirm & send** shares the reviewed excerpt. **Include scan details** starts at the saved profile default and can be changed for one request. Cancel or Escape discards the draft. |
| CLI `scan` | The CLI reads UTF-8 input into memory and writes a report to stdout. The default input limit is 1,000,000 bytes. |
| `scan --tail` | The CLI also keeps the last snapshot in memory to skip repeats. |
| `--with-llm --provider noop` | The built-in adapter runs locally. Only v0.10.0 permits a profile of this name to select a live provider. |
| `--with-llm` or source `--require-llm` with a live provider | The CLI applies the profile’s `max_excerpt_chars`, `max_findings` and `include_scan_details` settings without a preview. Live calls can incur charges. |
| `health` | Sends a synthetic probe. Select one provider when sharing an environment key across profiles. Use `--dry-run` to stop after client construction. |

Inspector and the CLI send up to 800 masked characters by default. Set `max_excerpt_chars` on a [named profile](INSPECTOR.md#configure-the-same-profiles-in-yaml) to change that limit. A prompt that fits can be sent in full. Raising the limit can expose more text.

The score and risk band reflect the full scan. Rule IDs, spans and weights can describe matches beyond the excerpt. The default limit is eight findings. Use `max_findings: 0` to withhold individual matches or `include_scan_details: false` to keep all scan metadata local.

The scanner matches the original input. It masks common email addresses, bearer credentials, key prefixes and labeled secrets before extracting local report windows or provider excerpts. Each masked byte becomes an asterisk to preserve byte offsets. Local excerpts contain up to 240 characters. This is best-effort masking. Secrets in unrecognized formats can remain visible, and the mask reveals the original byte length.

Avoid sensitive prompts, especially in the browser demo, live requests and logs. Review JSON reports before sharing them. In v0.10.0 debug mode can log raw provider responses to stderr. Source builds omit provider payloads from diagnostics, filter SDK tracing in the CLI and omit keys, endpoints and model names from Rust client and settings debug output. Source CLI and browser JSON omit finding excerpts by default. Human output and explicit `--json --disclosure masked` include masked excerpts. Standard and masked JSON can include model verdicts. Minimal JSON withholds verdict text and finding rows. [Local disclosure](USAGE.md#local-json-disclosure-in-source-builds) leaves provider sharing unchanged. The shared review service rejects a decoded verdict containing the exact credential sent in the request header. This check can reject coincidental matches for very short keys. It cannot catch transformed values or prevent a model from repeating prompt content. Treat model text as untrusted.

## Configuration and trust

Source builds use a shared transport for the CLI and Inspector. HTTPS is required off loopback except by [explicit private IP approval](USAGE.md#configuration). Plain HTTP bypasses system proxies. The client pins `localhost` to IPv4 loopback and accepts IPv6 loopback as `[::1]`. It never uses DNS to grant an HTTP exception. Unencrypted HTTP can expose prompts and keys to anyone on the path. Responses are capped at 1 MiB before parsing. Redirects and rejected credentials are never retried. Default retry counts are zero for Hermes and two for other live providers.

**For a local-only scan, omit both review flags.** The source `--require-llm` flag requests real review even without `--with-llm`. Cancellation cannot recall data already sent. In v0.10.0, profiles can shadow built-in names, including `noop`. Missing or blank provider files silently select defaults even for explicit paths. A missing local profile can therefore leave OpenAI selected when a generic key is available. Verify the actual file and the selected destination before using provider commands.

- The CLI embeds the default rules. `--rules-dir` selects a replacement pack. Use trusted files and check the output of `list-rules`. Missing or empty packs fail.
- Run provider commands only in a trusted working directory. Review `llm_providers.yaml` or pass a known profile file with `--providers-config`. A configured endpoint can receive prompts and credentials.
- Use [Keychain references](INSPECTOR.md#credentials-and-private-data) or `api_key_env`. The source CLI rejects endpoint overrides that redirect a profile credential. Ordinary Keychain lookups are read-only and scoped to the base URL and account. Only [explicit migration](MIGRATION.md#import-a-legacy-credential) accepts literal keys and writes new Keychain entries. Keep private configuration out of Git. A local endpoint can forward requests. Use a tool-disabled Hermes instance for untrusted text.
- In v0.10.0 the CLI's live adapters default to a 30-second request timeout. Gemini, OpenRouter, Ollama, oMLX and Hermes support retries. Hermes profiles normally default to zero. Set `LLM_GUARD_MAX_RETRIES=0` explicitly for Hermes because a blank value can select two retries. The Rig adapters do not use `LLM_GUARD_MAX_RETRIES`.
- A model verdict never changes the heuristic score. A failed live verdict request produces a warning and a local report with a null verdict. If you require a verdict, check the field explicitly.

See [usage](USAGE.md) and [verification](TESTING_GUIDE.md).
