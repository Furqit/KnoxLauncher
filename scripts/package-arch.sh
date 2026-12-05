#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
bin_dir=${1:-"$root/target/debian12/release"}
work="$root/dist/arch-package"
name="knox-launcher-${version}-linux-x86_64"

test -x "$bin_dir/knox-launcher" || {
    echo "missing $bin_dir/knox-launcher" >&2
    exit 1
}
test -x "$bin_dir/knox-steam" || {
    echo "missing $bin_dir/knox-steam" >&2
    exit 1
}

if [ -n "${KNOX_CONTAINER_RUNNER:-}" ]; then
    runner=$KNOX_CONTAINER_RUNNER
elif command -v podman >/dev/null 2>&1; then
    runner=podman
elif command -v docker >/dev/null 2>&1; then
    runner=docker
else
    echo "podman or docker is required" >&2
    exit 1
fi

suffix=:Z
if [ "$runner" = docker ]; then
    suffix=
fi

host_uid=$(id -u)
host_gid=$(id -g)

rm -rf "$work"
mkdir -p "$work"
cp "$bin_dir/knox-launcher" "$bin_dir/knox-steam" "$work/"
cp assets/knox-logo.svg "$work/knox-launcher.svg"
cp assets/knox-launcher.desktop "$work/knox-launcher.desktop"
cp assets/io.github.furqit.KnoxLauncher.metainfo.xml "$work/io.github.furqit.KnoxLauncher.metainfo.xml"
cp LICENSE "$work/LICENSE"
cp assets/fonts/OFL.txt "$work/OFL.txt"
cp assets/fonts/APACHE-2.0.txt "$work/APACHE-2.0.txt"

cat > "$work/PKGBUILD" <<EOF
pkgname=knox-launcher
pkgver=${version}
pkgrel=1
pkgdesc="Project Zomboid launcher with mod loaders and profiles"
arch=('x86_64')
url='https://github.com/Furqit/KnoxLauncher'
license=('GPL-3.0-only')
depends=('glibc' 'fontconfig' 'freetype2' 'libxkbcommon' 'wayland' 'libxcb' 'libglvnd' 'mesa' 'vulkan-icd-loader' 'xdg-utils' 'tar' 'polkit')
options=('!debug' '!strip')

package() {
    install -Dm755 "\$startdir/knox-launcher" "\$pkgdir/usr/bin/knox-launcher"
    install -Dm755 "\$startdir/knox-steam" "\$pkgdir/usr/bin/knox-steam"
    install -Dm644 "\$startdir/knox-launcher.desktop" "\$pkgdir/usr/share/applications/knox-launcher.desktop"
    install -Dm644 "\$startdir/io.github.furqit.KnoxLauncher.metainfo.xml" "\$pkgdir/usr/share/metainfo/io.github.furqit.KnoxLauncher.metainfo.xml"
    install -Dm644 "\$startdir/knox-launcher.svg" "\$pkgdir/usr/share/icons/hicolor/scalable/apps/knox-launcher.svg"
    install -Dm644 "\$startdir/LICENSE" "\$pkgdir/usr/share/licenses/knox-launcher/LICENSE"
    install -Dm644 "\$startdir/OFL.txt" "\$pkgdir/usr/share/licenses/knox-launcher/OFL.txt"
    install -Dm644 "\$startdir/APACHE-2.0.txt" "\$pkgdir/usr/share/licenses/knox-launcher/APACHE-2.0.txt"
}
EOF

image=knox-launcher-arch
if ! "$runner" image inspect "$image" >/dev/null 2>&1; then
    "$runner" build -t "$image" - <<'EOF'
FROM docker.io/library/archlinux:latest@sha256:2c5ac1ad1892a11f26b77c0de62d15556ab4b11e97c166db9706f13e35ab77a7
RUN pacman -Syu --noconfirm --needed base-devel
EOF
fi

"$runner" run --rm \
    -e HOST_UID="$host_uid" \
    -e HOST_GID="$host_gid" \
    -v "$work:/work$suffix" \
    -w /work \
    "$image" \
    bash -lc '
        set -e
        useradd -m builder
        chown -R builder:builder /work
        su builder -c "makepkg -f --nodeps --noconfirm"
        chown -R "$HOST_UID:$HOST_GID" /work
    '

pkg="$work/knox-launcher-${version}-1-x86_64.pkg.tar.zst"
if [ "$runner" = podman ]; then
    podman unshare chown -R 0:0 "$work" 2>/dev/null || true
fi
test -f "$pkg" || {
    echo "makepkg produced no package" >&2
    exit 1
}
mv "$pkg" "$root/dist/$name.pkg.tar.zst"
rm -rf "$work"
ls -lh "$root/dist/$name.pkg.tar.zst"
