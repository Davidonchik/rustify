#!/usr/bin/env bash
# Inspect packages produced by this checkout without installing them.
set -euo pipefail
cd "$(dirname "$0")/.."
ver=$(grep '^version = "' Cargo.toml | head -1 | cut -d'"' -f2)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
out="$PWD/dist/linux"
verify() { python3 scripts/licensing.py folder "$1"; }
dpkg-deb -x "$out/rustify_${ver}_amd64.deb" "$work/deb"
verify "$work/deb/usr/share/doc/rustify"
mkdir "$work/rpm" "$work/arch"
rpm2cpio "$out/rustify-$ver-1.x86_64.rpm" | bsdtar -xf - -C "$work/rpm"
verify "$work/rpm/usr/share/doc/rustify"
tar --zstd -xf "$out/rustify-$ver-1-x86_64.pkg.tar.zst" -C "$work/arch"
verify "$work/arch/usr/share/doc/rustify"
tar -xzf "$out/rustify-$ver-linux-x86_64.tar.gz" -C "$work"
verify "$work/rustify-$ver-linux-x86_64"
python3 scripts/licensing.py archive "$out/Rustify-$ver-linux-x86_64"
if [ "${SKIP_APPIMAGE:-0}" != 1 ]; then
    (cd "$work" && "$out/Rustify-$ver-x86_64.AppImage" --appimage-extract >/dev/null)
    verify "$work/squashfs-root/usr/share/doc/rustify"
fi
