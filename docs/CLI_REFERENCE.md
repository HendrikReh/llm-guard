# Source CLI reference

Generated from workspace 0.10.0 with `just refresh-cli-reference`.

## Global options

```text
Scan prompts for signs of prompt injection

Usage: llm-guard-cli [OPTIONS] [COMMAND]

Commands:
  config      Migrate credentials in one explicitly selected local file
  pack-pin    Print the content pin for a local v1 pack (default: embedded v1)
  list-rules  List all loaded rules
  scan        Scan input (stdin or file) and produce a risk report
  health      Execute health checks against configured LLM providers
  help        Print this message or the help of the given subcommand(s)

Options:
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
  -h, --help                     Print help
  -V, --version                  Print version
```

## scan

```text
Scan input (stdin or file) and produce a risk report

Usage: llm-guard-cli scan [OPTIONS]

Options:
      --pack-manifest <PACK_MANIFEST>  Use an ordered, pinned local rule composition
      --rules-dir <DIR>                Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>                  Optional configuration file providing defaults (TOML/YAML/JSON)
      --file <FILE>                    Optional path to a file to scan; omit to read from stdin
      --json                           Emit JSON instead of human-readable output
      --providers-config <FILE>        Select a trusted YAML profile file instead of the user profile store
      --disclosure <DISCLOSURE>        Local JSON details. Only masked includes finding excerpts. Default is standard [possible values: minimal, standard, masked]
      --max-input-bytes <BYTES>        Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                          Enable diagnostic metadata on stderr without provider payloads
      --tail                           Tail the specified file for changes (requires --file)
      --with-llm                       Send a prompt excerpt and finding metadata to an optional LLM provider
      --require-llm                    Request a live verdict from an explicit --provider. Exit 1 if unavailable
      --provider <PROVIDER>            Select a configured profile or provider (e.g. openrouter, ollama, omlx, hermes)
      --model <MODEL>                  Override model identifier for the selected provider
      --endpoint <ENDPOINT>            Override endpoint/base URL for the selected provider
      --deployment <DEPLOYMENT>        Override deployment identifier (Azure) when using rig-backed providers
      --project <PROJECT>              Override project identifier for providers that require it
      --workspace <WORKSPACE>          Override workspace identifier for providers that require it
  -h, --help                           Print help
```

## list-rules

```text
List all loaded rules

Usage: llm-guard-cli list-rules [OPTIONS]

Options:
      --json                     Emit rules as JSON instead of human-readable text
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
  -h, --help                     Print help
```

## pack-pin

```text
Print the content pin for a local v1 pack (default: embedded v1)

Usage: llm-guard-cli pack-pin [OPTIONS]

Options:
      --file <FILE>
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
  -h, --help                     Print help
```

## health

```text
Execute health checks against configured LLM providers

Usage: llm-guard-cli health [OPTIONS]

Options:
      --provider <PROVIDER>      Limit the health check to a single provider name
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --dry-run                  Skip the live LLM call; only validate configuration/build steps
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
  -h, --help                     Print help
```

## config

```text
Migrate credentials in one explicitly selected local file

Usage: llm-guard-cli config [OPTIONS] <COMMAND>

Commands:
  show      Show sanitized effective settings and sources without looking up credentials
  validate  Validate the selected configuration offline
  migrate   Preview by default. Transferring keys or rolling back requires separate consent
  help      Print this message or the help of the given subcommand(s)

Options:
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
  -h, --help                     Print help
```

## config validate

```text
Validate the selected configuration offline

Usage: llm-guard-cli config validate [OPTIONS]

Options:
      --provider <PROVIDER>      Select a configured profile or provider (e.g. openrouter, ollama, omlx, hermes)
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --model <MODEL>            Override model identifier for the selected provider
      --endpoint <ENDPOINT>      Override endpoint/base URL for the selected provider
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --deployment <DEPLOYMENT>  Override deployment identifier (Azure) when using rig-backed providers
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
      --project <PROJECT>        Override project identifier for providers that require it
      --workspace <WORKSPACE>    Override workspace identifier for providers that require it
  -h, --help                     Print help
```

## config show

```text
Show sanitized effective settings and sources without looking up credentials

Usage: llm-guard-cli config show [OPTIONS]

Options:
      --provider <PROVIDER>      Select a configured profile or provider (e.g. openrouter, ollama, omlx, hermes)
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --model <MODEL>            Override model identifier for the selected provider
      --endpoint <ENDPOINT>      Override endpoint/base URL for the selected provider
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --deployment <DEPLOYMENT>  Override deployment identifier (Azure) when using rig-backed providers
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
      --project <PROJECT>        Override project identifier for providers that require it
      --workspace <WORKSPACE>    Override workspace identifier for providers that require it
  -h, --help                     Print help
```

## config migrate

```text
Preview by default. Transferring keys or rolling back requires separate consent

Usage: llm-guard-cli config migrate [OPTIONS]

Options:
      --dry-run
      --rules-dir <DIR>          Replace the bundled rules with keywords.txt and/or patterns.json from DIR
      --apply
      --config <FILE>            Optional configuration file providing defaults (TOML/YAML/JSON)
      --providers-config <FILE>  Select a trusted YAML profile file instead of the user profile store
      --rollback
      --consent
      --max-input-bytes <BYTES>  Maximum number of bytes accepted from stdin/file inputs (defaults to 1_000_000)
      --debug                    Enable diagnostic metadata on stderr without provider payloads
  -h, --help                     Print help
```
