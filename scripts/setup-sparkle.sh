#!/usr/bin/env bash
# One-time provisioning. Do not replace the signing key of a deployed app.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=Resplendent-Data/supreme-commander
account=dev.supremecommander.launcher
vars="$(gh variable list --repo "$repo" --json name --jq '.[].name')"
secrets="$(gh secret list --repo "$repo" --json name --jq '.[].name')"
if grep -Fxq SPARKLE_PUBLIC_KEY <<< "$vars" || grep -Fxq SPARKLE_PRIVATE_KEY <<< "$secrets"; then
    echo "Sparkle is already configured or partially configured. Refusing to replace existing keys." >&2
    exit 1
fi
tool="$(./scripts/sparkle.sh)/bin/generate_keys"
"$tool" --account "$account"
public="$("$tool" --account "$account" -p)"
umask 077
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
"$tool" --account "$account" -x "$temp/key"
gh secret set SPARKLE_PRIVATE_KEY --repo "$repo" < "$temp/key"
gh variable set SPARKLE_PUBLIC_KEY --repo "$repo" --body "$public"
echo "Sparkle configured. Back up the $account signing key from your login Keychain."
