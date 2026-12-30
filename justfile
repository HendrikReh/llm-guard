# Show available recipes without running a build.
default:
    @just --list

fmt:
	cargo fmt

lint:
	cargo lint

test:
	if command -v cargo-nextest >/dev/null 2>&1; then \
		cargo nextest run --workspace --all-features --profile ci --failure-output=final; \
	else \
		cargo test --workspace --all-features; \
	fi

cov:
	cargo cov

audit:
	cargo audit

deny:
	cargo deny


# Resolve both targets from this checkout even if invoked in a subdirectory.
root_target := justfile_directory() / "target"
inspector_target := justfile_directory() / "inspector" / "target"

# Check the workspace and the standalone Inspector.
check-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo check --locked --workspace --all-targets --all-features
    CARGO_TARGET_DIR="{{inspector_target}}" cargo check --locked --manifest-path inspector/Cargo.toml --all-targets

# Deny warnings in both workspaces.
clippy-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    CARGO_TARGET_DIR="{{inspector_target}}" cargo clippy --locked --manifest-path inspector/Cargo.toml --all-targets -- -D warnings

# Include loopback provider mocks. No live credentials are required.
test-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo test --locked --workspace --all-features -- --include-ignored
    CARGO_TARGET_DIR="{{inspector_target}}" cargo test --locked --manifest-path inspector/Cargo.toml

[private]
fmt-check-local:
    cargo fmt --all -- --check
    cargo fmt --manifest-path inspector/Cargo.toml -- --check

# Run the full local verification sequence.
verify-local: fmt-check-local evaluation-local scoring-local check-local clippy-local test-local contracts-local migration-local pilot-local examples-local

# Compare the CLI with versioned JSON fixtures, using a local review mock only.
contracts-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo build --locked -p llm-guard-cli
    uv run --with jsonschema==4.26.0 python -B scripts/check_report_contract.py
    uv run --with jsonschema==4.26.0 python -B scripts/test_gates.py

# Reproduce the pinned release before comparing all public pilot scores.
pilot-local: compatibility-binaries
    python3 -B scripts/check_pilot.py

# Instrument each workspace separately, with the same scope as CI.
coverage-local:
    bash scripts/coverage.sh workspace
    bash scripts/coverage.sh inspector

# Validate the public synthetic labeling pilot without accessing any private corpus.
evaluation-local:
    python3 -B scripts/check_evaluation.py
    python3 -B scripts/test_evaluation.py
    python3 -B scripts/test_metrics.py
    python3 -B scripts/test_corpus.py

# Compare both models using public development data, without any model provider.
scoring-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo build --locked -p llm-guard-core --example compare_scoring
    python3 -B scripts/compare_scoring.py --check

# Verify local arm64 archives and run failure checks without external signing.
package-macos-local:
    #!/usr/bin/env bash
    set -euo pipefail
    unset MACOS_SIGNING_IDENTITY NOTARY_PROFILE
    export CARGO_TARGET_DIR="{{root_target}}"
    bash scripts/package-macos.sh

# Open a temporary Inspector window on an Apple Silicon Mac with a desktop session.
inspector-smoke-local:
    #!/usr/bin/env bash
    set -euo pipefail
    CARGO_TARGET_DIR="{{inspector_target}}" cargo run --locked --manifest-path inspector/Cargo.toml --example native_smoke | grep -Fx 'Native Inspector selection, preview bytes, failure, cancellation and editing passed.'

# Run Cargo benchmark targets in the workspace.
bench-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo bench --locked --workspace --all-features --benches

# Build with the tested floor. Keep artifacts separate from stable.
msrv-local:
    RUSTC="$(rustup which --toolchain 1.95.0 rustc)" CARGO_TARGET_DIR="{{root_target}}/msrv" rustup run 1.95.0 cargo check --locked --workspace --all-targets --all-features
    RUSTC="$(rustup which --toolchain 1.98.0 rustc)" CARGO_TARGET_DIR="{{inspector_target}}/msrv" rustup run 1.98.0 cargo check --locked --manifest-path inspector/Cargo.toml --all-targets

# Refresh RustSec once and check both graphs against the same snapshot.
policy-local:
    bash scripts/check-dependencies.sh

# Stage and check the Pages root, guide portal and Rust API locally.
pages-local: examples-local
    #!/usr/bin/env bash
    set -euo pipefail
    # The wasm target belongs to rustup even when Homebrew Rust comes first.
    cargo_bin="$(rustup which cargo)"
    export PATH="${cargo_bin%/*}:$PATH"
    export CARGO_TARGET_DIR="{{root_target}}"
    bash scripts/build-pages.sh
    node scripts/test-pages.mjs

# Build local library archives and run their examples without uploading.
packages-local:
    CARGO_TARGET_DIR="{{root_target}}" cargo package --locked --offline -p llm-guard-core -p llm-guard-credentials -p llm-guard-providers
    python3 -B scripts/check_packages.py

# Rebuild the generated source reference after intentional flag changes.
refresh-cli-reference:
    CARGO_TARGET_DIR="{{root_target}}" cargo build --locked -p llm-guard-cli
    python3 -B scripts/check_examples.py --refresh

[private]
compatibility-binaries:
    CARGO_TARGET_DIR="{{root_target}}" cargo build --locked -p llm-guard-cli
    bash scripts/build_docs_release.sh

# Exercise old and current report readers and roll back a synthetic pack upgrade.
migration-local: compatibility-binaries
    CARGO_TARGET_DIR="{{root_target}}" cargo build --locked -p llm-guard-core --example convert_pack
    node scripts/test-consumers.mjs
    node scripts/test-migration.mjs

# Execute checked Markdown against the pinned tag and working tree.
examples-local: compatibility-binaries
    python3 -B scripts/check_examples.py
    python3 -B scripts/test_docs.py
