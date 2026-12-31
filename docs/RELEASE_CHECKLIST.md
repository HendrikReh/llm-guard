# Release Checklist

Use this checklist when preparing a tagged release of LLM-Guard. Obtain explicit authorization before any publication, external submission or announcement.

## Pre-Release Verification

- [ ] **Blocked pending private intake.** Verify the [security reporting route](../SECURITY.md) with a second reviewer and synthetic receipt. Review supported versions and resolve critical and high risks.
- [ ] Attach the candidate commit, both lockfiles, compiler floor and stable results, dependency review, both coverage summaries, schema checks, migration results and the [pilot comparison](EVALUATION.md). Record reviewer names, residual risks and dated exceptions. A successful hosted workflow alone cannot authorize release.
- [ ] Attach two qualifying candidate runs on the local M4 Pro. Compare CLI cases and warm scoring with [passes 02 and 03 at `7288d48`](PERFORMANCE.md#first-production-release-baseline). Record CPU conditions, output changes and each [gate result](PERFORMANCE.md#gates-and-investigation-targets). Include separate Inspector and WebAssembly measurements.
- [ ] Update `RELEASE_NOTES.md` and verify migration guidance. For v1.0 attach the [release evidence](../PRD.md#release-criteria) to the qualification issue.
- [ ] Confirm `cargo fmt`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass locally.
- [ ] Ensure integration tests (`tests/scan_llm.rs`, `tests/health.rs`) reflect the current CLI usage.
- [ ] Verify rule packs (`rules/keywords.txt`, `rules/patterns.json`) parse with `cargo test -p llm-guard-core`.
- [ ] Regenerate documentation snippets if changed (README usage examples, docs/USAGE.md).
- [ ] Manually scan the example prompts under `examples/` and capture sample output.
- [ ] Update the workspace and Inspector versions in `Cargo.toml` and `inspector/Cargo.toml`, then refresh both lockfiles.

## Packaging

### macOS

Use a clean checkout on Apple Silicon with Xcode tools, stable Rust, Python 3.11+ and just. Run `just package-macos-local`. This recipe clears signing variables, builds both locked release binaries and signs the staged copies ad hoc. It runs the [archive verifier](../scripts/verify_macos.py) and [failure tests](../scripts/test_macos.py). Keep the printed `target/macos-*/dist` directory together. Each invocation gets a fresh directory.

| Evidence | What to review |
| --- | --- |
| Two ZIPs | Extracted binaries are thin arm64, have the expected hardened runtime signatures and agree with the workspace, Inspector, lockfiles and bundle metadata. Verify resources, example profiles and all three [example scans](../README.md#compare-the-examples). |
| Two `.cdx.json` files | [CycloneDX 1.6](https://cyclonedx.org/docs/1.6/json/) inventories for the CLI and Inspector. The [generator](../scripts/macos_evidence.py) walks each locked Apple Silicon Cargo graph with normal and build edges. It records Cargo license declarations and registry archive hashes. Development-only crates, system frameworks and the compiler are outside this inventory. |
| `provenance.json` | Unsigned local evidence of commit, dirty state, toolchain, target, signing mode, manifest and lock digests, ZIPs and inventories. Require a clean commit. Compare against the reviewed source and trusted build records. |
| `SHA256SUMS` | Verify both ZIPs, both inventories and the provenance file with `shasum -a 256 -c SHA256SUMS` inside the complete directory. Obtain the manifest from a trusted source. |

Recheck a locally generated ad hoc directory from the same checkout and toolchain with `python3 -B scripts/verify_macos.py "$DIST"`, where `DIST` is the printed path. This command executes the extracted programs. Use it only with trusted build output. Launch the extracted Inspector with an isolated home and example profile, check that its window appears and close the test process. Compare the installed [Homebrew packages](TESTING_GUIDE.md#homebrew-packages) separately.

### Authorized distribution checks

1. Obtain explicit approval before using a Developer ID signing service or timestamp server. For signing alone, select the approved `MACOS_SIGNING_IDENTITY` and run `bash scripts/package-macos.sh --developer-id`. Verify both signatures against the expected team and compare the version with the candidate tag.
2. Only with separate permission to submit both ZIPs to Apple, set the approved identity and `NOTARY_PROFILE` and run `bash scripts/package-macos.sh --notarize`. This mode signs, checks both archives before submission, requires acceptance for both, staples the app and regenerates its ZIP and the evidence. Keep the two notary responses and submitted app ZIP in the private staging directory. Review the final `dist` directory only.
3. Recheck that directory with `python3 -B scripts/verify_macos.py "$DIST" --mode notarized`. This checks existing tickets online, verifies the stapled ticket and runs Gatekeeper assessment on the app. A standalone CLI uses the code signature ticket check. See [Apple’s notarization guidance](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).
4. Review the release notes, hashes and available hosted provenance. For each attested artifact run `gh attestation verify "$ARCHIVE" --repo HendrikReh/llm-guard` and inspect the signer and source revision. Record unavailable evidence explicitly. Local JSON cannot authenticate its own origin. Distribution, uploads and tag creation require separate approval.

### Local rehearsal on 2026-12-30

On the Apple M4 Pro running macOS 27.3, the unchanged Rust sources from `e9edfe9` built as 0.10.0. Local ad hoc ZIPs passed extraction, signature, resource, version, configuration and scan checks. The extracted app opened a window in a disposable profile. The generated inventories passed the CycloneDX schema check with 174 CLI and 468 Inspector dependencies. No new Developer ID signing, Apple submission or publication took place.

The published [v0.10.0](https://github.com/HendrikReh/llm-guard/releases/tag/v0.10.0) ZIPs matched the release checksums. Both Developer ID signatures and online ticket checks passed. Gatekeeper accepted the app and its stapled ticket validated. GitHub returned HTTP 404 for both attestation lookups, leaving hosted provenance unverified. In isolated Homebrew prefixes the formula built from the pinned source, `brew test` passed, the cask installed in a separate app directory, and both installed binaries reported arm64 and 0.10.0. Style and strict online audits passed. The published artifacts and local builds have different digests despite their shared version number.

## Post-Release

- [ ] Tag the release (`git tag vX.Y.Z && git push origin refs/tags/vX.Y.Z`).
- [ ] Update the [Homebrew formula](../Formula/llm-guard-cli.rb) with the tag archive URL and its SHA-256 digest. The formula builds from the source tarball, which has a different digest from the CLI ZIP.
- [ ] Update the [Inspector cask](../Casks/llm-guard-inspector.rb) with the release version and the Apple Silicon app ZIP digest from `SHA256SUMS`. Test both packages with the [Homebrew checks](TESTING_GUIDE.md#homebrew-packages).
- [ ] After verifying the published files, update the version, ZIP links and checksum links in `README.md`, `docs/INSPECTOR.md`, `docs/USAGE.md`, `RELEASE_NOTES.md` and `site/index.html`. Run the [Pages checks](TESTING_GUIDE.md#build-and-test-github-pages) and verify the downloads on the [live site](https://hendrikreh.github.io/llm-guard/#desktop).
- [ ] Publish announcement/update (Slack, email, or community channels).
- [ ] Monitor issue tracker for regressions or release-specific bugs.
