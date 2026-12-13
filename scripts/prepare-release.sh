#!/usr/bin/env bash
# Run after stapling: the DMG bytes signed by Sparkle must be the bytes shipped.
set -euo pipefail
cd "$(dirname "$0")/.."
tag="${1:?expected release tag}"
out="${2:-dist}"
version="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
if [[ "$tag" != "v$version" ]]; then
    echo "Release tag $tag must match Cargo.toml (v$version)" >&2
    exit 1
fi
plist="$out/SupremeCommander.app/Contents/Info.plist"
[[ "$(plutil -extract CFBundleVersion raw "$plist")" == "$version" ]]
[[ "$(plutil -extract SUPublicEDKey raw "$plist")" == "${SPARKLE_PUBLIC_KEY:?}" ]]
key="${SPARKLE_PRIVATE_KEY:?Sparkle signing key required}"
unset SPARKLE_PRIVATE_KEY
tools="$(./scripts/sparkle.sh)/bin"
repo=https://github.com/Resplendent-Data/supreme-commander
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT

# Isolate this release from earlier builds with the same permanent filename.
cp "$out/SupremeCommander.dmg" "$temp/"
cp "$out/SHA256SUMS.txt" "$temp/"
(cd "$temp" && shasum -a 256 -c SHA256SUMS.txt)
digest="$(shasum -a 256 "$temp/SupremeCommander.dmg" | cut -d' ' -f1)"
grep -Fxq "$digest  SupremeCommander.dmg" "$temp/SHA256SUMS.txt"
if [[ -s "$out/notes.md" ]]; then
    cp "$out/notes.md" "$temp/SupremeCommander.md"
fi
printf '%s\n' "$key" | "$tools/generate_appcast" --ed-key-file - \
    --download-url-prefix "$repo/releases/download/$tag/" \
    --link "$repo/releases/tag/$tag" --embed-release-notes \
    --maximum-deltas 0 "$temp"
printf '%s\n' "$key" | "$tools/sign_update" --ed-key-file - --verify "$temp/appcast.xml"
signature="$(python3 - "$temp/appcast.xml" "$repo/releases/download/$tag/" "$version" <<'PY'
import sys, xml.etree.ElementTree as ET
path, prefix, version = sys.argv[1:]
ns = "{http://www.andymatuschak.org/xml-namespaces/sparkle}"
item, = ET.parse(path).findall("channel/item")
enclosure = item.find("enclosure")
if item.findtext(ns + "version") != version or enclosure.get("url") != prefix + "SupremeCommander.dmg":
    sys.exit("Unexpected appcast version or download URL")
print(enclosure.attrib[ns + "edSignature"])
PY
)"
printf '%s\n' "$key" | "$tools/sign_update" --ed-key-file - --verify "$temp/SupremeCommander.dmg" "$signature"
mv "$temp/appcast.xml" "$out/"
sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/$digest/g" \
    scripts/supremecommander.rb.in > "$out/supremecommander.rb"
ruby -c "$out/supremecommander.rb"
