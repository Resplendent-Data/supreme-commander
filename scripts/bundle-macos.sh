#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="SupremeCommander"
BUNDLE_ID="dev.supremecommander.launcher"
OUT_DIR="$ROOT/dist"
PACKAGE=0
NOTARIZE=0
export MACOSX_DEPLOYMENT_TARGET=14.0
cd "$ROOT"

while [ $# -gt 0 ]; do
    case "$1" in
        --out-dir)
            OUT_DIR="${2:?missing out dir}"
            shift 2
            ;;
        --notarize)
            NOTARIZE=1
            PACKAGE=1
            shift
            ;;
        --package)
            PACKAGE=1
            shift
            ;;
        -*)
            echo "Unknown argument: $1" >&2
            exit 1
            ;;
        *)
            OUT_DIR="$1"
            shift
            ;;
    esac
done

VERSION="$(awk -F'"' '/^version = / { print $2; exit }' "$ROOT/Cargo.toml")"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Expected a stable Cargo version" >&2
    exit 1
fi
if (( NOTARIZE )); then
    : "${APPLE_SIGNING_IDENTITY:?Developer ID Application required}"
    : "${SPARKLE_PUBLIC_KEY:?Sparkle public key required}"
    : "${NOTARY_PROFILE:?notarytool keychain profile required}"
fi
unset SPARKLE_DIR
if [[ -n "${SPARKLE_PUBLIC_KEY:-}" ]]; then
    if [[ ! "$SPARKLE_PUBLIC_KEY" =~ ^[a-zA-Z0-9+/]{43}=$ ]]; then
        echo "Expected a base64 Sparkle Ed25519 public key" >&2
        exit 1
    fi
    SPARKLE_DIR="$(./scripts/sparkle.sh)"
    export SPARKLE_DIR
else
    echo "Local build: no SPARKLE_PUBLIC_KEY; using View Releases instead of automatic updates."
fi
echo "Building $APP_NAME v$VERSION (universal)..."
cargo build --locked --release --target aarch64-apple-darwin --target x86_64-apple-darwin
TEMP="$(mktemp -d)"
trap 'rm -rf "$TEMP"' EXIT

APP_DIR="$OUT_DIR/$APP_NAME.app"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"
lipo -create target/{aarch64,x86_64}-apple-darwin/release/supremecommander \
    -output "$APP_DIR/Contents/MacOS/supremecommander"
archs="$(lipo -archs "$APP_DIR/Contents/MacOS/supremecommander")"
[[ "$archs" == "x86_64 arm64" || "$archs" == "arm64 x86_64" ]]

# Generate native macOS AppIcon.icns from assets/AppIcon.png when available.
ICON_PNG="$ROOT/assets/AppIcon.png"
ICON_PLIST_ENTRY=""
if [ -f "$ICON_PNG" ] && command -v sips >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
    ICONSET_DIR="$TEMP/AppIcon.iconset"
    mkdir -p "$ICONSET_DIR"
    sips -s format png -z 16 16     "$ICON_PNG" --out "$ICONSET_DIR/icon_16x16.png"      >/dev/null
    sips -s format png -z 32 32     "$ICON_PNG" --out "$ICONSET_DIR/icon_16x16@2x.png"   >/dev/null
    sips -s format png -z 32 32     "$ICON_PNG" --out "$ICONSET_DIR/icon_32x32.png"      >/dev/null
    sips -s format png -z 64 64     "$ICON_PNG" --out "$ICONSET_DIR/icon_32x32@2x.png"   >/dev/null
    sips -s format png -z 128 128   "$ICON_PNG" --out "$ICONSET_DIR/icon_128x128.png"    >/dev/null
    sips -s format png -z 256 256   "$ICON_PNG" --out "$ICONSET_DIR/icon_128x128@2x.png" >/dev/null
    sips -s format png -z 256 256   "$ICON_PNG" --out "$ICONSET_DIR/icon_256x256.png"    >/dev/null
    sips -s format png -z 512 512   "$ICON_PNG" --out "$ICONSET_DIR/icon_256x256@2x.png" >/dev/null
    sips -s format png -z 512 512   "$ICON_PNG" --out "$ICONSET_DIR/icon_512x512.png"    >/dev/null
    sips -s format png -z 1024 1024 "$ICON_PNG" --out "$ICONSET_DIR/icon_512x512@2x.png" >/dev/null
    python3 - "$ICONSET_DIR" "$APP_DIR/Contents/Resources/AppIcon.icns" <<'PY'
