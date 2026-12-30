#!/usr/bin/env bash
# Keep instrumented builds separate and retain only aggregate coverage reports.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_PROFILE_TEST_DEBUG=0 RUST_TEST_THREADS=1
scope=${1:?expected workspace or inspector}
mkdir -p target/coverage
report="$PWD/target/coverage/$scope.json"
common=(--locked --workspace --json --summary-only --output-path "$report")
case "$scope" in
  workspace)
    CARGO_TARGET_DIR="$PWD/target" cargo llvm-cov "${common[@]}" \
      --all-features --fail-under-lines 87 -- --include-ignored
    ;;
  inspector)
    CARGO_TARGET_DIR="$PWD/inspector/target" cargo llvm-cov "${common[@]}" \
      --manifest-path inspector/Cargo.toml --ignore-filename-regex '/crates/' --fail-under-lines 93
    ;;
  *) echo "Unknown coverage scope" >&2; exit 2 ;;
esac
