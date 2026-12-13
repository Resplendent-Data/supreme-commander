#!/usr/bin/env bash
# Exercise the real distribution path in isolation, with a throwaway Sparkle key.
set -euo pipefail
cd "$(dirname "$0")/.."
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
read -r public private < <(swift -e '
    import Foundation
    import CryptoKit
    let key = Curve25519.Signing.PrivateKey()
    print(key.publicKey.rawRepresentation.base64EncodedString(), key.rawRepresentation.base64EncodedString())
')
export SPARKLE_PUBLIC_KEY="$public"
./scripts/bundle-macos.sh --package --out-dir "$out"
app="$out/SupremeCommander.app"
bin="$app/Contents/MacOS/supremecommander"
version="$(plutil -extract CFBundleVersion raw "$app/Contents/Info.plist")"
otool -L "$bin" | grep -F '@rpath/Sparkle.framework/'
echo "Test release $version" > "$out/notes.md"
SPARKLE_PRIVATE_KEY="$private" ./scripts/prepare-release.sh "v$version" "$out"
grep -Fq "Test release $version" "$out/appcast.xml"
grep -Fq "$(cut -d' ' -f1 "$out/SHA256SUMS.txt")" "$out/supremecommander.rb"

# Run the production bridge as an older app. Prompt-only mode exercises
# discovery and the reminder callback without installing anything on this Mac.
probe="$out/Probe.app/Contents"
mkdir -p "$probe/MacOS"
cp "$app/Contents/Info.plist" "$probe/"
plutil -replace CFBundleIdentifier -string "dev.supremecommander.test.$RANDOM" "$probe/Info.plist"
plutil -replace CFBundleVersion -string 0.0.1 "$probe/Info.plist"
plutil -replace CFBundleShortVersionString -string 0.0.1 "$probe/Info.plist"
plutil -replace SUAutomaticallyUpdate -bool NO "$probe/Info.plist"
ditto "$app/Contents/Frameworks" "$probe/Frameworks"
clang -fobjc-arc -fblocks -F"$(./scripts/sparkle.sh)" -framework AppKit -framework Sparkle \
    -Wl,-rpath,@executable_path/../Frameworks src/sparkle.m scripts/test-sparkle.m \
    -o "$probe/MacOS/supremecommander"
python3 - "$out" "$version" <<'PY'
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
import subprocess, sys, threading

root = Path(sys.argv[1])
probe = root / "Probe.app"
feed = (root / "appcast.xml").read_bytes()

class Appcast(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "application/rss+xml")
        self.end_headers()
        self.wfile.write(feed)

with HTTPServer(("127.0.0.1", 0), Appcast) as server:
    url = f"http://127.0.0.1:{server.server_port}/appcast.xml"
    subprocess.run(["plutil", "-replace", "SUFeedURL", "-string", url,
                    probe / "Contents/Info.plist"], check=True)
    subprocess.run(["codesign", "--force", "--sign", "-", probe], check=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    command = [probe / "Contents/MacOS/supremecommander", sys.argv[2]]
    subprocess.run(command, check=True, timeout=20)
    feed = feed.replace(b"Test release", b"Fake release")
    if subprocess.run(command, timeout=20).returncode != 2:
        sys.exit("Expected Sparkle to reject the modified feed")
PY
echo "Universal bundle, signed feed, DMG and cask verified."
