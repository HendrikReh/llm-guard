#!/usr/bin/env bash
# Extract only the reviewed scanner revision. Never run shell code from Markdown.
set -euo pipefail
version=v0.10.0
revision=3031f2420de027cafda7566666ae0c8b53f4a2cb
if [[ "$(git rev-parse "$version^{commit}")" != "$revision" ]]; then
    echo "Missing or unexpected $version source. Check the reviewed tag." >&2
    exit 1
fi
mkdir -p target
release=$(mktemp -d "$PWD/target/docs-release.XXXXXX")
trap 'rm -rf -- "$release"' EXIT
git archive "$revision" | tar -xf - -C "$release"
CARGO_TARGET_DIR="$PWD/target/docs-tag" cargo build --locked --manifest-path "$release/Cargo.toml" -p llm-guard-cli
# Keep the reader from the same verified archive for downstream compatibility tests.
cp "$release/site/app.js" "$PWD/target/docs-tag/app.js"
