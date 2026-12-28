#!/bin/bash
# The UI lab (see ui-lab.sh) on macOS: Rustify on made-up data, away from the real profile,
# account and network.
#
#   scripts/ui-lab-macos.sh walk [name]   scripted walks without a window; PNGs land in target/ui-lab/shots
#   scripts/ui-lab-macos.sh run           the app in a window
#
# The first start draws the covers, which needs Python, ffmpeg and the Xcode command line tools.
set -euo pipefail
cd "$(dirname "$0")/.."
lab=$PWD/target/ui-lab
data=$lab/fixture
flags=(--locked -p rustify --features lab
    --config 'profile.dev.package."*".opt-level=3' --config 'profile.dev.debug="line-tables-only"')

if [ ! -f "$data/silence.ogg" ]; then
    mkdir -p "$data" "$lab/tools"
    swiftc -O -o "$lab/tools/rsvg-convert" scripts/ui-lab-macos-tools.swift
    cp "$lab/tools/rsvg-convert" "$lab/tools/magick"
    PATH=$lab/tools:$PATH python3 scripts/ui-lab-covers.py "$data/art"
    vorbis=(-c:a libvorbis -q:a 0)
    ffmpeg -hide_banner -encoders 2>/dev/null | grep -q libvorbis || vorbis=(-c:a vorbis -strict -2)
    ffmpeg -v error -y -f lavfi -i anullsrc=r=44100:cl=stereo -t 330 "${vorbis[@]}" "$data/silence.ogg"
fi

# A home folder of its own, because macOS has no other switch for where settings live. It is in
# the temporary folder of the user, which the system empties by itself.
home=$(mktemp -d "${TMPDIR:-/tmp}/rustify-lab.XXXX")
settings="$home/Library/Application Support/rustify"
mkdir -p "$settings" "$home/cache/audio"
echo '{"no_connect":true,"discord_migrated":true,"discord":false,"search_history_v2":true,"lyric_size":1,"close_behavior":"Quit","language":"English","skin":"'"${SKIN:-Glass}"'"}' > "$settings/interface.json"
# Without it every start would open with the release notes.
sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml > "$settings/last-version"
for album in water ferry oda harbor mikro quiet arcade towers hills rain lime ember; do
    for n in {0..9}; do
        ln "$data/silence.ogg" "$home/cache/audio/$album$n.auto.ogg" 2>/dev/null || cp "$data/silence.ogg" "$home/cache/audio/$album$n.auto.ogg"
        echo 2 > "$home/cache/audio/$album$n.auto.fmt"
    done
done

# Cargo keeps the real home. Only the app gets the other one, and no network.
offline='(version 1)(allow default)(deny network-outbound (remote ip))'
app() {
    env HOME="$home" RUSTIFY_CACHE="$home/cache" RUSTIFY_FIXTURE="$data" SPOTIFY_ACCESS_TOKEN=fixture \
        LAB_OUT="${LAB_OUT:-$lab/shots}" sandbox-exec -p "$offline" "$@"
}

case ${1:-} in
walk)
    binary=$(cargo test "${flags[@]}" --no-run --message-format=json | python3 -c '
import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["name"].lower() == "rustify" and m["profile"]["test"]:
        print(m["executable"])' | tail -1)
    test -n "$binary" || { echo "no test binary"; exit 1; }
    cd crates/rustify
    app "$binary" --ignored --nocapture --test-threads=1 "lab::walk::${2:-}"
    ;;
run)
    binary=$(cargo build "${flags[@]}" --message-format=json | python3 -c '
import json, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["name"].lower() == "rustify":
        print(m["executable"])' | tail -1)
    app "$binary"
    ;;
*)
    sed -n '2,8s/^# \{0,1\}//p' "$0"
    exit 2
    ;;
esac