import os, struct, sys
d, out = sys.argv[1], sys.argv[2]
mapping = [
    (b"icp4", "icon_16x16.png"),
    (b"ic11", "icon_16x16@2x.png"),
    (b"icp5", "icon_32x32.png"),
    (b"ic12", "icon_32x32@2x.png"),
    (b"ic07", "icon_128x128.png"),
    (b"ic13", "icon_128x128@2x.png"),
    (b"ic08", "icon_256x256.png"),
    (b"ic14", "icon_256x256@2x.png"),
    (b"ic09", "icon_512x512.png"),
    (b"ic10", "icon_512x512@2x.png"),
]
chunks = bytearray()
for tag, fname in mapping:
    with open(os.path.join(d, fname), "rb") as f:
        data = f.read()
    chunks += tag + struct.pack(">I", len(data) + 8) + data
with open(out, "wb") as f:
    f.write(b"icns" + struct.pack(">I", len(chunks) + 8) + chunks)
PY
    ICON_PLIST_ENTRY="    <key>CFBundleIconFile</key>
    <string>AppIcon</string>"
fi

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>supremecommander</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
${ICON_PLIST_ENTRY}
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

sign() {
    if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
        codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$1"
    else
        codesign --force --sign - "$1"
    fi
}

if [[ -n "${SPARKLE_DIR:-}" ]]; then
    PLIST="$APP_DIR/Contents/Info.plist"
    plutil -insert SUFeedURL -string "https://github.com/Resplendent-Data/supreme-commander/releases/latest/download/appcast.xml" "$PLIST"
    plutil -insert SUPublicEDKey -string "$SPARKLE_PUBLIC_KEY" "$PLIST"
    plutil -insert SUEnableAutomaticChecks -bool YES "$PLIST"
    plutil -insert SUAutomaticallyUpdate -bool YES "$PLIST"
    plutil -insert SUScheduledCheckInterval -integer 21600 "$PLIST"
    plutil -insert SUVerifyUpdateBeforeExtraction -bool YES "$PLIST"
    plutil -insert SURequireSignedFeed -bool YES "$PLIST"
    plutil -insert SUSignedFeedFailureExpirationInterval -integer 0 "$PLIST"

    FRAMEWORK="$APP_DIR/Contents/Frameworks/Sparkle.framework"
    mkdir -p "$APP_DIR/Contents/Frameworks"
    ditto "$SPARKLE_DIR/Sparkle.framework" "$FRAMEWORK"
    cp "$SPARKLE_DIR/LICENSE" "$APP_DIR/Contents/Resources/Sparkle-LICENSE.txt"
    # This is a non-sandboxed app. Sparkle's optional XPC services aren't used.
    rm -rf "$FRAMEWORK/XPCServices" "$FRAMEWORK/Versions/Current/XPCServices"
    sign "$FRAMEWORK/Versions/Current/Autoupdate"
    sign "$FRAMEWORK/Versions/Current/Updater.app"
    sign "$FRAMEWORK"
fi
sign "$APP_DIR"
codesign --verify --deep --strict --all-architectures "$APP_DIR"

notarize() {
    xcrun notarytool submit "$1" --keychain-profile "$NOTARY_PROFILE" --wait \
        --output-format plist > "$TEMP/result.plist"
    if [[ "$(plutil -extract status raw "$TEMP/result.plist")" != Accepted ]]; then
        plutil -p "$TEMP/result.plist" >&2
        exit 1
    fi
    xcrun stapler staple "$2"
    xcrun stapler validate "$2"
}

if (( NOTARIZE )); then
    ditto -c -k --keepParent "$APP_DIR" "$TEMP/app.zip"
    notarize "$TEMP/app.zip" "$APP_DIR"
    spctl --assess --type execute --verbose "$APP_DIR"
fi

echo "Bundled: $APP_DIR"

if [ "$PACKAGE" -eq 1 ]; then
    DMG_PATH="$OUT_DIR/SupremeCommander.dmg"
    echo "Creating drag-to-Applications DMG: $DMG_PATH"
    DMG_STAGE="$TEMP/dmg"
    mkdir "$DMG_STAGE"
    ditto "$APP_DIR" "$DMG_STAGE/$APP_NAME.app"
    ln -s /Applications "$DMG_STAGE/Applications"
    hdiutil create \
        -volname "$APP_NAME" \
        -srcfolder "$DMG_STAGE" \
        -ov \
        -format UDZO \
        "$DMG_PATH" >/dev/null
    if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
        codesign --force --timestamp --sign "$APPLE_SIGNING_IDENTITY" "$DMG_PATH"
    fi
    if (( NOTARIZE )); then
        notarize "$DMG_PATH" "$DMG_PATH"
        spctl --assess --type open --context context:primary-signature --verbose "$DMG_PATH"
    fi
    (cd "$OUT_DIR" && shasum -a 256 SupremeCommander.dmg > SHA256SUMS.txt)
    echo "Packaged: $DMG_PATH"
fi
