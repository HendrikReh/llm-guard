# LLM-Guard Inspector

Run the native [GPUI](https://gpui.rs/) app from the repository root with stable Rust. It has a separate Cargo workspace so installing the CLI never builds the desktop toolkit. The app has been tested on macOS with Apple Silicon.

```sh
cargo run --locked --manifest-path inspector/Cargo.toml
```

## Inspect and compare

The example opens with three matches and a score of 60. Click a finding to select its exact text. Remove the last line, choose **Scan prompt**, then **Compare**. The score drops by 22.5 points and the comparison shows the removed line. **Inspect** returns to the editable prompt.

![The native editor and its highlighted findings in dark mode](../site/inspector-dark.png)

Each local scan handles up to 4,096 characters. The last five distinct consecutive revisions stay in memory. Edit a revision and rescan to append a new one. **Compare** always uses the preceding scan. **Clear session** discards the editor contents and history. Use the CLI for longer inputs and custom rule packs.

The sun or moon in the toolbar changes the whole app. Inspector follows your OS until you switch and keeps the preference in `llm-guard/theme` in the OS configuration directory. Browser appearance is saved separately.

## Set up a provider

1. Open **Providers**. Choose a preset under **New profile**, or select a saved name to edit it. Use distinct names for different models on the same server.
2. Check the provider ID, model and base URL. Use the model ID your server actually lists. For authentication, enter the **name** of a variable available to the app in **API key variable**, or enter a literal key in **API key**. Leave both blank for a server without authentication.
3. Enter a positive whole number in **Masked excerpt limit**. Inspector masks the prompt first, then takes up to that many characters from the start. Clear the field to restore the default of 800.
4. Turn off **Include scan details by default** to keep the score, risk level and match metadata local. The CLI uses both settings. The offline **Noop** preset hides both controls.
5. Choose **Validate** to check local settings without making a network request. **Save & use** writes the profile and selects it. **Unset default** keeps the saved profiles. **Reload** discards unsaved form edits and reads changes made in a text editor. **Delete** needs a second click.
6. Return to **Inspect** and scan your prompt. Hover over **Local scanner** or **Send masked excerpt** to check the active profile’s limit and sharing default.

![Provider editor with a 256-character masked excerpt limit and scan details turned off](inspector-providers.png)

## Review a request before sending

Choose **Send masked excerpt** to open a local preview. Check the profile, model, full destination URL and retry limit at the top. Opening the preview, editing and switching tabs make no network requests.

**Include scan details** starts at the saved profile setting. Change it from any tab for this request only. Turning it off immediately removes `score`, `risk_band` and `top_findings` from **Request JSON**. The provider still receives your reviewed excerpt, the model instructions and provider options. The next preview uses the saved default again, even if you confirmed the override.

| Tab | What to check |
| --- | --- |
| **Masked excerpt** | The counter shows the current length and the saved profile limit. A shorter prompt can appear in full. Edit the text for this request only. **Restore** brings back the initial, length-limited excerpt. |
| **Scan details** | The original risk score, risk band and up to eight matches with rule IDs, byte ranges and weights. The tab says **Local only** when these are excluded. |
| **Request JSON** | The complete, read-only body updates as you edit the excerpt or toggle scan details. Authentication header values stay hidden. |

For example, replace a customer name with `[customer]`, then open **Request JSON** to check the replacement. If an edit introduces a recognized secret, choose **Apply masking** or remove the sensitive text before confirming. If the draft exceeds the profile limit before or after masking, Inspector hides the outdated JSON and disables sending until you shorten the text. [Masking can miss secrets](SECURITY.md).

**Cancel** or **Escape** discards your edits. Your original prompt and scan history stay unchanged. To update the findings, edit the main prompt and scan again.

**Confirm & send** sends the exact JSON shown. Retries reuse that body. Inspector rejects a stale preview if the scan or provider changes. The model response leaves the local score unchanged. With **Noop**, choose **Run offline** to keep everything local.

## Configure the same profiles in YAML

The CLI and Inspector use `llm_providers.yaml` in their working directory. To use a single file across directories, pass the same absolute path to each command.

```sh
cargo run --locked --manifest-path inspector/Cargo.toml -- --providers-config "$HOME/.config/llm-guard/llm_providers.yaml"
llm-guard-cli --providers-config "$HOME/.config/llm-guard/llm_providers.yaml" health --provider desk --dry-run
```

Set `max_excerpt_chars` to a positive integer under each profile, or omit the key for 800. The limit counts Unicode scalar values in the masked text. The scanner still scores the full prompt. The separate `include_scan_details` setting defaults to `true`.

Here, `desk` allows 1,600 characters and includes the scan metadata. `cloud` allows 256 characters and keeps the metadata local. Two profiles for the same provider can also use different limits.

```yaml
default_provider: desk
providers:
  - name: desk
    provider: ollama
    model: llama3.2
    endpoint: http://127.0.0.1:11434/v1
    timeout_secs: 60
    max_retries: 1
    max_excerpt_chars: 1600
    include_scan_details: true
  - name: cloud
    provider: openrouter
    model: openai/gpt-4o-mini
    api_key_env: OPENROUTER_API_KEY
    max_excerpt_chars: 256
    include_scan_details: false
```

Choose a saved profile by name, for example `llm-guard-cli scan --file examples/prompt_safe.txt --with-llm --provider desk`. The [complete example](../llm_providers.example.yaml) includes every preset. If `provider` is omitted, the profile name doubles as the provider ID. Old YAML lists still load. Names are unique ignoring ASCII case.

| Provider ID | Destination and settings |
| --- | --- |
| `ollama` | [Ollama](https://docs.ollama.com/api/openai-compatibility) at `http://127.0.0.1:11434/v1`. Set an installed model name. |
| `omlx` | [oMLX](https://github.com/jundot/omlx) at `http://127.0.0.1:8000/v1`. The alias `olmx` also works. Set an installed model ID. |
| `hermes` | [Hermes Agent](https://hermesagent.com/docs/user-guide/features/api-server) at `http://127.0.0.1:8642/v1`, model `hermes-agent`. Use a tool-disabled gateway. For hosted [Nous inference](https://portal.nousresearch.com/api-docs), set the base to `https://inference-api.nousresearch.com/v1` and supply your model ID and key. |
| `openrouter` | [OpenRouter](https://openrouter.ai/docs/quickstart) at `https://openrouter.ai/api/v1`. Set a provider/model slug and key. |
| `openai` | OpenAI API base including `/v1`, model and key. |
| `anthropic` | Anthropic root URL, model, key and optional `api_version`. |
| `gemini` | Google Generative Language root URL, model and key. |
| `azure` | Azure OpenAI resource URL, `deployment` or model, key and optional `api_version`. |
| `noop` | No network request or key. Use to exercise the optional review path. |

Ollama, oMLX, Hermes and OpenRouter use Chat Completions. Supply a server root, a versioned base ending in `/v1` or a complete URL ending in `/chat/completions`. Local presets permit keyless requests. Supply a profile-specific key when the server requires authentication.

`timeout_secs` controls the request timeout (default 30). `max_retries` applies to Gemini and the four Chat Completions adapters (default 2, or 0 for Hermes). Rig handles OpenAI, Anthropic and Azure without that option. `project` and `workspace` are retained as legacy configuration values. Current adapters do not send them as routing headers.

## Credentials and private data

- Prefer `api_key_env`. Only the variable name is stored. The app uses that exact variable and ignores generic CLI overrides. See the [CLI precedence rules](USAGE.md#optional-providers).
- A literal `api_key` is masked on screen and **stored as plaintext**. Keep the file private and out of Git. The app writes a private temporary file and replaces the target atomically. Saving normalizes YAML and removes comments. A changed configuration must be reloaded before saving.
- Use only a trusted configuration file and check the destination. A gateway on localhost may call another provider or run agent tools. Keep agent tools disabled when handling untrusted text. The Inspector cannot enforce server policy.
- Scans run locally and revision history stays in memory. Clear the excerpt and leave **Include scan details** on to share just the scan metadata. If you also turn it off, Inspector disables confirmation until you provide text or include the details again.
