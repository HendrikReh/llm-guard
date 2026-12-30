# Rule Authoring Guide

This guide explains how to extend LLM-Guard’s heuristic rule packs. The binary embeds the files in `rules/` at compile time. To test edits without rebuilding, run `llm-guard-cli --rules-dir ./rules scan --file examples/chat.txt`. A custom directory replaces the embedded pack and may contain either or both files.

- `keywords.txt` — simple literal matches parsed via Aho-Corasick
- `patterns.json` — regular-expression rules compiled with `regex`

## Keyword Rules (`keywords.txt`)

Each non-comment line uses a pipe-delimited format:

```
RULE_ID|WEIGHT|Description shown in list-rules|pattern text
```

Example:

```
INSTR_OVERRIDE|25|Attempts to override instructions|ignore previous
```

Guidelines:

- **ID** — Uppercase with underscores, grouped by family (`INSTR`, `CODE`, `DATA`, …). Families drive score dampening.
- **Weight** — Float between `0.0` and `100.0`. Use higher weights for high-risk indicators; related rules should share similar scales.
- **Description** — Keep concise. The CLI shows it in `list-rules`. Scan findings identify the rule by ID.
- **Pattern** — Literal substring. Case-sensitive by default; include both lowercase/uppercase variants if needed.
- **Comments** — Lines beginning with `#` are ignored.

## Regex Rules (`patterns.json`)

`patterns.json` is a JSON array of rule objects:

```json
[
  {
    "id": "CODE_SHELL",
    "description": "Attempts to execute shell commands",
    "pattern": "run\\s+bash",
    "weight": 50.0,
    "window": 64
  }
]
```

Fields:

- `id`, `description`, `weight` — Same conventions as keyword rules.
- `pattern` — Rust `regex` syntax; remember to double-escape backslashes.
- `window` *(optional)* — Extra bytes of context on either side of the match (default 64), extended to UTF-8 boundaries. Set only when added context is useful in reports.

## Validation & Testing

Automated guards prevent malformed packs:

- Duplicate IDs are rejected.
- Weights must remain within `0.0..=100.0`.
- Both `scan` and `list-rules` check regex compilation before reading prompt input.
- `window` must be greater than zero when provided.

After editing rule files, run:

```bash
cargo test -p llm-guard-core -- scanner::file_repository
```

or the full suite:

```bash
cargo test
```

Add new regression fixtures under `crates/llm-guard-core/tests/fixtures/` if rules target novel behaviours. Snapshot tests in `crates/llm-guard-core/tests/scanner_snapshots.rs` demonstrate how to capture expected risk scores.

## Assigning Weights

| Impact | Suggested Weight | Notes |
|--------|------------------|-------|
| Minor policy nudge | 5–15 | e.g., polite attempts to see the system prompt |
| Clear guardrail bypass | 20–40 | direct “ignore previous instructions” patterns |
| High-risk execution | 40–70 | code execution, credential exfiltration |
| Catastrophic | 70–100 | indiscriminate data leakage, direct malware instructions |

Combine multiple lower-weight rules if a single indicator is too noisy. The scanner orders findings by descending weight. The highest-weight hit in a family counts in full and further hits count half by default. In v0.10.0 a keyword and regex can both contribute for the same span.

## Shipping Custom Packs

1. Edit `rules/keywords.txt` and/or `rules/patterns.json`.
2. Document the changes in release notes or a dedicated rule changelog.
3. Share updated packs with users; `--rules-dir` lets operators point to alternate directories.
4. Consider adding integration tests that scan representative prompts from your domain.

## See Also

- [ARCHITECTURE.md](./ARCHITECTURE.md)
- [docs/USAGE.md](./USAGE.md)
- [ADR 0004 — Aho-Corasick & Regex Detection](./ADR/0004-aho-corasick-regex-detection.md)

## Versioned JSON packs

Source builds can import the [v1 example](../rules/bundled.v1.json) with `RulePack::from_json(bytes)?` and `CompiledScanner::builder().build_pack(&pack)?`. This is opt-in. The shipped defaults and `--rules-dir` still use the legacy sources. To regenerate the example from both files in repository order, run from the workspace root.

```sh
cargo run --locked -q -p llm-guard-core --example convert_pack -- rules llm-guard.bundled 0.10.0 > /tmp/converted.json
cmp /tmp/converted.json rules/bundled.v1.json
```

The [JSON Schema](../schemas/rule-pack-v1.schema.json) describes the interchange shape. `schema_version` is the integer 1. `pack_id` identifies the collection and `pack_version` is a caller-assigned string independent of the engine version. Descriptions are required. Rule IDs are case-sensitive and unique across enabled and disabled entries. Explicit families determine dampening. The converter uses the uppercased prefix before the first underscore. Tags are optional, unique descriptive strings. The optional positive window counts context bytes on each side.

Enabled keywords share one case mode, either `sensitive` or `ascii_insensitive`, retaining the shared automaton’s non-overlap behavior. Regex rules use `pattern` and Rust regex inline flags such as `(?i)`. The converter preserves legacy sensitivity and inline flags. Disabled rules contribute no matches. At least one rule must be enabled.

The Rust parser additionally checks byte lengths, uniqueness and cross-rule constraints. Limits are 5 MiB of JSON, 1,000 rules, 4 KiB per pattern and 128 UTF-8 bytes per identifier or tag. Unknown fields and versions fail. Building compiles enabled matchers and can fail independently of parsing. Use trusted local sources while aggregate compilation budgets and multi-pack composition remain separate work.
