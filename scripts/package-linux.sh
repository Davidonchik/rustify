#!/bin/bash
# Builds Linux release assets (deb, rpm, Arch package, AppImage, tar.gz and a
# raw binary for the in-app updater). Works on Ubuntu/Debian runners.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep '^version = "' "$ROOT/Cargo.toml" | head -1 | cut -d'"' -f2)}"
GLIBC_MIN="${GLIBC_MIN:-2.39}"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
BIN="${1:-$TARGET/release/Rustify}"
CLI="${2:-$TARGET/release/rustify-cli}"
OUT="${OUT:-$ROOT/dist/linux}"

test -f "$BIN" || { echo "missing binary: $BIN"; exit 1; }
test -f "$CLI" || { echo "missing CLI: $CLI"; exit 1; }
mkdir -p "$OUT"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
COMMON="$WORK/common"
mkdir -p "$COMMON/usr/bin" "$COMMON/usr/share/applications" \
         "$COMMON/usr/share/icons/hicolor/512x512/apps" \
         "$COMMON/usr/share/doc/rustify"

install -m 755 "$BIN" "$COMMON/usr/bin/Rustify"
install -m 755 "$CLI" "$COMMON/usr/bin/rustify-cli"
strip --strip-unneeded "$COMMON/usr/bin/Rustify" "$COMMON/usr/bin/rustify-cli" 2>/dev/null || true
install -m 755 "$COMMON/usr/bin/Rustify" "$OUT/Rustify-${VERSION}-linux-x86_64"
install -m 644 "$ROOT/assets/rustify_logo.png" "$COMMON/usr/share/icons/hicolor/512x512/apps/rustify.png"
install -m 644 "$ROOT/README.md" "$COMMON/usr/share/doc/rustify/README.md"
install -m 644 "$ROOT/LINUX.md" "$COMMON/usr/share/doc/rustify/LINUX.md"
install -m 644 "$ROOT/LICENSE" "$COMMON/usr/share/doc/rustify/LICENSE"
if [ -f "$ROOT/crates/rustify-core/src/playplay/data/NOTICE.md" ]; then
    install -m 644 "$ROOT/crates/rustify-core/src/playplay/data/NOTICE.md" "$COMMON/usr/share/doc/rustify/PLAYPLAY_NOTICE.md"
fi

cat > "$COMMON/usr/share/applications/rustify.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Rustify
GenericName=Music Player
Comment=Independent Spotify client
Exec=Rustify
Icon=rustify
Terminal=false
Categories=AudioVideo;Audio;Player;
Keywords=music;spotify;player;streaming;
StartupNotify=true
EOF

cat > "$COMMON/usr/share/doc/rustify/copyright" <<EOF
Rustify ${VERSION}
Copyright (c) 2026 Rustify contributors

MIT License (full text in /usr/share/doc/rustify/LICENSE)

