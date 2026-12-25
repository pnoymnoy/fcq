#!/bin/bash
# Linux release: dist/fcq-<version>-linux-x86_64.AppImage. CI runs it.
# Needs Qt's official binaries (qmake on PATH), rustc, Clang and lld matching rustc's LLVM major
# version, the -dev packages build.rs lists, curl and file. FCQ_FEATURES=dev: a test build for the
# mock server. FCQ_FEATURES=typing-opens-pm: the build with that option. Build on Ubuntu 24.04
# (glibc 2.39) so it runs there and on anything newer.
set -euo pipefail
cd "$(dirname "$0")/.."
. packaging/pins.env
# fetch <url> <sha256> <file>
fetch() {
    curl -fsSL --retry 3 -o "$3" "$1"
    echo "$2  $3" | sha256sum -c --quiet - || { echo "$1 isn't the pinned file" >&2; exit 1; }
}

arch=$(uname -m)
[ "$arch" = x86_64 ] || { echo "x86_64 only" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
releases=$(sed -n 's/^pub const RELEASES: &str = "\(.*\)";/\1/p' core/src/branding.rs)
# Cross-language LTO: Clang's LLVM has to match rustc's.
llvm=$(rustc -vV | sed -n 's/^LLVM version: \([0-9]*\).*/\1/p')
export CC=clang-$llvm CXX=clang++-$llvm
flags="-flto -march=x86-64-v2"
rustflags="-Clinker=$CC -Clink-arg=-fuse-ld=lld -Clinker-plugin-lto -Ctarget-cpu=x86-64-v2"
export CFLAGS=$flags CXXFLAGS=$flags RUSTFLAGS=$rustflags
cargo build --locked --profile dist -p fcq ${FCQ_FEATURES:+--features "$FCQ_FEATURES"}

rm -rf dist
app=dist/AppDir
mkdir -p "$app/usr/bin/tools"
cp "${CARGO_TARGET_DIR:-target}/dist/fcq" "$app/usr/bin/"
# Symbols in a separate file for crash reports.
debug=dist/fcq-$version-linux-$arch.debug
objcopy --only-keep-debug "$app/usr/bin/fcq" "$debug"
objcopy --strip-all --add-gnu-debuglink="$debug" "$app/usr/bin/fcq"
# gallery-dl's standalone dev build (yt-dlp inside), for previews.
gdl=https://github.com/gdl-org/builds/releases/tag/$GDL_TAG
fetch "${gdl/\/tag\///download/}/gallery-dl_linux" "$GDL_LINUX_SHA256" "$app/usr/bin/tools/gallery-dl"
chmod +x "$app"/usr/bin/tools/*
lic=$app/usr/bin/licenses
cp -r packaging/licenses "$lic"
python3 -I packaging/licenses.py "$lic/rust-crates.txt"
cp LICENSE "$lic/LICENSE.txt"
echo "tools/gallery-dl is the build at $gdl" > "$lic/gallery-dl.txt"

# Extract-and-run: CI has no FUSE.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ld=https://github.com/linuxdeploy
fetch "$ld/linuxdeploy/releases/download/$LINUXDEPLOY_TAG/linuxdeploy-$arch.AppImage" "$LINUXDEPLOY_SHA256" "$tmp/linuxdeploy"
fetch "$ld/linuxdeploy-plugin-qt/releases/download/$LINUXDEPLOY_QT_TAG/linuxdeploy-plugin-qt-$arch.AppImage" "$LINUXDEPLOY_QT_SHA256" "$tmp/linuxdeploy-plugin-qt"
fetch "$ld/linuxdeploy-plugin-appimage/releases/download/$LINUXDEPLOY_APPIMAGE_TAG/linuxdeploy-plugin-appimage-$arch.AppImage" "$LINUXDEPLOY_APPIMAGE_SHA256" "$tmp/linuxdeploy-plugin-appimage"
chmod +x "$tmp"/linuxdeploy*
export APPIMAGE_EXTRACT_AND_RUN=1 PATH="$tmp:$PATH"
export QMAKE=$(command -v qmake6 || command -v qmake) QML_SOURCES_PATHS=$PWD/app/qml
# Qt's SBOMs, for its licenses.
mkdir "$lic/qt"
cp "$("$QMAKE" -query QT_INSTALL_PREFIX)"/sbom/*[0-9].spdx "$lic/qt/"
# The Qt plugin skips wayland-egl, and Qt Quick can't draw on Wayland without it.
export EXTRA_PLATFORM_PLUGINS=libqwayland.so
egl=usr/plugins/wayland-graphics-integration-client
mkdir -p "$app/$egl"
cp "$("$QMAKE" -query QT_INSTALL_PLUGINS)/wayland-graphics-integration-client/libqt-plugin-wayland-egl.so" "$app/$egl/"
# Or the SVG icon engine is missing and no SVG theme icons load.
export EXTRA_QT_MODULES=svg
# Qt's GTK theme, so XFCE and co. get their theme's colors. Without GTK: it uses the desktop's.
mkdir -p "$app/usr/plugins/platformthemes"
cp "$("$QMAKE" -query QT_INSTALL_PLUGINS)/platformthemes/libqgtk3.so" "$app/usr/plugins/platformthemes/"
# The system's GLib: the desktop's GTK needs it, and only its GIO finds dconf.
export LINUXDEPLOY_EXCLUDED_LIBRARIES='libglib-2.0.so*;libgobject-2.0.so*;libgio-2.0.so*;libgmodule-2.0.so*;libgthread-2.0.so*'
# Every icon size. 16 and 22 are the small Q.
icons=$app/usr/share/icons/hicolor
for size in 16 22 32 48 64 256; do
    mkdir -p "$icons/${size}x$size/apps"
    cp app/icons/fcq-$size.png "$icons/${size}x$size/apps/io.github.pnoymnoy.fcq.png"
done
mkdir -p "$icons/16x16@2/apps" "$icons/22x22@2/apps"
cp app/icons/fcq-small-32.png "$icons/16x16@2/apps/io.github.pnoymnoy.fcq.png"
cp app/icons/fcq-small-44.png "$icons/22x22@2/apps/io.github.pnoymnoy.fcq.png"
cp app/icons/fcq-256.png "$tmp/io.github.pnoymnoy.fcq.png"
cd dist
linuxdeploy --appdir AppDir --plugin qt --executable AppDir/usr/bin/fcq --deploy-deps-only "AppDir/$egl" \
    --desktop-file ../app/io.github.pnoymnoy.fcq.desktop --icon-file "$tmp/io.github.pnoymnoy.fcq.png"

! ls AppDir/usr/lib/libglib-2.0.so* 2>/dev/null || { echo "GLib was bundled" >&2; exit 1; }
# Copyright files of the Ubuntu packages we bundled libraries from.
mkdir "AppDir/usr/bin/licenses/system"
for lib in AppDir/usr/lib/*.so*; do
    pkg=$(dpkg -S "*/${lib##*/}" 2>/dev/null | head -1 | cut -d: -f1) || continue
    cp "/usr/share/doc/$pkg/copyright" "AppDir/usr/bin/licenses/system/$pkg.txt"
done
# Nothing bundled may need a newer glibc than 2.39 (gallery-dl checks its own).
newest=$(find AppDir -type f -not -path '*/tools/*' -exec sh -c 'file -b "$1" | grep -q "^ELF" && objdump -T "$1"' _ {} \; 2>/dev/null |
    grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
echo "newest glibc symbol needed: $newest"
[ "$(printf '%s\nGLIBC_2.39\n' "$newest" | sort -V | tail -1)" = GLIBC_2.39 ] || { echo "needs a newer glibc than 2.39" >&2; exit 1; }

# linuxdeploy's packing step would make the 64 px icon the AppImage's. This keeps the 256.
ln -sf usr/share/icons/hicolor/256x256/apps/io.github.pnoymnoy.fcq.png AppDir/io.github.pnoymnoy.fcq.png
ln -sf io.github.pnoymnoy.fcq.png AppDir/.DirIcon
fetch "https://github.com/AppImage/type2-runtime/releases/download/$TYPE2_RUNTIME_TAG/runtime-$arch" "$TYPE2_RUNTIME_SHA256" "$tmp/runtime"

[ -n "${FCQ_FEATURES:-}" ] || [ -z "$releases" ] || export LDAI_UPDATE_INFORMATION="gh-releases-zsync|${releases%/*}|${releases#*/}|latest|fcq-*-linux-$arch.AppImage.zsync"
LDAI_OUTPUT="fcq-$version-linux-$arch.AppImage" LDAI_RUNTIME_FILE=$tmp/runtime ARCH=$arch linuxdeploy-plugin-appimage --appdir AppDir
rm -rf AppDir
