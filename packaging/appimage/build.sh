#!/bin/bash
# Build Nevermore as an AppImage, for Linux distributions other than Arch
# (Omarchy and Arch use the package in packaging/arch).
#
#   packaging/appimage/build.sh <version>    e.g. 0.1.5
#
# Expects Qt 6 at $QT_ROOT_DIR (as jurplel/install-qt-action or aqt install
# it), Rust, OpenSSL headers, and the build packages listed in .github/workflows/release.yml.
# Build it on an old distribution (Ubuntu 22.04): an AppImage runs on
# systems with the same or newer glibc.
#
# Built without libmpv (that would bundle a second FFmpeg and much more):
# streams play through Qt Multimedia, which brings its own FFmpeg.
set -euo pipefail

version=${1:?usage: build.sh <version>}
: "${QT_ROOT_DIR:?set QT_ROOT_DIR to the Qt 6 install (its bin/qmake)}"
root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

export NEVERMORE_NO_MPV=1
export PATH="$QT_ROOT_DIR/bin:$PATH"
export QMAKE="$QT_ROOT_DIR/bin/qmake"
cargo build --locked --release -p nevermore

work=target/appimage
rm -rf "$work"
mkdir -p "$work/tools" out

# The deploy tools, pinned and checked.
fetch() {
    local url=$1 sum=$2 file="$work/tools/${1##*/}"
    curl -fsSL --retry 3 -o "$file" "$url"
    echo "$sum  $file" | sha256sum -c --quiet
    chmod +x "$file"
}
fetch https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage \
    c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
fetch https://github.com/linuxdeploy/linuxdeploy-plugin-qt/releases/download/1-alpha-20250213-1/linuxdeploy-plugin-qt-x86_64.AppImage \
    15106be885c1c48a021198e7e1e9a48ce9d02a86dd0a1848f00bdbf3c1c92724

# Containers and CI runners have no FUSE: run the tools unpacked.
export APPIMAGE_EXTRACT_AND_RUN=1
# Which QML modules to bundle: the ones these files import.
export QML_SOURCES_PATHS="$root/crates/nevermore/qml"
# Wayland as well as X11, and offscreen (headless runs).
export EXTRA_PLATFORM_PLUGINS="libqwayland-egl.so;libqwayland-generic.so;libqoffscreen.so"
export EXTRA_QT_MODULES="svg"
export LD_LIBRARY_PATH="$QT_ROOT_DIR/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export LINUXDEPLOY_OUTPUT_VERSION="$version"
export OUTPUT="out/Nevermore-$version-x86_64.AppImage"

# Lets AppImageUpdate and similar tools fetch the next release (they download
# only what changed, using the .zsync file published next to the AppImage).
export LDAI_UPDATE_INFORMATION="gh-releases-zsync|derekross|nevermore|latest|Nevermore-*-x86_64.AppImage.zsync"

cp dist/nevermore.svg "$work/nevermore.svg"
appdir="$work/AppDir"
metainfo=io.github.derekross.nevermore.metainfo.xml
mkdir -p "$appdir/usr/share/metainfo"
sed "s/@VERSION@/$version/; s/@DATE@/$(date -u +%F)/" "dist/$metainfo" > "$appdir/usr/share/metainfo/$metainfo"
"$work/tools/linuxdeploy-x86_64.AppImage" \
    --appdir "$appdir" \
    --executable target/release/nevermore \
    --desktop-file dist/nevermore.desktop \
    --icon-file "$work/nevermore.svg" \
    --plugin qt

# Plugins the Qt plugin leaves out: Qt Multimedia's FFmpeg backend (sound
# and video), and what Wayland windows need to open. Then their libraries
# (Qt's FFmpeg among them), and the AppImage.
extra=()
for d in multimedia wayland-shell-integration wayland-decoration-client wayland-graphics-integration-client; do
    if [ -d "$QT_ROOT_DIR/plugins/$d" ]; then
        mkdir -p "$appdir/usr/plugins/$d"
        cp -a "$QT_ROOT_DIR/plugins/$d/." "$appdir/usr/plugins/$d/"
        for f in "$appdir/usr/plugins/$d"/*.so; do extra+=(--deploy-deps-only "$f"); done
    fi
done
[ -d "$appdir/usr/plugins/multimedia" ] || { echo "Qt Multimedia's plugins are missing"; exit 1; }
"$work/tools/linuxdeploy-x86_64.AppImage" --appdir "$appdir" "${extra[@]}" --output appimage
# The .zsync file is written to the current directory.
mv "${OUTPUT##*/}.zsync" out/

ls -la "$OUTPUT" "$OUTPUT.zsync"