Third-party notices:
The compiled binary embeds PlayPlay clean-room resources derived from
SpotiRip-Lossless (https://github.com/mcbabel/SpotiRip-Lossless), licensed
CC BY-NC-SA 4.0 (https://creativecommons.org/licenses/by-nc-sa/4.0/).
See PLAYPLAY_NOTICE.md.
EOF

# Debian / Ubuntu
cp -a "$COMMON" "$WORK/deb"
mkdir -p "$WORK/deb/DEBIAN"
SIZE=$(du -sk "$COMMON" | cut -f1)
cat > "$WORK/deb/DEBIAN/control" <<EOF
Package: rustify
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: amd64
Maintainer: Rustify <rustify@localhost>
Installed-Size: ${SIZE}
Depends: libc6 (>= ${GLIBC_MIN}), libasound2t64, libssl3t64, libgcc-s1, libzstd1, zlib1g, libxkbcommon0, libx11-6, libwayland-client0, libvulkan1
Recommends: xdg-utils, zenity | kdialog, mesa-vulkan-drivers
Description: Independent Spotify client with Liquid Glass UI
 Rustify is a native Spotify client built in Rust with its own playback engine.
 It supports browsing, search, library, playlists, queue/autoplay, lyrics,
 equalizer with effects, local files and Discord Rich Presence.
EOF
dpkg-deb --build --root-owner-group "$WORK/deb" "$OUT/rustify_${VERSION}_amd64.deb" >/dev/null

# RPM
mkdir -p "$WORK/rpm-src/rustify-${VERSION}" "$WORK/rpmbuild/SPECS" "$WORK/rpmbuild/SOURCES"
cp -a "$COMMON/." "$WORK/rpm-src/rustify-${VERSION}/"
tar -C "$WORK/rpm-src" -czf "$WORK/rpmbuild/SOURCES/rustify-${VERSION}.tar.gz" "rustify-${VERSION}"
cat > "$WORK/rpmbuild/SPECS/rustify.spec" <<EOF
%global debug_package %{nil}
Name: rustify
Version: ${VERSION}
Release: 1
Summary: Independent Spotify client with Liquid Glass UI
License: MIT AND CC-BY-NC-SA-4.0
BuildArch: x86_64
Source0: %{name}-%{version}.tar.gz
Requires: glibc >= ${GLIBC_MIN}, alsa-lib, openssl-libs, libgcc, zstd, zlib, libxkbcommon, libX11, wayland-client, vulkan-loader
%description
Rustify is a native Spotify client built in Rust with its own playback engine.
It supports browsing, search, library, playlists, queue/autoplay, lyrics,
equalizer with effects, local files and Discord Rich Presence.
%prep
%setup -q
%build
%install
mkdir -p %{buildroot}/usr/bin %{buildroot}/usr/share/applications %{buildroot}/usr/share/icons/hicolor/512x512/apps %{buildroot}/usr/share/doc/rustify
install -m 0755 usr/bin/Rustify %{buildroot}/usr/bin/Rustify
install -m 0755 usr/bin/rustify-cli %{buildroot}/usr/bin/rustify-cli
install -m 0644 usr/share/applications/rustify.desktop %{buildroot}/usr/share/applications/rustify.desktop
install -m 0644 usr/share/icons/hicolor/512x512/apps/rustify.png %{buildroot}/usr/share/icons/hicolor/512x512/apps/rustify.png
cp -a usr/share/doc/rustify/. %{buildroot}/usr/share/doc/rustify/
%files
/usr/bin/Rustify
/usr/bin/rustify-cli
/usr/share/applications/rustify.desktop
/usr/share/icons/hicolor/512x512/apps/rustify.png
/usr/share/doc/rustify
%changelog
* Sun Dec 20 2026 Rustify <rustify@localhost> - ${VERSION}-1
- Rustify ${VERSION}
EOF
rpmbuild --define "_topdir $WORK/rpmbuild" -bb "$WORK/rpmbuild/SPECS/rustify.spec" > "$WORK/rpmbuild.log" 2>&1 || { tail -60 "$WORK/rpmbuild.log"; exit 1; }
cp "$(find "$WORK/rpmbuild/RPMS" -name '*.rpm' | head -1)" "$OUT/rustify-${VERSION}-1.x86_64.rpm"

# Portable tar.gz
mkdir -p "$WORK/tar/rustify-${VERSION}-linux-x86_64"
cp "$COMMON/usr/bin/Rustify" "$COMMON/usr/bin/rustify-cli" "$ROOT/assets/rustify_logo.png" \
   "$ROOT/README.md" "$ROOT/LINUX.md" "$ROOT/LICENSE" "$COMMON/usr/share/doc/rustify/copyright" \
   "$WORK/tar/rustify-${VERSION}-linux-x86_64/"
if [ -f "$COMMON/usr/share/doc/rustify/PLAYPLAY_NOTICE.md" ]; then
    cp "$COMMON/usr/share/doc/rustify/PLAYPLAY_NOTICE.md" "$WORK/tar/rustify-${VERSION}-linux-x86_64/"
fi
cat > "$WORK/tar/rustify-${VERSION}-linux-x86_64/install.sh" <<'EOF'
#!/bin/sh
set -eu
DIR="$(cd "$(dirname "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
DATA="${XDG_DATA_HOME:-$PREFIX/share}"
mkdir -p "$BIN" "$DATA/applications" "$DATA/icons/hicolor/512x512/apps"
install -m 755 "$DIR/Rustify" "$BIN/Rustify"
install -m 755 "$DIR/rustify-cli" "$BIN/rustify-cli"
install -m 644 "$DIR/rustify_logo.png" "$DATA/icons/hicolor/512x512/apps/rustify.png"
cat > "$DATA/applications/rustify.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Rustify
Comment=Independent Spotify client
Exec="$BIN/Rustify"
Icon=rustify
Terminal=false
Categories=AudioVideo;Audio;Player;
StartupNotify=true
DESKTOP
chmod 644 "$DATA/applications/rustify.desktop"
echo "Installed: $BIN/Rustify"
EOF
chmod 755 "$WORK/tar/rustify-${VERSION}-linux-x86_64/Rustify" "$WORK/tar/rustify-${VERSION}-linux-x86_64/rustify-cli" "$WORK/tar/rustify-${VERSION}-linux-x86_64/install.sh"
tar -C "$WORK/tar" -czf "$OUT/rustify-${VERSION}-linux-x86_64.tar.gz" "rustify-${VERSION}-linux-x86_64"

# AppImage
APPDIR="$WORK/AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/512x512/apps" "$APPDIR/usr/share/doc/rustify"
cp -a "$COMMON/." "$APPDIR/"
cp "$COMMON/usr/share/applications/rustify.desktop" "$APPDIR/rustify.desktop"
cp "$ROOT/assets/rustify_logo.png" "$APPDIR/rustify.png"
cp "$ROOT/assets/rustify_logo.png" "$APPDIR/.DirIcon"
printf '#!/bin/sh\nset -e\nHERE="$(dirname "$(readlink -f "$0")")"\nexec "$HERE/usr/bin/Rustify" "$@"\n' > "$APPDIR/AppRun"
chmod 755 "$APPDIR/AppRun"
TOOLS="${TOOLS:-$ROOT/dist/.cache-tools}"
mkdir -p "$TOOLS"
# Fixed versions with known checksums: the tool runs during the release build and
# the runtime becomes part of every AppImage.
fetch_tool() {
    file="$1" url="$2" sum="$3"
    if ! echo "$sum  $file" | sha256sum -c --status 2>/dev/null; then
        curl -L --fail --retry 3 -m 180 -o "$file" "$url"
        echo "$sum  $file" | sha256sum -c -
    fi
}
if [ -z "${APPIMAGETOOL:-}" ]; then
    APPIMAGETOOL="$TOOLS/appimagetool-1.9.1-x86_64.AppImage"
    fetch_tool "$APPIMAGETOOL" \
        "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" \
        ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    chmod +x "$APPIMAGETOOL"
fi
RUNTIME="$TOOLS/runtime-20251108-x86_64"
fetch_tool "$RUNTIME" \
    "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64" \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream --runtime-file "$RUNTIME" "$APPDIR" "$OUT/Rustify-${VERSION}-x86_64.AppImage" > "$WORK/appimagetool.log" 2>&1 || { cat "$WORK/appimagetool.log"; exit 1; }

# Arch Linux
AROOT="$WORK/arch"
mkdir -p "$AROOT/usr/bin" "$AROOT/usr/share/applications" "$AROOT/usr/share/icons/hicolor/512x512/apps" "$AROOT/usr/share/doc/rustify"
cp "$COMMON/usr/bin/Rustify" "$COMMON/usr/bin/rustify-cli" "$AROOT/usr/bin/"
cp "$COMMON/usr/share/applications/rustify.desktop" "$AROOT/usr/share/applications/"
cp "$COMMON/usr/share/icons/hicolor/512x512/apps/rustify.png" "$AROOT/usr/share/icons/hicolor/512x512/apps/"
cp -a "$COMMON/usr/share/doc/rustify/." "$AROOT/usr/share/doc/rustify/"
BUILDDATE=$(date +%s)
SIZE=$(du -sb "$AROOT" | cut -f1)
cat > "$AROOT/.PKGINFO" <<EOF
# Generated by package script
pkgname = rustify
pkgbase = rustify
pkgver = ${VERSION}-1
pkgdesc = Independent Spotify client with Liquid Glass UI
builddate = ${BUILDDATE}
packager = Rustify <rustify@localhost>
size = ${SIZE}
arch = x86_64
license = MIT
license = CC-BY-NC-SA-4.0
depend = glibc>=${GLIBC_MIN}
depend = alsa-lib
depend = openssl
depend = gcc-libs
depend = zstd
depend = zlib
depend = libxkbcommon
depend = libx11
depend = wayland
depend = vulkan-icd-loader
optdepend = xdg-utils: open links in browser
optdepend = zenity: folder picker
optdepend = kdialog: folder picker
optdepend = mesa: software Vulkan fallback
EOF
cat > "$AROOT/.BUILDINFO" <<EOF
format = 2
pkgname = rustify
pkgbase = rustify
pkgver = ${VERSION}-1
pkgarch = x86_64
packager = Rustify <rustify@localhost>
builddate = ${BUILDDATE}
builddir = /build
EOF
(cd "$AROOT" && LC_ALL=C.UTF-8 bsdtar --format=mtree --options='!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' --uid 0 --gid 0 -czf "$WORK/mtree" .)
mv "$WORK/mtree" "$AROOT/.MTREE"
tar --zstd --numeric-owner --owner=0 --group=0 -cf "$OUT/rustify-${VERSION}-1-x86_64.pkg.tar.zst" -C "$AROOT" .PKGINFO .BUILDINFO .MTREE usr

(
  cd "$OUT"
  sha256sum "rustify_${VERSION}_amd64.deb" \
            "rustify-${VERSION}-1.x86_64.rpm" \
            "rustify-${VERSION}-1-x86_64.pkg.tar.zst" \
            "rustify-${VERSION}-linux-x86_64.tar.gz" \
            "Rustify-${VERSION}-x86_64.AppImage" \
            "Rustify-${VERSION}-linux-x86_64" > SHA256SUMS.txt
)
ls -lh "$OUT" | tail -12
