#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
bin_dir=${1:-"$root/target/debian12/release"}
cache=${XDG_CACHE_HOME:-$HOME/.cache}/knox-launcher
tool=${APPIMAGETOOL:-$cache/appimagetool}
name="knox-launcher-${version}-linux-x86_64"
work="$root/dist/appimage"
appdir="$work/$name.AppDir"

test -x "$bin_dir/knox-launcher" || {
    echo "missing $bin_dir/knox-launcher" >&2
    exit 1
}
test -x "$tool" || {
    echo "missing appimagetool at $tool" >&2
    exit 1
}

rm -rf "$work"
mkdir -p "$appdir/usr/bin" \
    "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/scalable/apps" \
    "$appdir/usr/share/metainfo" \
    "$appdir/usr/share/licenses/knox-launcher"

cp "$bin_dir/knox-launcher" "$bin_dir/knox-steam" "$appdir/usr/bin/"
cp assets/knox-logo.svg "$appdir/usr/share/icons/hicolor/scalable/apps/knox-launcher.svg"
cp assets/knox-logo.svg "$appdir/knox-launcher.svg"
inkscape assets/knox-logo.svg --export-type=png --export-filename="$appdir/.DirIcon.png" --export-width=256 >/dev/null 2>&1
convert "$appdir/.DirIcon.png" -background none -gravity center -extent 256x256 "$appdir/.DirIcon.png"
mv "$appdir/.DirIcon.png" "$appdir/.DirIcon"

cp assets/knox-launcher.desktop "$appdir/usr/share/applications/knox-launcher.desktop"
cp assets/knox-launcher.desktop "$appdir/knox-launcher.desktop"
cp assets/io.github.furqit.KnoxLauncher.metainfo.xml \
    "$appdir/usr/share/metainfo/io.github.furqit.KnoxLauncher.metainfo.xml"
cp LICENSE "$appdir/usr/share/licenses/knox-launcher/LICENSE"
cp assets/fonts/OFL.txt assets/fonts/APACHE-2.0.txt \
    "$appdir/usr/share/licenses/knox-launcher/"

cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
HERE=$(dirname "$(readlink -f "$0")")
exec "$HERE/usr/bin/knox-launcher" "$@"
EOF
chmod +x "$appdir/AppRun"

runtime=$cache/appimage-runtime-x86_64
runtime_sha256=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
if [ ! -f "$runtime" ]; then
    mkdir -p "$cache"
    curl -fsSL -o "$runtime" \
        https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
fi
echo "$runtime_sha256  $runtime" | sha256sum -c - >/dev/null

out="$root/dist/$name.AppImage"
tmp="$root/dist/.$name.AppImage.tmp"
rm -f "$tmp"
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream \
    --runtime-file "$runtime" "$appdir" "$tmp" >/dev/null
mv -f "$tmp" "$out"
rm -rf "$work"

ls -lh "$root/dist/$name.AppImage"
