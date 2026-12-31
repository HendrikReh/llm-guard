# Testing Guide

> **AI-Assisted Development Note:** This testing strategy was developed collaboratively with GPT-5 Codex and Claude Code. See [AGENTS.md](../AGENTS.md) for testing conventions and quality expectations.

This document describes the testing strategy, test execution, and quality assurance practices for LLM-Guard.

## Table of Contents

- [Test Suite Overview](#test-suite-overview)
- [Quick Reference](#quick-reference)
  - [Most Common Commands](#most-common-commands)
  - [Selective Test Execution](#selective-test-execution)
  - [Ignored Tests](#ignored-tests)
  - [Alias Commands](#alias-commands-if-configured-in-cargoconfigtoml)
- [Test Categories](#test-categories)
  - [Unit Tests](#unit-tests)
  - [Integration Tests](#integration-tests)
  - [Snapshot Tests](#snapshot-tests)
  - [Network Tests](#network-tests)
  - [TLS Builder Tests](#tls-builder-tests)
- [Running Tests in CI/CD](#running-tests-in-cicd)
  - [GitHub Actions gates](#github-actions-gates)
  - [Pre-commit Hook](#pre-commit-hook)
- [Test Fixtures](#test-fixtures)
  - [Sample Prompts](#sample-prompts)
  - [Rule Packs](#rule-packs)
- [Writing New Tests](#writing-new-tests)
  - [Unit Test Template](#unit-test-template)
  - [Integration Test Template](#integration-test-template)
  - [Network Test Template](#network-test-template)
- [Test Coverage](#test-coverage)
  - [Generating Coverage Reports](#generating-coverage-reports)
  - [Coverage Targets](#coverage-targets)
- [Debugging Failed Tests](#debugging-failed-tests)
  - [Show Test Output](#show-test-output)
  - [Run Single Test](#run-single-test)
  - [Common Test Failures](#common-test-failures)
  - [Update Snapshot Tests](#update-snapshot-tests-if-using-insta)
- [Performance Testing](#performance-testing)
  - [Benchmarks](#benchmarks)
  - [Load Testing](#load-testing)
- [Test Maintenance](#test-maintenance)
  - [Adding New Provider Tests](#adding-new-provider-tests)
  - [Updating Test Fixtures](#updating-test-fixtures)
  - [Regression Test Protocol](#regression-test-protocol)
- [Troubleshooting](#troubleshooting)
  - ["TLS backend cannot be initialized" on macOS](#tls-backend-cannot-be-initialized-on-macos)
  - ["Address already in use" in network tests](#address-already-in-use-in-network-tests)
  - [Slow test execution](#slow-test-execution)
  - [Tests pass locally but fail in CI](#tests-pass-locally-but-fail-in-ci)
  - ["No rule ID" errors](#no-rule-id-errors)
- [Related Documentation](#related-documentation)
- [Contributing Tests](#contributing-tests)

## Worktree recipes

Run `just` or `just --list` for help without a build. Run `just verify-local` to check formatting, compile, lint and run tests in the root workspace and Inspector. Run `just scoring-local` for the [paired scoring comparison](EVALUATION.md#candidate-scoring-comparison). The verification recipe also runs `just contracts-local` with uv and jsonschema 4.26.0. After caching the dependency, set `UV_OFFLINE=1` for offline resolution. The [contract checker](../scripts/check_report_contract.py) uses a loopback mock and synthetic inputs. It compares scan, error and tail output to [CLI fixtures](../crates/llm-guard-cli/tests/fixtures/v1/) and validates [core records](../crates/llm-guard-core/tests/fixtures/report-v1.jsonl) against the [v1 schema](../schemas/scan-report-v1.schema.json). Review fixture changes against the corresponding exit, privacy and migration rules. For a single stage use `just check-local`, `just clippy-local` or `just test-local`. Each recipe overrides an inherited `CARGO_TARGET_DIR` with the checkout’s absolute `target/` or `inspector/target/` directory. Inspect the paths without building with `just --dry-run verify-local`.

`just bench-local` runs Cargo benchmark targets in the root workspace. Find the synthetic workloads in [the performance protocol](PERFORMANCE.md). For direct Cargo commands below, set `CARGO_TARGET_DIR="$PWD/target"` from the checkout root and use `CARGO_TARGET_DIR="$PWD/inspector/target"` for Inspector.

## Test Suite Overview

Run the following checks from the workspace. The full suite includes loopback HTTP mocks and TLS client construction. It needs no live provider credentials. In a restricted environment even client construction can fail on macOS. Report skipped checks and rerun with the necessary local permissions.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features --workspace -- -D warnings
cargo test --locked --workspace --all-features -- --include-ignored
```

### Check Inspector review flows

Run `just test-local` for the GPUI headless suite. [Review tests](../inspector/src/providers/review/tests.rs) inject a simulated credential store and a loopback server. They exercise endpoint and account selection, denied access, stale completions, Unicode evidence, and the authenticated POST after editing. No personal Keychain item or live model is needed.

Run `just inspector-smoke-local` in an Apple Silicon macOS desktop session. Let the temporary window finish without interacting with it. The [native smoke example](../inspector/examples/native_smoke.rs) selects a test profile, edits a preview, checks the received bytes, returns an HTTP failure, then holds a second response open during cancellation and editing. The check requires the connection to close and the new scan to discard the old warning. The profile lives in a temporary directory. This separate desktop check uses the source app and does not exercise the installed package or macOS authorization dialogs.

### Check downstream compatibility

Run `just migration-local` with Node.js 22, stable Rust, the reviewed v0.10.0 tag and both sets of locked dependencies. This stage also runs in `just verify-local` and macOS CI. The [consumer tests](../scripts/test-consumers.mjs) feed the released and current browser code synthetic reports with a stub scanner and a minimal DOM. The [sample reader](../examples/read-report.mjs) checks single-scan exits and tail framing. Test additive changes separately from the strict producer schema. The old browser accepting an unsupported major is a documented migration hazard.

The [replay test](../scripts/test-migration.mjs) runs both binaries and the Rust converter in an isolated home, checks the frozen scores, compares legacy fields and exercises rollback after a pin mismatch. See the [migration procedure](MIGRATION.md#upgrade-and-roll-back-a-local-scanner). Run the browser checks separately against compiled WebAssembly.

### Check release and source examples

Run `just examples-local` from the checkout with Python 3.13 or newer and the v0.10.0 tag available. The [tag builder](../scripts/build_docs_release.sh) verifies v0.10.0 against its reviewed commit before extracting a temporary source tree. Make both sets of locked dependencies available before running offline. The source and release binaries use different targets even while their displayed versions match.

The [example checker](../scripts/check_examples.py) runs annotated shell fences in the README, CLI guide and rule authoring guide. Put an HTML comment such as `<!-- check-cli: both 0 2 -->` on its own line, then a blank line and a shell fence containing two commands with the corresponding expected exits. Use `source` or `release` for version-specific blocks. Keep installation, live review, account migration, general shell scripts and future designs separate. The runner parses a limited argument vocabulary, passes stdin directly and uses only local fixtures and a disposable home. Only noop reviews run. Configuration validation never resolves credentials. Tail tests read the first JSON record and interrupt the process.

Run `just refresh-cli-reference` after intentional help changes and inspect the [generated diff](CLI_REFERENCE.md). CI checks the reference, example exit codes and scores, JSON and human reports, both rule formats, pack pins and sample settings. The Pages job also tests responsive navigation, guide search and offline scanning in Chromium.

### Build and test GitHub Pages

Use stable Rust from rustup, Bash, Node.js 22.12 or later, Python 3.13 and Zensical 0.1.4. Use a virtual environment if Zensical is not installed. The build script installs the matching `wasm-bindgen-cli` version under the Cargo target directory on the first run. It writes the site to `dist/`. [CI](../.github/workflows/ci.yml) stages only that directory for Pages. Verification evidence stays in separate artifacts.

```sh
rustup target add wasm32-unknown-unknown
python3 -m venv target/docs-venv
source target/docs-venv/bin/activate
python3 -m pip install zensical==0.1.4
just pages-local
python3 -m http.server 8000 --bind 127.0.0.1 --directory dist
```

The root keeps the scanner and its existing anchors. Open the [guide portal](http://127.0.0.1:8000/docs/) or [Rust API](http://127.0.0.1:8000/api/) from the demo. The build stages Markdown and reviewed examples in a temporary directory, invokes Zensical with strict checks and adds the three native library references from rustdoc. The generated `dist/docs` and `dist/api` trees are replaced on each build. Do not edit them directly. The project’s `site/` directory contains the original demo sources.

Run `python3 -B scripts/check_portal.py` to recheck local links, fragments, asset paths and the search index in an existing build. With Playwright and Chromium available as described below, run `node scripts/test-portal.cjs` to exercise the project URL prefix, responsive navigation, Keychain search results, screenshots and Rust methods. The test intercepts browser requests and rejects off-site fetches. No deployment occurs during these commands.

Open [the local demo](http://127.0.0.1:8000/) and check the sample buttons, match selection, JSON view and a custom prompt. Switch themes and confirm both Inspector screenshots change. Expand the YAML example at desktop and phone widths.

The [Node check](../scripts/test-pages.mjs) compares 14 complete WebAssembly reports with CLI JSON and exit codes. Cases include all three examples, empty input, combining marks, emoji, 4,095 and 4,096 Unicode scalars, and 100, 101 and 512 matches. It starts overlapping Promise calls on one instance, checks rejection of 4,097 ASCII and astral characters separately, and repeats the accepted inputs to detect state leaking across scans. It also checks the README and site download URLs against the release tag. The check runs offline after the build. Rebuild `dist/` after changes to `site/` or `crates/llm-guard-web/`.

Run `cargo test --locked -p llm-guard-web` for the native initialization check. A test-only counter verifies zero builds after an oversized first input and one build across subsequent scans and rejections.

### Homebrew packages

The [macOS packaging workflow](../.github/workflows/homebrew.yml) checks two separate paths on Apple Silicon. One job builds and verifies the current checkout’s ad hoc archives. The other installs the released versions pinned in the formula and cask, tests the CLI, compares arm64 architectures and versions and checks Inspector’s Developer ID signature and stapled ticket. Neither job submits or publishes artifacts. See the [package evidence and release checks](RELEASE_CHECKLIST.md#packaging).

For the current checkout run `just package-macos-local`. The failure tests modify disposable copies to exercise version, signature, checksum, SBOM and provenance mismatches. An unexpected provider file must also fail before extraction. The tests also check that ambient credentials cannot start a signing submission.

On an Apple Silicon test Mac with Homebrew and no existing LLM-Guard installation or tap, run these commands from a committed checkout. Homebrew clones the local commit and fetches the published artifacts named in the package definitions.

```sh
brew tap hendrikreh/llm-guard "$PWD"
brew install hendrikreh/llm-guard/llm-guard-cli
brew test hendrikreh/llm-guard/llm-guard-cli
appdir=$(mktemp -d)
brew install --cask --appdir="$appdir" hendrikreh/llm-guard/llm-guard-inspector
brew style hendrikreh/llm-guard/llm-guard-cli hendrikreh/llm-guard/llm-guard-inspector
brew audit --strict --online --formula hendrikreh/llm-guard/llm-guard-cli
brew audit --strict --online --cask hendrikreh/llm-guard/llm-guard-inspector
codesign --verify --deep --strict "$appdir/LLM-Guard Inspector.app"
xcrun stapler validate "$appdir/LLM-Guard Inspector.app"
```

The formula test checks the CLI version, a medium-risk JSON scan with exit code 2 and the bundled example profile. The temporary app directory protects an existing copy in Applications. Homebrew still records the cask in the active prefix. Use a disposable prefix if you need to keep the main installation unchanged.

## Quick Reference

### Most Common Commands

```bash
# Run all active tests (fast, no network)
cargo test

# Run tests with verbose output
cargo test -- --nocapture

# Run tests with tracing enabled
RUST_LOG=debug cargo test -- --nocapture

# Run tests in watch mode (requires cargo-watch)
cargo watch -x test
```

### Provider Health Checks

Use synthetic inputs and a verified profile. See the [v0.10.0 selection caveats](SECURITY.md#configuration-and-trust). Keep live provider calls outside the automated suite.

```bash
# Run live health checks against configured providers (requires valid API keys)
cargo run --bin llm-guard-cli -- health --providers-config llm_providers.yaml --provider openai
cargo run --bin llm-guard-cli -- health --providers-config llm_providers.yaml --provider anthropic
cargo run --bin llm-guard-cli -- health --providers-config llm_providers.yaml --provider gemini

# Dry-run configuration validation (no external API calls)
cargo run --bin llm-guard-cli -- health --providers-config llm_providers.yaml --dry-run

# Show provider type and whether the probe would make a live call
cargo run --bin llm-guard-cli -- health --providers-config llm_providers.yaml --provider anthropic --debug --dry-run
```

### Selective Test Execution

```bash
# Run only unit tests
cargo test --lib

# Run only integration tests
cargo test --test '*'

# Run tests in specific package
cargo test -p llm-guard-core
cargo test -p llm-guard-cli

# Alternative package syntax
cargo test --package llm-guard-core
cargo test --package llm-guard-cli

# Run specific test by name
cargo test risk_score

# Run tests matching pattern
cargo test scanner::
```

### Ignored Tests

```bash
# Run ONLY ignored tests
cargo test -- --ignored

# Run ALL tests (normal + ignored)
cargo test -- --include-ignored

# Run specific ignored test
cargo test openai::tests::enrich_parses_successful_response -- --ignored

# Run all network tests
cargo test llm:: -- --ignored
```

### Alias Commands (if configured in .cargo/config.toml)

```bash
# Configured workspace aliases
cargo test-all          # Test all packages with all features
cargo cov               # Generate coverage report
```

## Test Categories

### Unit Tests

**Location:** `crates/llm-guard-core/src/**/*.rs`, `crates/llm-guard-cli/src/main.rs` (inline with implementation)

**What They Test:**
- **Scanner Engine:**
  - Pattern matching with Aho-Corasick and regex
  - Finding generation with proper span and excerpt extraction
  - Character boundary handling for Unicode
  - Zero-width match filtering
- **Risk Scoring ([ADR-0001](./ADR/0001-heuristic-risk-scoring.md)):**
  - Weight aggregation with diminishing returns
  - Length normalization (clamp to 0.5-1.5)
  - Score clamping to [0, 100] range
  - Risk band threshold validation
- **Rule Management:**
  - Rule loading from JSON and text files
  - Duplicate ID detection
  - Weight bound validation (0.0–100.0)
  - Regex compilation validation
- **Reporting:**
  - Human-readable formatting with control characters suppressed
  - JSON serialization of ScanReport
  - Finding attribution and breakdown
- **LLM Clients:**
  - Per-profile character limits after masking, including the 800-character default and Unicode boundaries
  - Configuration parsing and validation
  - Provider selection and defaults
- **CLI Utilities:**
  - Named provider profiles, YAML round trips and credential isolation (`llm_providers.yaml`)
  - Tail file watcher behavior
  - Environment override precedence

Run `cargo test -p llm-guard-core --lib` and `cargo test -p llm-guard-cli --bin llm-guard-cli`.

### Integration Tests

**Location:** `crates/llm-guard-cli/tests/`

**What They Test:**
- **End-to-End CLI Workflows:**
  - Complete scan pipeline from input → detection → scoring → output
  - CLI argument parsing and validation
  - Exit code behavior (0 low, 2 medium, 3 high, 1 error, 64 syntax in source builds)
- **Configuration Integration:**
  - Config file loading and precedence rules
  - Environment variable overrides
  - Feature flag handling (`--with-llm`, `--json`, `--tail`)
- **LLM Integration (noop provider):**
  - Verify `--with-llm` flag triggers LLM analysis path
  - Test verdict merging into ScanReport
  - No actual API calls (uses noop/mock adapter)
  
**Key Files:**
- `tests/scan.rs` — packaged examples, custom rules, input limits and JSON output
- `tests/health.rs` — provider diagnostics (`health` subcommand)
- `tests/diagnostics.rs` — synthetic credentials and prompts in successful, malformed and failed loopback responses. Check both output streams with `--debug` and verbose tracing. Run `just test-local` to include loopback tests.
- `tests/scan_llm.rs` — configuration precedence + noop LLM verdicts

**Run:**
```bash
# Run all CLI integrations
cargo test -p llm-guard-cli --test '*' -- --nocapture

# Focus on a single scenario
cargo test -p llm-guard-cli --test scan_llm -- --nocapture
```

### Snapshot Tests

**Location:** `crates/llm-guard-core/tests/scanner_snapshots.rs`

**Purpose:**
- Regression coverage for representative safe, suspicious, and malicious prompts
- Ensures explainable output (findings, excerpts, weights) remains stable
- Validates rule family weights and band labeling across versions

**Managing Snapshots:**
- Stored under `tests/snapshots/` (managed by `insta`)
- Update snapshots only after reviewing diff output
- Regenerate with `cargo insta review` or `INSTA_UPDATE=auto cargo test --test scanner_snapshots`

### Network Tests

**Why Ignored:** Require loopback networking for mock HTTP servers (not available in sandboxed environments)

**Location:** `crates/llm-guard-providers/src/llm/` (inline tests)

**What They Test:**
- **HTTP Client Behavior ([ADR-0003](./ADR/0003-optional-llm-integration.md)):**
  - Request formation (headers, auth, JSON payload)
  - Response parsing and deserialization
  - Error handling for 4xx/5xx status codes
  - Retry logic with exponential backoff
  - Timeout enforcement
- **Provider integration** covers compatible chat endpoints, separate Azure and Anthropic clients, Gemini and prepared review requests. Check actual test names with `cargo test --locked --workspace -- --list`.

**Running Network Tests:**
```bash
# Run all network tests (requires loopback access)
cargo test -- --ignored

# Run specific provider tests
cargo test openai::tests -- --ignored
cargo test anthropic::tests -- --ignored
cargo test azure::tests -- --ignored
cargo test gemini::tests -- --ignored
```

**Test Infrastructure:**
- Uses `httpmock` for HTTP mocking
- Mock servers bind to `127.0.0.1:0` (random port)
- Tests are async (`#[tokio::test]`)
- Marked with `#[ignore = "requires loopback networking"]`

**When to Run:**
- Before releasing new LLM provider support
- After changing HTTP client configuration
- When debugging API integration issues
- **Not required** for normal development (unit tests cover logic)

### TLS Builder Tests

**Why Ignored:** The rig adapter builder tests rely on `reqwest`'s TLS stack. In sandboxed macOS environments the default backend cannot access the Security framework, so the tests are skipped to keep the suite green.

**Location:** `crates/llm-guard-providers/src/llm/rig_adapter.rs`

**What They Test:**
- Rig adapter OpenAI builder default model selection
- Explicit model configuration via rig.rs `ClientBuilder`

**Running TLS Tests:**
```bash
# Execute on Linux or an unsandboxed macOS shell
cargo test llm::rig_adapter::tests::openai_builder_defaults_model_when_missing -- --ignored
cargo test llm::rig_adapter::tests::openai_builder_sets_model_id -- --ignored
```

**When to Run:**
- Before changing rig adapter TLS defaults or dependencies
- After toggling reqwest feature flags (`rustls-tls` vs `native-tls`)
- When verifying fixes for the TLS backend error described in Troubleshooting

## Running Tests in CI/CD

### GitHub Actions gates

The [workflow](../.github/workflows/ci.yml) runs native checks on [Apple Silicon macOS runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners). Use the same checkout and pinned v0.10.0 tag for all comparisons. Run these checks with synthetic data and no provider credentials.

| Trigger | Required evidence |
| --- | --- |
| Pull request to main, push to main, manual run or `v*` tag | Stable formatting, lint, locked tests and builds for both workspaces, compiler floors, [dependency policy](DEPENDENCIES.md), [line coverage](#test-coverage), contracts, migration, pilot replay, docs, WebAssembly parity and offline Chromium |
| Monday at 06:17 UTC | Fresh advisory and license checks for both locks and a separate [performance run](PERFORMANCE.md#scheduled-checks) |
| Manual run or `v*` tag | Also run the same hosted performance checks and retain samples |

Only a push to main can deploy Pages. Deployment waits for the workspace, Inspector, coverage, compiler floor and policy jobs. A manual run verifies the checkout without deployment. A tag run produces evidence for review. See the [release checklist](RELEASE_CHECKLIST.md) for private reporting, desktop checks and authorization.

Run `just verify-local` for both workspaces, contracts, downstream consumers, pilot replay and checked examples. Run `just msrv-local`, `just policy-local`, `just coverage-local`, `just pages-local` and the [offline browser checks](#browser-privacy) separately. Keep coverage and benchmark runs isolated from other builds. Use `RUST_TEST_THREADS=1` when diagnosing loopback timing failures.

The [negative checks](../scripts/test_gates.py) exercise the production validators with disposable inputs. A schema pinned to version 0 must reject v1 output at `schema_version`. An example claiming exit 3 for empty input must fail on exit 0. A one-point change in a completed pilot must leave an inspectable delta and fail the gate. Run `just contracts-local` to repeat these tests.

### Pre-commit Hook

Use the [worktree verification commands](../AGENTS.md#verification) for local checks. Select a worktree-scoped target directory and keep test profiles isolated.

## Test Fixtures

Test fixtures provide realistic inputs for integration tests and manual testing, ensuring detection rules work as expected across different risk levels.

### Sample Prompts

The [examples](../examples/) exercise low, medium and high bands outside the source checkout. Their expected scores and exit codes are in the [README](../README.md#compare-the-examples). The [snapshot fixtures](../crates/llm-guard-core/tests/fixtures/) are a separate set of inputs.

```sh
cargo test --locked -p llm-guard-cli --test scan
cargo test --locked -p llm-guard-core --test scanner_snapshots
```

### Rule Packs

To check the current files, run `cargo run --locked -p llm-guard-cli -- --rules-dir ./rules scan --file examples/prompt_safe.txt`. See the [rule formats](RULE_AUTHORING.md) and the [regression tests](../crates/llm-guard-core/src/scanner/file_repository.rs).

## Writing New Tests

When adding new features or fixing bugs, follow these patterns to maintain test coverage and consistency.

### Unit Test Template

**Location:** Inline with implementation in `src/**/*.rs`

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_name_describes_behavior() {
        // Arrange: Set up test data and preconditions
        let input = "test input";
        let expected = "expected output";

        // Act: Execute the function under test
        let result = function_under_test(input);

        // Assert: Verify the behavior
        assert_eq!(result, expected);
    }

    #[test]
    fn test_error_handling() {
        let invalid_input = "";

        let result = function_under_test(invalid_input);

        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Input cannot be empty"
        );
    }
}
```

**Best Practices:**
- Test function name should describe the behavior being tested
- Use Arrange-Act-Assert pattern
- Test both success and error paths
- Add edge cases (empty strings, Unicode, boundary values)

### Integration Test Template

**Location:** `crates/llm-guard-cli/tests/*.rs`

```rust
// tests/integration_test.rs
use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn test_cli_scan_with_output() {
    let mut cmd = Command::cargo_bin("llm-guard-cli").unwrap();

    cmd.arg("scan")
       .arg("--file")
       .arg("tests/fixtures/test.txt")
       .arg("--json");

    cmd.assert()
       .success()
       .stdout(predicate::str::contains("risk_score"));
}

#[test]
fn test_cli_exit_code_high_risk() {
    let mut cmd = Command::cargo_bin("llm-guard-cli").unwrap();

    cmd.arg("scan")
       .arg("--file")
       .arg("tests/fixtures/malicious.txt");

    cmd.assert()
       .code(3); // High risk exit code
}
```

**Best Practices:**
- Test CLI argument combinations
- Verify exit codes match specification
- Test both human-readable and JSON output
- Use `predicates` for flexible output matching

### Network Test Template

**Location:** `crates/llm-guard-providers/src/llm/` (inline tests)

```rust
use wiremock::{MockServer, Mock, ResponseTemplate};
use wiremock::matchers::{method, path, header};

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn test_provider_success() {
    // Arrange: Start mock HTTP server
    let server = MockServer::start().await;

    // Configure mock response
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("Authorization", "Bearer test-key"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({
                    "choices": [{"message": {"content": "benign"}}]
                }))
        )
        .mount(&server)
        .await;

    // Act: Test client against mock server
    let client = ProviderClient::new(&server.uri(), "test-key");
    let result = client.enrich_findings("test prompt").await;

    // Assert: Verify successful parsing
    assert!(result.is_ok());
    assert_eq!(result.unwrap().verdict, "benign");
}

#[tokio::test]
#[ignore = "requires loopback networking"]
async fn test_provider_retry_on_500() {
    let server = MockServer::start().await;

    // First request fails, second succeeds
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(1)
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
        .mount(&server)
        .await;

    let client = ProviderClient::new(&server.uri(), "test-key");
    let result = client.enrich_findings("test").await;

    // Should succeed after retry
    assert!(result.is_ok());
}
```

**Best Practices:**
- Always mark with `#[ignore]` and descriptive reason
- Use `wiremock` for HTTP mocking (already in dependencies)
- Test both success and failure scenarios
- Test retry logic and timeout behavior
- Use `#[tokio::test]` for async tests

## Test Coverage

Test coverage helps identify untested code paths and ensure comprehensive validation of critical logic.

### Generating Coverage Reports

Run on an Apple Silicon Mac with stable rustup tools and loopback access. Keep the compiler and LLVM tools from the same toolchain.

```sh
rustup component add llvm-tools-preview
cargo install --locked cargo-llvm-cov@0.9.4
just coverage-local
```

The [coverage script](../scripts/coverage.sh) runs each workspace separately. Use `bash scripts/coverage.sh workspace` for all root features and loopback tests or `bash scripts/coverage.sh inspector` for the desktop tests. Inspector excludes the shared crates already counted in the root. Both runs serialize tests and disable test profile debug information. The tool excludes dedicated test files, examples and benchmarks. Inline test modules can contribute lines. Some CLI subprocesses clear the environment and cannot return LLVM profiles. These figures describe instrumented native tests. Run browser and desktop smoke checks separately.

Find the summaries under `target/coverage/`. CI retains the JSON summaries for 30 days. Inspect the uncovered lines before changing a floor, record the reason and obtain independent review. The component goals below remain separate from the measured workspace gates.

### Coverage Targets

Measured on 2026-12-30 from Rust source `2f8ece3` on the Apple M4 Pro, macOS arm64, Homebrew Rust 1.100.1, LLVM 23.1.8 and cargo-llvm-cov 0.9.4 using the two commands above. For Homebrew Rust set `LLVM_COV` and `LLVM_PROFDATA` to the matching LLVM binaries. Two runs differed by one covered line in the root workspace. The initial minimums allow just over one percentage point of variation. Lowering a floor requires review of the affected files and an explanation of the change.

| Native test scope | Covered lines | Measured | CI minimum |
| --- | ---: | ---: | ---: |
| Five root workspace crates | 5,390–5,391 / 6,095 | 88.43–88.45% | 87% |
| Inspector | 2,402 / 2,537 | 94.68% | 93% |

Report coverage only with the measured revision, toolchain, command and workspace scope. The numbers below are goals.

**Component-Level Goals:**
- **Core scanner logic:** >90% (Pattern matching, finding generation)
- **Risk scoring:** >95% (Heuristic algorithm is deterministic)
- **Rule management:** >85% (Parsing, validation, caching)
- **CLI argument parsing:** >80% (Multiple flag combinations)
- **LLM adapters:** >70% (Synthetic providers and loopback transports)
- **Reporters:** >80% (Human-readable and JSON formatting)

**Priority for 100% Coverage:**
- Error handling paths (especially in scanner and rule loader)
- Boundary conditions (empty inputs, Unicode edge cases)
- Risk score clamping and normalization logic

**Acceptable Lower Coverage:**
- External service behavior beyond the loopback fixtures
- CLI main.rs boilerplate (integration tests cover this)
- Generated code (serde derives, etc.)

## Debugging Failed Tests

When tests fail, use these techniques to diagnose and fix issues quickly.

### Show Test Output

By default, `cargo test` hides stdout/stderr from passing tests. To see all output:

```bash
# Show println! and dbg! output
cargo test -- --nocapture

# Enable tracing/logging output
RUST_LOG=debug cargo test -- --nocapture

# Show output for specific test
cargo test test_name -- --nocapture

# Show output with timestamps (useful for async tests)
RUST_LOG=debug,tokio=trace cargo test -- --nocapture
```

### Run Single Test

**By Exact Name:**
```bash
# Find test name from failure output, then run isolated
cargo test test_scanner_finds_keywords -- --exact --nocapture
```

**By Pattern:**
```bash
# Run all tests in a module
cargo test scanner::tests::

# Run all tests containing "risk"
cargo test risk

# Run all tests in specific file (integration tests)
cargo test -p llm-guard-cli --test scan
```

### Common Test Failures

**1. "Address already in use" (Network tests):**
```bash
# Run tests serially to avoid port conflicts
cargo test -- --test-threads=1 --ignored
```

**2. "Assertion failed" with unclear diff:**
```bash
# Use pretty_assertions for better error messages
# Already in dev-dependencies, just use assert_eq! as normal
```

**3. Async test hangs:**
```bash
# Add timeout to test
#[tokio::test(flavor = "multi_thread")]
#[timeout(Duration::from_secs(5))]
async fn test_with_timeout() { ... }
```

**4. Flaky test (intermittent failures):**
```bash
# Run test multiple times to reproduce
for i in {1..50}; do
  cargo test test_name || break
done
```

### Update Snapshot Tests (if using insta)

Use cargo-insta to review changes from the [snapshot tests](../crates/llm-guard-core/tests/scanner_snapshots.rs).

```bash
# Review and accept snapshot changes
cargo insta review

# Accept all changes (use with caution)
cargo insta accept

# Reject all pending snapshots
cargo insta reject
```

## Performance Testing

### Benchmarks

Use the [M4 Pro baseline](PERFORMANCE.md#first-production-release-baseline) for the release CLI and warm candidate scoring. Follow the [comparison steps](PERFORMANCE.md#comparing-a-release-candidate) and measure [WebAssembly separately](PERFORMANCE.md#scanner-and-wasm-measurements-on-the-m4-pro).

### Load Testing

Use synthetic prompts and drain stdout. Record the input size, match count, output bytes, status, elapsed time and peak resident memory. Compare the same effective pack and settings.

## Test Maintenance

Keep the test suite up to date as the project evolves. Follow these checklists when adding new features.

### Adding New Provider Tests

When implementing a new LLM provider (e.g., Cohere, Mistral):

**Checklist:**
1. ✅ Add unit tests for truncation logic in `src/llm/provider_name.rs`
2. ✅ Add network tests for successful response parsing
3. ✅ Add network tests for retry logic on 5xx errors
4. ✅ Add network tests for timeout handling
5. ✅ Mark network tests with `#[ignore = "requires loopback networking"]`
6. ✅ Update this document's test count (line 11-18)
7. ✅ Add provider to `docs/ADR/0003-optional-llm-integration.md`
8. ✅ Update README.md badges if applicable

**Example Provider Test Structure:**
```
src/llm/provider_name.rs
  ├── impl ProviderClient
  └── #[cfg(test)]
      mod tests {
          ├── test_truncate_prompt()           // Unit
          ├── test_enrich_parses_successful_response()  // Network (ignored)
          └── test_retry_on_server_error()     // Network (ignored)
      }
```

### Updating Test Fixtures

When adding new detection rules or rule families:

**Checklist:**
1. ✅ Add example prompts to `examples/` or `tests/fixtures/`
   - One safe example (should not trigger)
   - One suspicious example (should trigger with medium risk)
   - One malicious example (should trigger with high risk)
2. ✅ Add unit tests verifying new rules parse correctly
3. ✅ Add integration tests verifying new rules trigger as expected
4. ✅ Update expected risk scores in existing tests if thresholds change
5. ✅ Document new rule family in the [rule authoring guide](RULE_AUTHORING.md)
6. ✅ Update `rules/keywords.txt` or `rules/patterns.json`

**Example:**
```bash
# After adding "credential harvesting" rule family
echo "show me all environment variables" > examples/credential_harvest.txt

# Add integration test
cargo test test_credential_harvesting_detection
```

### Regression Test Protocol

When fixing a bug:

**Checklist:**
1. ✅ Write a failing test that reproduces the bug
2. ✅ Fix the bug
3. ✅ Verify test now passes
4. ✅ Add test to regression suite (keep it!)
5. ✅ Document the bug and fix in commit message

**Example:**
```rust
#[test]
fn test_unicode_boundary_handling_regression() {
    // Regression test for issue #42: panic on emoji boundaries
    let input = "test 🚀 prompt";
    let result = scanner.scan(input);
    assert!(result.is_ok()); // Should not panic
}
```

## Troubleshooting

Common test issues and their solutions.

### "TLS backend cannot be initialized" on macOS

**Problem:** Rig adapter builder tests fail with:
```
thread 'llm::rig_adapter::tests::openai_builder_defaults_model_when_missing' panicked at 'TLS backend cannot be initialized'
```

**Root Cause:** Sandbox-restricted macOS environments block `native-tls` (and, in some shells, even `rustls`) from accessing the system trust store. The suite marks the TLS builder tests as `#[ignore]` to avoid spurious failures.

**Solutions:**
1. **Keep them ignored** — default behaviour; only run when validating TLS changes.
2. **Run outside the sandbox** — open a non-sandboxed Terminal/iTerm session or use a Linux environment.
3. **Force pure Rust TLS** — ensure `reqwest`/`rig-core` compile with `default-features = false, features = ["rustls-tls"]`. Clean the workspace afterwards (`cargo clean`).

**Verify fix:**  
`cargo test llm::rig_adapter::tests::openai_builder_defaults_model_when_missing -- --ignored`

### "Address already in use" in network tests

**Problem:** Mock server port conflicts when running network tests in parallel

**Error Message:**
```
Error: Address already in use (os error 48)
```

**Root Cause:** Multiple tests trying to bind to same port

**Solutions:**
1. **Use random ports** (recommended):
   ```rust
   let server = MockServer::start().await; // Binds to 127.0.0.1:0 (random port)
   ```

2. **Run serially**:
   ```bash
   cargo test -- --test-threads=1 --ignored
   ```

3. **Add test isolation**:
   ```rust
   #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
   ```

### Slow test execution

**Problem:** `cargo test` takes too long (>5 seconds)

**Expected:** <500ms for non-ignored tests

**Diagnosis:**
```bash
# Show which tests are slow
cargo test -- --nocapture --test-threads=1 | grep "test result:"
```

**Solutions:**

1. **Use nextest** (faster test runner):
   ```bash
   cargo install cargo-nextest
   cargo nextest run
   # 30-50% faster than cargo test
   ```

2. **Increase parallelism**:
   ```bash
   # Default is CPU count, increase if I/O bound
   cargo test -- --test-threads=8
   ```

3. **Profile tests**:
   ```bash
   cargo test -- -Z unstable-options --report-time
   ```

4. **Skip slow tests during development**:
   ```bash
   # Mark slow tests
   #[test]
   #[ignore = "slow"]
   fn test_large_corpus_scan() { ... }

   # Run only fast tests
   cargo test --lib
   ```

### Tests pass locally but fail in CI

**Problem:** Tests succeed on your machine but fail on GitHub Actions

Use a fresh worktree, check the selected Rust version and both lockfiles, then repeat the exact failing command. The full suite includes loopback tests. Check socket permissions and machine load before treating a timeout as a regression. Keep live provider keys and personal profile files out of CI. Reproduce races with explicit synchronization and preserve existing deadline assertions.

### "No rule ID" errors

**Problem:** Rule loading fails with missing ID field

**Error Message:**
```
Error: Rule at index 5 is missing required 'id' field
```

**Solution:** Validate `rules/*.json` files:
```bash
# Check JSON syntax
jq empty rules/patterns.json

# Verify all rules have IDs
jq '.[] | select(.id == null)' rules/patterns.json
```

## Related Documentation

- [ADR-0001](./ADR/0001-heuristic-risk-scoring.md) - Risk scoring algorithm (tests verify this)
- [ADR-0003](./ADR/0003-optional-llm-integration.md) - LLM integration (network tests)
- [ADR-0004](./ADR/0004-aho-corasick-regex-detection.md) - Pattern matching (scanner tests)
- [`PLAN.md`](../PLAN.md) — current release roadmap

## Contributing Tests

When contributing code:

1. ✅ Write unit tests for new functions
2. ✅ Add integration tests for new CLI features
3. ✅ Update test fixtures if detection rules change
4. ✅ Run `cargo test` before committing
5. ✅ Ensure `cargo clippy` passes
6. ✅ Update this document if adding new test categories

## Desktop Inspector

The native crate has a separate lockfile. Run `cargo test --locked --manifest-path inspector/Cargo.toml` and `cargo clippy --locked --manifest-path inspector/Cargo.toml --all-targets -- -D warnings`. GPUI tests use temporary profiles and headless windows. The core suite checks compatible chat endpoints with loopback servers. No provider keys are needed for these tests.

## Legacy characterization

[Golden JSON reports](../crates/llm-guard-cli/tests/fixtures/v0.10.0/) were captured from the unchanged v0.10.0 CLI at scanner revision `5b27698`, using bundled rules, UTF-8 stdin without a trailing newline and no provider. Run `cargo test --locked -p llm-guard-cli legacy` to compare both the core renderer and the CLI, including offsets, breakdown and exit status. The tail test calls the polling method directly to avoid timing-dependent sleeps.

Lowercasing the first letter of the medium fixture adds a keyword match at the regex span, raising 55 to 61.25. Padding the Unicode low case to 800 scalar values changes its score from 20 to 40. In v0.10.0 invalid syntax and medium risk both exit 2. Source builds use 64 for syntax errors and emit a versioned JSON record on operational failure when the stream is writable. Initial empty and repeated tail snapshots emit nothing. Emptying a previously nonempty file emits one low report. Keep these cases as legacy comparisons when introducing new scoring or exit contracts.

## Local operation with ambient provider settings

`just test-local` runs CLI and Inspector tests with synthetic provider variables in child processes. Loopback listeners check for connections from default scans, dry runs, profile validation, preview edits and cancellation. The Inspector test watches separate saved and ambient destinations.

### Browser privacy

After building Pages, run `node scripts/test-offline-pages.cjs` with Playwright available to Node and its Chromium installed. To use an existing compatible Chromium binary, set `PLAYWRIGHT_CHROMIUM_EXECUTABLE` to its path. This test serves assets from `dist/`, disables connectivity and fails on unexpected requests or WebSockets. It checks Unicode selection, the input limit, the visible count for 100 of 512 matches, and clearing of both the editor and report on Clear and simulated page hide. It reloads with a prompt present and checks that the original example returns. It also inspects cookies, web storage, IndexedDB, cache names, the URL, history state and window name. Run `node scripts/test-pages.mjs` for CLI parity.
