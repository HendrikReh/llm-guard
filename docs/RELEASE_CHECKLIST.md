# Release Checklist

Use this checklist when preparing a tagged release of LLM-Guard. Obtain explicit authorization before any publication, external submission or announcement.

## Pre-Release Verification

- [ ] **Blocked pending private intake.** Verify the [security reporting route](../SECURITY.md) with a second reviewer and synthetic receipt. Review supported versions and resolve critical and high risks.
- [ ] Attach the candidate commit, both lockfiles, compiler floor and stable results, dependency review, both coverage summaries, schema and migration checks, [pilot comparison](EVALUATION.md) and [reference Mac measurements](PERFORMANCE.md). Record reviewer names, residual risks and dated exceptions. A successful hosted workflow alone cannot authorize release.

- [ ] Update `RELEASE_NOTES.md` and verify migration guidance. For v1.0 attach the [release evidence](../PRD.md#release-criteria) to the qualification issue.
- [ ] Confirm `cargo fmt`, `cargo clippy --all-targets --all-features -- -D warnings`, and `cargo test` pass locally.
- [ ] Ensure integration tests (`tests/scan_llm.rs`, `tests/health.rs`) reflect the current CLI usage.
- [ ] Verify rule packs (`rules/keywords.txt`, `rules/patterns.json`) parse with `cargo test -p llm-guard-core`.
- [ ] Regenerate documentation snippets if changed (README usage examples, docs/USAGE.md).
- [ ] Manually scan the example prompts under `examples/` and capture sample output.
- [ ] Update the workspace and Inspector versions in `Cargo.toml` and `inspector/Cargo.toml`, then refresh both lockfiles.

## Packaging

- [ ] Run `cargo build --release` and smoke test `target/release/llm-guard-cli`.
- [ ] Produce a checksum for the release binary when distributing artifacts.
- [ ] Attach a summary of `RELEASE_NOTES.md` and the verified archives to the GitHub release draft.

### macOS

Run `bash scripts/package-macos.sh` on the target architecture. The script builds both locked workspaces, verifies matching versions, and writes the Inspector ZIP, CLI ZIP and SHA256SUMS in a new directory under the Cargo target directory.

For distribution, set `MACOS_SIGNING_IDENTITY` to a Developer ID Application identity. Without it, the script signs ad hoc for local testing. Set `NOTARY_PROFILE` to a saved notarytool profile to submit the signed builds and staple the ticket to the app before archiving.

In the output directory run `shasum -a 256 -c SHA256SUMS`. Extract the ZIPs, verify the signatures, launch the app and check the CLI against the example prompts. Compare the published downloads to the verified checksums.

## Post-Release

- [ ] Tag the release (`git tag vX.Y.Z && git push origin refs/tags/vX.Y.Z`).
- [ ] Update the [Homebrew formula](../Formula/llm-guard-cli.rb) with the tag archive URL and its SHA-256 digest. The formula builds from the source tarball, which has a different digest from the CLI ZIP.
- [ ] Update the [Inspector cask](../Casks/llm-guard-inspector.rb) with the release version and the Apple Silicon app ZIP digest from `SHA256SUMS`. Test both packages with the [Homebrew checks](TESTING_GUIDE.md#homebrew-packages).
- [ ] After verifying the published files, update the version, ZIP links and checksum links in `README.md`, `docs/INSPECTOR.md`, `docs/USAGE.md`, `RELEASE_NOTES.md` and `site/index.html`. Run the [Pages checks](TESTING_GUIDE.md#build-and-test-github-pages) and verify the downloads on the [live site](https://hendrikreh.github.io/llm-guard/#desktop).
- [ ] Publish announcement/update (Slack, email, or community channels).
- [ ] Monitor issue tracker for regressions or release-specific bugs.
