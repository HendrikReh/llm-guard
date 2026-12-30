# LLM-Guard Inspector

## Install on macOS

The packaged app runs on Apple Silicon. Both installation methods use the same signed and notarized app. Open **LLM-Guard Inspector** in Applications to try the built-in example. Local scans work without a provider or API key. The installed app saves profiles in `~/Library/Application Support/llm-guard/llm_providers.yaml`.

### Install with Homebrew

```sh
brew tap hendrikreh/llm-guard https://github.com/HendrikReh/llm-guard.git
brew install --cask hendrikreh/llm-guard/llm-guard-inspector
```

If you already installed the identical app from the ZIP, add the tap and use this command in place of the install line above. Homebrew checks that the existing app matches before [adopting it](https://docs.brew.sh/Manpage#install-options-formulacask-).

```sh
brew install --cask --adopt hendrikreh/llm-guard/llm-guard-inspector
```

If the copies differ, quit Inspector and move the old app out of Applications before installing the cask. To upgrade a Homebrew installation, run `brew update` and then `brew upgrade --cask hendrikreh/llm-guard/llm-guard-inspector`. The [cask](../Casks/llm-guard-inspector.rb) leaves your provider profiles in place on uninstall.

### Install from the ZIP

1. [Download Inspector v0.10.0 for Apple Silicon](https://github.com/HendrikReh/llm-guard/releases/download/v0.10.0/LLM-Guard-Inspector-v0.10.0-macos-arm64.zip) and [verify the checksum](#verify-a-download).
2. Extract the ZIP and move **LLM-Guard Inspector.app** to **Applications**.

### Verify a download

Before extracting the archive, compare its SHA-256 digest with the corresponding line in [SHA256SUMS](https://github.com/HendrikReh/llm-guard/releases/download/v0.10.0/SHA256SUMS). Run the command from the folder containing the ZIP.

```sh
shasum -a 256 LLM-Guard-Inspector-v0.10.0-macos-arm64.zip
```

For the [CLI](USAGE.md#run-the-macos-download), substitute `llm-guard-cli-v0.10.0-macos-arm64.zip`. If you downloaded both ZIPs and the checksum file into one folder, `shasum -a 256 -c SHA256SUMS` should report `OK` for both archives.

### Run from source

To run the native [GPUI](https://gpui.rs/) app from source, use stable Rust from the repository root. Inspector has a separate Cargo workspace so installing the CLI never builds the desktop toolkit.

```sh
cargo run --locked --manifest-path inspector/Cargo.toml
```

## Inspect and compare

The example opens with three matches and a score of 60. Click a finding to select its exact text. Remove the last line, choose **Scan prompt**, then **Compare**. The score drops by 22.5 points and the comparison shows the removed line. **Inspect** returns to the editable prompt.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../site/inspector-dark.png">
  <img src="../site/inspector-light.png" alt="Inspector highlights three matches in the example prompt and shows how each contributes to the score." width="1000">
</picture>

Each local scan handles up to 4,096 characters. The last five distinct consecutive revisions stay in memory. Edit a revision and rescan to append a new one. **Compare** always uses the preceding scan. **Clear session** discards the editor contents and history. Use the CLI for longer inputs and custom rule packs.

The sun or moon in the toolbar changes the whole app. Inspector follows your OS until you switch and keeps the preference in `llm-guard/theme` in the OS configuration directory. Browser appearance is saved separately.

## Set up a provider

1. Open **Providers**. Choose a preset under **New profile**, or select a saved name to edit it. Use distinct names for different models on the same server.
2. Check the provider ID, model and base URL. Use the model ID your server actually lists. In source builds, enter the account for an existing generic password in **Keychain account**. Clear any preset **API key variable** first. For automation, use just the variable name instead. Leave both blank for a server without authentication.
3. Enter a positive whole number in **Masked excerpt limit**. Inspector masks the prompt first, then takes up to that many characters from the start. Clear the field to restore the default of 800.
4. Set **Max findings** to the number of highest-weight matches you want to share. Use zero for the score and risk band alone. Clear the field to restore eight. The source build shows up to 100 local findings and the full count. The sharing limit is independent of the local score.
5. Turn off **Include scan details by default** to keep the score, risk level and match metadata local. The saved limit still applies if you include details for one request. The offline **Noop** preset hides the sharing controls.
6. Choose **Validate** to check local settings without making a network request. **Save & use** writes the profile and selects it. **Unset default** keeps the saved profiles. **Reload** discards unsaved form edits and reads changes made in a text editor. **Delete** needs a second click.
7. Return to **Inspect** and scan your prompt. Hover over **Local scanner** or **Send masked excerpt** to check the active profile’s limits and sharing default.

![Provider editor with limits of 256 characters and two findings](inspector-providers.png)

## Review a request before sending

Choose **Send masked excerpt** to open a local preview. Check the profile, model, full destination URL and retry limit at the top. Opening the preview, editing and switching tabs make no network requests.

**Include scan details** starts at the saved profile setting. Change it from any tab for this request only. Turning it off immediately removes `score`, `risk_band` and `top_findings` from **Request JSON**. The provider still receives your reviewed excerpt, the model instructions and provider options. The next preview uses the saved default again, even if you confirmed the override.

| Tab | What to check |
| --- | --- |
| **Masked excerpt** | The counter shows the current length and the saved profile limit. A shorter prompt can appear in full. Edit the text for this request only. **Restore** brings back the initial, length-limited excerpt. |
| **Scan details** | The original risk score and band, the number of findings shown out of the full scan, the profile limit and the selected rule IDs, byte ranges and weights. The tab says **Local only** when these are excluded. |
| **Request JSON** | The complete, read-only body updates as you edit the excerpt or toggle scan details. Authentication header values stay hidden. |

In the example below, **Max findings** is set to two. The local scan still has three matches and a score of 60. The request includes only the two highest-weight matches, `CODE_INJECTION` and `PROMPT_LEAK`. A finding can refer to text beyond the excerpt because the scanner scores the whole prompt.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../site/inspector-findings-dark.png">
  <img src="../site/inspector-findings-light.png" alt="Inspector previews two of three findings for an Ollama request. The local score remains 60 out of 100." width="1000">
</picture>

To remove a customer name, replace it with `[customer]` in **Masked excerpt**, then open **Request JSON** to check the replacement. If an edit introduces a recognized secret, choose **Apply masking** or remove the sensitive text before confirming. If the draft exceeds the profile limit before or after masking, Inspector hides the outdated JSON and disables sending until you shorten the text. [Masking can miss secrets](SECURITY.md).

**Cancel** or **Escape** discards your edits. Your original prompt and scan history stay unchanged. To update the findings, edit the main prompt and scan again.

**Confirm & send** sends the exact JSON shown. Retries reuse that body. Inspector rejects a stale preview if the scan or provider changes. The model response leaves the local score unchanged. With **Noop**, choose **Run offline** to keep everything local.

### Stop a review in source builds

- During a Keychain lookup, **Cancel preview** or **Cancel validation** discards the result. macOS may still ask for authorization. Dismiss its prompt separately. No request has been sent.
- After confirmation, **Cancel review** stops waiting for the response and cancels pending retries. A provider may already have received the request. Cancellation cannot recall data or guarantee that remote work stops.
- Editing the prompt, selecting a revision, clearing the session, reloading profiles or changing the active profile also invalidates a pending review. Late results cannot attach to another revision. Selecting a saved profile in the editor alone does not activate it. Choose **Save & use** to switch.
- If the provider is unavailable, the local assessment still applies to the scanned revision. Check the selected profile, credential reference and destination before retrying. An edited prompt needs a new scan.

## Configure the same profiles in YAML

Current source builds share the installed app’s user profile location. To use a different file, select an existing, nonempty YAML collection explicitly. Omit the option on first launch to create a profile in Inspector. The released v0.10.0 CLI uses the working directory by default.

```sh
profiles="$HOME/Library/Application Support/llm-guard/llm_providers.yaml"
cargo run --locked --manifest-path inspector/Cargo.toml -- --providers-config "$profiles"
llm-guard-cli --providers-config "$profiles" health --provider desk --dry-run
```

Set `max_excerpt_chars` to a positive integer under each profile, or omit the key for 800. The limit counts Unicode scalar values in the masked text. The scanner still scores the full prompt. The separate `include_scan_details` setting defaults to `true`.

Set `max_findings` to a nonnegative integer. Omit the key for eight. With scan details enabled, zero sends an empty `top_findings` list alongside the score and band. With scan details disabled, all three fields are omitted.

Here, `desk` shares up to 1,600 characters and 12 findings. `cloud` shares up to 256 characters and keeps scan details local unless you enable them for a request, in which case at most two findings are included. Profiles for the same provider can also have different limits.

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
    max_findings: 12
    include_scan_details: true
  - name: cloud
    provider: openrouter
    model: openai/gpt-4o-mini
    api_key_env: OPENROUTER_API_KEY
    max_excerpt_chars: 256
    max_findings: 2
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
| `noop` | The offline adapter needs no network or key. In development builds the name is reserved case-insensitively. In v0.10.0 verify the actual provider field. |

Ollama, oMLX, Hermes and OpenRouter use Chat Completions. Supply a server root, a versioned base ending in `/v1` or a complete URL ending in `/chat/completions`. Local presets permit keyless requests. Supply a profile-specific key when the server requires authentication.

`timeout_secs` controls the request timeout (default 30). In current source builds, all live providers accept `max_retries` from 0 to 2. The default is 2 except for Hermes, which defaults to 0. Use **Allow HTTP for this private IP** only for an explicitly trusted private address. See [transport limits](USAGE.md#configuration). `project` and `workspace` are retained as legacy configuration values. Current adapters do not send them as routing headers.

## Credentials and private data

Current source builds read existing macOS Keychain generic passwords. The service name is `llm-guard:` followed by the exact provider base URL with trailing slashes removed. Use the provider default when no base is set. For example, an OpenAI profile with the default base and `keychain_account: work` looks up service `llm-guard:https://api.openai.com/v1` and account `work`. Put only the account name in the form. Never paste the credential into a reference field.

- Saving or reloading a reference does not access the item. **Validate** and opening a provider preview can trigger macOS authorization. Source builds run the lookup in the background. The active profile supplies the exact endpoint and account. A successful preview already holds the authenticated request, so confirmation needs no second lookup. Cancelled or denied access and missing items stop the review. No fallback key is tried.
- Use `api_key_env` for a variable available to the app. A Finder launch may have a different environment from a terminal. See [CLI setup](USAGE.md#configuration).
- The released v0.10.0 form and screenshot show a plaintext key field. Source builds reject literal `api_key` values. Use the [local migration command](MIGRATION.md#import-a-legacy-credential) before opening legacy files. Saving normalizes YAML, drops comments and atomically replaces the file. Reload after external edits.

- Use only a trusted configuration file and check the destination. A gateway on localhost may call another provider or run agent tools. Keep agent tools disabled when handling untrusted text. The Inspector cannot enforce server policy.
- Scans run locally and revision history stays in memory. Clear the excerpt and leave **Include scan details** on to share just the scan metadata. If you also turn it off, Inspector disables confirmation until you provide text or include the details again.
