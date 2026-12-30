#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(date -u +%Y%m%d) -ge 20270331 ]]; then
    echo "Dependency exceptions expired. Review docs/DEPENDENCIES.md." >&2
    exit 1
fi
cargo audit --file Cargo.lock
cargo audit --no-fetch --file inspector/Cargo.lock
for manifest in Cargo.toml inspector/Cargo.toml; do
    cargo deny --locked --manifest-path "$manifest" --target aarch64-apple-darwin \
        check --config deny.toml licenses bans sources
done

tree=$(cargo tree --locked -p llm-guard-core --target aarch64-apple-darwin -e normal --prefix none)
if grep -E '^(llm-guard-(providers|credentials)|tokio|reqwest|rig-core|security-framework|serde_yaml) ' <<<"$tree"; then
    echo "Unexpected native adapter dependency in scanner" >&2
    exit 1
fi
