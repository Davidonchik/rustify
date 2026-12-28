#!/bin/bash
# Installs the latest Rustify on a Mac, or updates it:
#
#   curl -fsSL https://raw.githubusercontent.com/Davidonchik/rustify/main/scripts/install-macos.sh | bash
#
# macOS asks about apps a browser has downloaded, and refuses those without a paid signature from Apple. What the
# Terminal downloads it opens as it is. The archive is compared with SHA256SUMS.txt of the same release.
set -euo pipefail

main() {
    [ "$(uname)" = Darwin ] || { echo "This is for macOS."; exit 1; }
    local repo=https://github.com/Davidonchik/rustify latest version name folder=/Applications
    # Not local: the trap runs after the function.
    temp=$(mktemp -d)
    trap 'rm -rf "$temp"' EXIT

    latest=$(curl -fsSL -o /dev/null -w '%{url_effective}' "$repo/releases/latest")
    version=${latest##*/v}
    name=Rustify-$version-macos-universal.zip
    echo "Downloading Rustify $version"
    curl -fL --progress-bar -o "$temp/$name" "$repo/releases/download/v$version/$name"
    curl -fsSL -o "$temp/SHA256SUMS.txt" "$repo/releases/download/v$version/SHA256SUMS.txt"
    (cd "$temp" && grep -F " $name" SHA256SUMS.txt | shasum -a 256 -c - >/dev/null) || { echo "The download is damaged. Please try again."; exit 1; }
    ditto -x -k "$temp/$name" "$temp/app"

    [ -w "$folder" ] || { folder=$HOME/Applications; mkdir -p "$folder"; }
    if pgrep -xq Rustify; then
        osascript -e 'tell application id "com.rustify.Rustify" to quit' >/dev/null 2>&1 || true
        for _ in {1..20}; do pgrep -xq Rustify || break; sleep 0.5; done
    fi
    rm -rf "$folder/Rustify.app"
    ditto "$temp/app/Rustify.app" "$folder/Rustify.app"
    echo "Rustify $version is in $folder"
    open "$folder/Rustify.app"
}

# At the end, so that half a script does nothing.
main
