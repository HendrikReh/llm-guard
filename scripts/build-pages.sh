#!/usr/bin/env bash
# Run from the repository root with the wasm32-unknown-unknown target installed.
set -euo pipefail

target_dir="${CARGO_TARGET_DIR:-target}"
version=$(awk '/^name = "wasm-bindgen"$/ {getline; gsub(/"/, "", $3); print $3}' Cargo.lock)
tools="$target_dir/tools"
if [[ "$("$tools/bin/wasm-bindgen" --version 2>/dev/null || true)" != "wasm-bindgen $version" ]]; then
    CARGO_TARGET_DIR="$target_dir/wasm-tools" cargo install --locked --root "$tools" wasm-bindgen-cli --version "=$version"
fi

cargo build --locked --target wasm32-unknown-unknown --profile web -p llm-guard-web
mkdir -p dist
"$tools/bin/wasm-bindgen" --target web --no-typescript --out-dir dist --out-name scanner \
    "$target_dir/wasm32-unknown-unknown/web/llm_guard_web.wasm"
cp site/index.html site/style.css site/app.js site/theme.js site/llm-guard.svg site/inspector-*.png dist/

# Generate references beside the demo. Isolate Zensical from the repository's site/ sources.
CARGO_TARGET_DIR="$PWD/target/api" RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps \
    -p llm-guard-core -p llm-guard-providers -p llm-guard-credentials
python3 -B scripts/build_docs.py
python3 -B scripts/check_portal.py
