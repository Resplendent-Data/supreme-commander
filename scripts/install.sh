#!/bin/sh
set -eu

if [ "$(uname -s)" != Darwin ] || [ "$(sw_vers -productVersion | cut -d. -f1)" -lt 14 ]; then
    echo "SupremeCommander requires macOS 14 or later." >&2
    exit 1
fi

repo=https://github.com/Resplendent-Data/supreme-commander
if command -v brew >/dev/null 2>&1; then
    brew tap resplendent-data/supreme-commander "$repo.git"
    brew install --cask resplendent-data/supreme-commander/supremecommander
else
    echo "Open the downloaded disk image and drag SupremeCommander into Applications."
    open "$repo/releases/latest/download/SupremeCommander.dmg"
fi
