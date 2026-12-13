#!/usr/bin/env bash
# Fetch the universal framework and its matching release tools.
set -euo pipefail
version=2.10.1
digest=1a856d2a9edb8e628de88121d7be04cf0e2167f8641650b78fca00b14244cf27
root="$(cd "$(dirname "$0")/.." && pwd)/target/sparkle"
archive="$root/Sparkle-$version.tar.xz"
mkdir -p "$root"
if [[ ! -f "$archive" ]]; then
    curl --fail --location --retry 3 --output "$archive.part" \
        "https://github.com/sparkle-project/Sparkle/releases/download/$version/Sparkle-$version.tar.xz"
    mv "$archive.part" "$archive"
fi
if [[ "$(shasum -a 256 "$archive" | cut -d' ' -f1)" != "$digest" ]]; then
    rm -f "$archive"
    echo "Sparkle archive checksum mismatch" >&2
    exit 1
fi
mkdir -p "$root/$version"
tar -xf "$archive" -C "$root/$version" ./Sparkle.framework ./bin ./LICENSE
echo "$root/$version"
