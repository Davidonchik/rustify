#!/bin/bash
# Builds Rustify.app, a DMG and a ZIP from universal (or single-arch) Mach-O
# binaries. Run on macOS (locally or in GitHub Actions).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep '^version = "' "$ROOT/Cargo.toml" | head -1 | cut -d'"' -f2)}"
# macOS allows only numbers and dots in the versions of a bundle.
BUNDLE_VERSION="${VERSION%%[-+]*}"
ARCH="${ARCH:-universal}"
BIN="${1:-$ROOT/dist/mac/Rustify}"
CLI="${2:-$ROOT/dist/mac/rustify-cli}"
OUT="${OUT:-$ROOT/dist/macos}"

test -f "$BIN" || { echo "missing binary: $BIN"; exit 1; }
test -f "$CLI" || { echo "missing CLI: $CLI"; exit 1; }
mkdir -p "$OUT"

APP="$OUT/Rustify.app"
rm -rf "$APP" "$OUT/dmg-stage"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

install -m 755 "$BIN" "$APP/Contents/MacOS/Rustify"
install -m 755 "$CLI" "$APP/Contents/MacOS/rustify-cli"
install -m 644 "$ROOT/assets/rustify.icns" "$APP/Contents/Resources/rustify.icns"
install -m 644 "$ROOT/MACOS.md" "$APP/Contents/Resources/README.md" 2>/dev/null || true
install -m 644 "$ROOT/docs/licensing-v1/LICENSES/Onest-OFL.txt" "$APP/Contents/Resources/Onest-OFL.txt"
install -m 644 "$ROOT/docs/licensing-v1/LICENSE.md" "$APP/Contents/Resources/RUSTIFY-LICENSE.md"
install -m 644 "$ROOT/docs/licensing-v1/THIRD-PARTY-NOTICES.md" "$APP/Contents/Resources/THIRD-PARTY-NOTICES.md"
cp -R "$ROOT/docs/licensing-v1/LICENSES" "$APP/Contents/Resources/LICENSES"

cp "$ROOT/LICENSE" "$ROOT/docs/licensing-v1/"{BUILD.txt,LICENSE.md,scope.json} "$APP/Contents/Resources/"

# The icon of macOS 26 is made of layers, and only Xcode 26 or newer can build it. Older systems take the .icns, and
# so does a build without that Xcode, where macOS 26 puts it on a gray tile.
layered_icon() {
    local dev major out="$OUT/icon"
    while read -r dev; do
        [ -d "$dev" ] || continue
        major=$(DEVELOPER_DIR="$dev" xcodebuild -version 2>/dev/null | awk 'NR == 1 { print int($2) }')
        [ "${major:-0}" -ge 26 ] || continue
        rm -rf "$out" && mkdir -p "$out"
        DEVELOPER_DIR="$dev" xcrun actool "$ROOT/assets/macos/Rustify.icon" --compile "$out" \
            --app-icon Rustify --platform macosx --target-device mac --minimum-deployment-target 12.0 \
            --output-partial-info-plist "$out/partial.plist" --errors --warnings >&2 || continue
        # It says nothing when it made nothing.
        [ -f "$out/Assets.car" ] || continue
        install -m 644 "$out/Assets.car" "$APP/Contents/Resources/Assets.car"
        rm -rf "$out"
        return 0
    done < <(xcode-select -p 2>/dev/null; ls -d /Applications/Xcode*.app/Contents/Developer 2>/dev/null | sort -rV)
    rm -rf "$out"
    return 1
}
ICON_NAME=""
if layered_icon; then
    ICON_NAME="<key>CFBundleIconName</key><string>Rustify</string>"
elif [ "${LAYERED_ICON:-}" = required ]; then
    echo "the layered icon was not built"
    exit 1
fi

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Rustify</string>
    <key>CFBundleExecutable</key>
    <string>Rustify</string>
    <key>CFBundleIconFile</key>
    <string>rustify.icns</string>
    ${ICON_NAME}
    <key>CFBundleIdentifier</key>
    <string>com.rustify.Rustify</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Rustify</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${BUNDLE_VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${BUNDLE_VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
</dict>
</plist>
EOF

if command -v codesign >/dev/null 2>&1; then
    # Ad-hoc signature so Apple Silicon can run the app locally without a
    # Developer ID. For public distribution without Gatekeeper warnings,
    # sign with a Developer ID and notarize the DMG.
    codesign --force --sign - --timestamp=none "$APP/Contents/MacOS/rustify-cli" >/dev/null 2>&1 || true
    codesign --force --sign - --timestamp=none "$APP" >/dev/null 2>&1 || true
    codesign --verify --strict "$APP"
fi

DMG="$OUT/Rustify-${VERSION}-macos-${ARCH}.dmg"
ZIP="$OUT/Rustify-${VERSION}-macos-${ARCH}.zip"
rm -f "$DMG" "$ZIP"
if python3 -c 'import dmgbuild' 2>/dev/null; then
    python3 -m dmgbuild -s "$ROOT/scripts/dmg-settings.py" -D app="$APP" -D assets="$ROOT/assets" "Rustify ${VERSION}" "$DMG"
else
    # The same image without the picture behind the icons.
    mkdir -p "$OUT/dmg-stage"
    cp -R "$APP" "$OUT/dmg-stage/"
    ln -s /Applications "$OUT/dmg-stage/Applications"
    hdiutil create -fs HFS+ -volname "Rustify ${VERSION}" -srcfolder "$OUT/dmg-stage" -ov -format UDZO "$DMG" >/dev/null
    rm -rf "$OUT/dmg-stage"
fi
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"
echo "Created:"
ls -lh "$DMG" "$ZIP"
