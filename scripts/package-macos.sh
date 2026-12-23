#!/usr/bin/env bash
# Build the native macOS app and CLI from the same versioned source tree.
set -euo pipefail

cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked --release --manifest-path inspector/Cargo.toml
cargo build --locked --release -p llm-guard-cli

release="$CARGO_TARGET_DIR/release"
version=$("$release/llm-guard-inspector" --version)
version=${version##* }
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ "$("$release/llm-guard-cli" --version)" == "llm-guard $version" ]]
arch=$(lipo -archs "$release/llm-guard-inspector")
[[ "$(lipo -archs "$release/llm-guard-cli")" == "$arch" ]]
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

identity=${MACOS_SIGNING_IDENTITY:--}
sign=(--force --sign "$identity" --options runtime)
if [[ "$identity" != "-" ]]; then
    sign+=(--timestamp)
elif [[ -n "${NOTARY_PROFILE:-}" ]]; then
    echo "Set MACOS_SIGNING_IDENTITY to a Developer ID Application identity for notarization." >&2
    exit 1
fi
codesign "${sign[@]}" "$app"
codesign "${sign[@]}" "$cli/llm-guard-cli"
codesign --verify --deep --strict "$app"
codesign --verify --strict "$cli/llm-guard-cli"

suffix="v$version-macos-$arch.zip"
desktop="$stage/dist/LLM-Guard-Inspector-$suffix"
command_line="$stage/dist/llm-guard-cli-$suffix"
ditto -c -k --keepParent "$app" "$desktop"
ditto -c -k --keepParent "$cli" "$command_line"
if [[ -n "${NOTARY_PROFILE:-}" ]]; then
    notarize_archive() {
        local result="$stage/$(basename "$1").plist"
        xcrun notarytool submit "$1" --keychain-profile "$NOTARY_PROFILE" --wait --output-format plist > "$result"
        [[ "$(plutil -extract status raw -o - "$result")" == "Accepted" ]]
    }
    notarize_archive "$desktop"
    xcrun stapler staple "$app"
    xcrun stapler validate "$app"
    ditto -c -k --keepParent "$app" "$desktop"
    notarize_archive "$command_line"
fi
(cd "$stage/dist" && shasum -a 256 ./*.zip > SHA256SUMS && shasum -a 256 -c SHA256SUMS)
echo "Release files in $stage/dist"
