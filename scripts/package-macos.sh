#!/usr/bin/env bash
# Build the native macOS app and CLI from the same versioned source tree.
set -euo pipefail

cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
[[ "$(uname -sm)" == "Darwin arm64" ]] || { echo "Requires Apple Silicon macOS." >&2; exit 1; }
mode=adhoc
identity=-
if (( $# > 1 )); then echo "Expected at most one signing option." >&2; exit 2; fi
case "${1:-}" in
    "")
        if [[ -n "${NOTARY_PROFILE:-}" || -n "${MACOS_SIGNING_IDENTITY:-}" ]]; then
            echo "Signing variables require explicit --developer-id or --notarize." >&2
            exit 2
        fi
        ;;
    --developer-id|--notarize)
        changes=$(git status --porcelain)
        [[ -z "$changes" ]] || { echo "Commit changes before signing." >&2; exit 1; }
        identity=${MACOS_SIGNING_IDENTITY:?Set a Developer ID Application identity}
        [[ "$identity" != "-" ]] || { echo "Cannot distribute an ad hoc build." >&2; exit 2; }
        mode=developer-id
        if [[ "$1" == "--notarize" ]]; then
            : "${NOTARY_PROFILE:?Set the authorized notarytool profile}"
            mode=notarized
        fi
        ;;
    *) echo "Usage: $0 [--developer-id|--notarize]" >&2; exit 2 ;;
esac
revision=$(git rev-parse HEAD)
version=$(python3 -B scripts/macos_evidence.py version)
cargo build --locked --release --manifest-path inspector/Cargo.toml
cargo build --locked --release -p llm-guard-cli

release="$CARGO_TARGET_DIR/release"
for executable in llm-guard-cli llm-guard-inspector; do
    [[ "$(lipo -archs "$release/$executable")" == arm64 ]] || { echo "Expected arm64: $executable" >&2; exit 1; }
done
[[ "$("$release/llm-guard-inspector" --version)" == "llm-guard-inspector $version" ]]
[[ "$("$release/llm-guard-cli" --version)" == "llm-guard $version" ]]
stage=$(mktemp -d "$CARGO_TARGET_DIR/macos-XXXXXX")
app="$stage/LLM-Guard Inspector.app"
cli="$stage/llm-guard-cli"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$cli" "$stage/dist"
install -m 755 "$release/llm-guard-inspector" "$app/Contents/MacOS/"
install -m 755 "$release/llm-guard-cli" "$cli/"
cp -X inspector/macos/Inspector.icns LICENSE llm_providers.example.yaml "$app/Contents/Resources/"
cp -X LICENSE llm_providers.example.yaml "$cli/"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>LLM-Guard Inspector</string>
  <key>CFBundleDisplayName</key><string>LLM-Guard Inspector</string>
  <key>CFBundleIdentifier</key><string>com.github.hendrikreh.llm-guard-inspector</string>
  <key>CFBundleExecutable</key><string>llm-guard-inspector</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Inspector</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

sign=(--force --sign "$identity" --options runtime)
if [[ "$mode" != adhoc ]]; then sign+=(--timestamp); fi
codesign "${sign[@]}" "$app"
codesign "${sign[@]}" "$cli/llm-guard-cli"
suffix="v$version-macos-arm64.zip"
desktop="$stage/dist/LLM-Guard-Inspector-$suffix"
command_line="$stage/dist/llm-guard-cli-$suffix"
ditto -c -k --sequesterRsrc --keepParent "$app" "$desktop"
ditto -c -k --sequesterRsrc --keepParent "$cli" "$command_line"
verify_archives() {
    [[ "$(git rev-parse HEAD)" == "$revision" ]] || { echo "Source revision changed during packaging." >&2; exit 1; }
    python3 -B scripts/macos_evidence.py record "$stage/dist" --mode "$1"
    (cd "$stage/dist" && shasum -a 256 -c SHA256SUMS)
    python3 -B scripts/verify_macos.py "$stage/dist" --mode "$1"
}
if [[ "$mode" == notarized ]]; then
    # Verify both signed archives before either can leave the machine.
    verify_archives developer-id
    notarize_archive() {
        local result="$stage/$(basename "$1").plist"
        xcrun notarytool submit "$1" --keychain-profile "$NOTARY_PROFILE" --wait --output-format plist > "$result"
        [[ "$(plutil -extract status raw -o - "$result")" == "Accepted" ]]
    }
    notarize_archive "$desktop"
    mv "$desktop" "$stage/submitted-inspector.zip"
    xcrun stapler staple "$app"
    xcrun stapler validate "$app"
    ditto -c -k --sequesterRsrc --keepParent "$app" "$desktop"
    notarize_archive "$command_line"
fi
verify_archives "$mode"
if [[ "$mode" == adhoc ]]; then
    python3 -B scripts/test_macos.py "$stage/dist"
fi
echo "Release files in $stage/dist"
