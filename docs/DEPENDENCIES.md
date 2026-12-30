# Dependency policy for source builds

The native target is Apple Silicon macOS. Use a current stable compiler and keep the existing browser demo portable. The workspace floor is Rust 1.95.0. Inspector needs 1.98.0 because gpui-pre-macos 0.3.14 uses Option::map_or_default, which failed on 1.95.0. The Rig crates set the highest declared requirement in both resolved graphs. Keep each floor fixed across patch releases. Record any increase with migration guidance and test it before changing the manifest.

Run from the checkout root with Xcode tools, rustup, just, cargo-audit and cargo-deny available. Full local verification also uses Python 3.13, uv, Node.js 22 and the reviewed v0.10.0 tag for [compatibility checks](TESTING_GUIDE.md#check-downstream-compatibility).

```sh
rustup toolchain install 1.95.0 1.98.0 --profile minimal
just msrv-local
just verify-local
just policy-local
```

Check both lockfiles on every dependency change and before release. Refresh RustSec at least weekly during active development. A failed refresh or vulnerability advisory blocks promotion. Review warnings, duplicate versions, licenses, source provenance, build scripts and the feature tree before accepting an update. Use the narrowest features needed. Keep networking out of scanner-only applications. Check the browser artifact separately with the [testing guide](TESTING_GUIDE.md).

## Review on 2026-12-30

On the M4 Pro, the locked graphs were checked at their respective floors and on 1.100.1. After the transport and Inspector updates, cargo audit reported zero vulnerability advisories in either lock. No advisory IDs are ignored. The following maintenance warnings remain visible.

- The CLI and providers share serde_yaml. Track unsafe-libyaml for legacy import compatibility. Typed settings removed the config and yaml-rust dependencies.
- Inspector also pulls in chrono, instant, paste, rustls-pemfile, rustybuzz, ttf-parser, zbus_names, zvariant and zvariant_derive through its larger dependency graph. Prefer compatible upstream GUI updates over replacing transitive crates independently.

The release maintainer owns these warnings and the following version-pinned license exceptions. They expire on 2027-03-31 UTC or at a version change, whichever comes first. The policy recipe fails at expiry. Reassess alternatives and record attribution before distribution.

| Dependency | License | Reason for exception |
| --- | --- | --- |
| cbindgen 0.28.0 | MPL-2.0 | Inspector build-time binding generation |
| option-ext 0.2.0 | MPL-2.0 | Platform directory resolution |
| webpki-roots 1.0.12 | CDLA-Permissive-2.0 | TLS root certificate data |

Keep upstream license notices and source availability information with distribution materials. The shared allowlist also covers Unicode data under Unicode-3.0 and zero-clause BSD code.

## Footprint

Immediately after the lock updates (2a7c4c7), Cargo metadata counted 272 workspace packages and 580 Inspector packages, including development and build dependencies. Seven and 39 package names respectively had multiple versions. The normal dependency trees including their roots contained 157 packages for core and 193 for CLI. Reproduce in each workspace with `cargo metadata --locked --format-version 1 --filter-platform aarch64-apple-darwin` and count packages by name and version. For normal edges, count distinct package lines after removing repeat markers from `cargo tree --locked -p llm-guard-core -e normal --prefix none --target aarch64-apple-darwin`. These counts measure dependency scope.

After provider extraction the same measurement gave 26 normal packages for core, down from 157. CLI had 194. The workspace and Inspector metadata counts were 273 and 581 respectively, with duplicate-name counts unchanged. The policy check rejects accidental provider or runtime dependencies in the normal core tree.

Removing async-trait from core reduced its normal tree to 25 packages using the same measurement. Keep the loader and renderer as private modules behind root exports. Both use serde and serde_json, already required by rule and report interchange. Splitting them would save no normal dependencies for the CLI or browser. Revisit when a consumer needs a smaller format-free engine or independent release cadence.
