#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
bin_dir=${1:-"$root/target/debian12/release"}
glibc_min=${KNOX_GLIBC_MIN:-2.35}
name="knox-launcher-${version}-linux-x86_64"
work="$root/dist/linux-package"
pkgroot="$work/pkgroot"

test -x "$bin_dir/knox-launcher" || {
    echo "missing $bin_dir/knox-launcher" >&2
    exit 1
}
test -x "$bin_dir/knox-steam" || {
    echo "missing $bin_dir/knox-steam" >&2
    exit 1
}

rm -rf "$work"
mkdir -p "$pkgroot/usr/bin" \
    "$pkgroot/usr/share/applications" \
    "$pkgroot/usr/share/icons/hicolor/scalable/apps" \
    "$pkgroot/usr/share/metainfo" \
    "$pkgroot/usr/share/doc/knox-launcher" \
    "$pkgroot/usr/share/licenses/knox-launcher"

cp "$bin_dir/knox-launcher" "$bin_dir/knox-steam" "$pkgroot/usr/bin/"
cp assets/knox-logo.svg "$pkgroot/usr/share/icons/hicolor/scalable/apps/knox-launcher.svg"
cp assets/knox-launcher.desktop "$pkgroot/usr/share/applications/knox-launcher.desktop"
cp assets/io.github.furqit.KnoxLauncher.metainfo.xml "$pkgroot/usr/share/metainfo/io.github.furqit.KnoxLauncher.metainfo.xml"
cp LICENSE "$pkgroot/usr/share/doc/knox-launcher/copyright"
cp LICENSE "$pkgroot/usr/share/licenses/knox-launcher/LICENSE"
cp assets/fonts/OFL.txt assets/fonts/APACHE-2.0.txt "$pkgroot/usr/share/doc/knox-launcher/"

mkdir -p "$work/deb/DEBIAN"
cp -a "$pkgroot/usr" "$work/deb/"
cat > "$work/deb/DEBIAN/control" <<EOF
Package: knox-launcher
Version: $version
Section: utils
Priority: optional
Architecture: amd64
Maintainer: Furq <contactfurq@gmail.com>
Depends: libc6 (>= $glibc_min), libxkbcommon0, libxkbcommon-x11-0, libvulkan1, libfontconfig1, libfreetype6, libwayland-client0, libxcb1, libegl1, libgl1, libgles2, xdg-utils, tar, pkexec | policykit-1
Description: Project Zomboid launcher with mod loaders and profiles
 Finds Project Zomboid installs, manages mod lists and profiles, edits
 options.ini and ModOptions.ini, installs Workshop items through Steam, and
 launches the game with one loader.
EOF
dpkg-deb --build --root-owner-group "$work/deb" "$root/dist/$name.deb" >/dev/null

mkdir -p "$work/rpm/SPECS"
cat > "$work/rpm/SPECS/knox-launcher.spec" <<EOF
%global __requires_exclude ^libsteam_api\\.so.*$
Name: knox-launcher
Version: $version
Release: 1%{?dist}
Summary: Project Zomboid launcher with mod loaders and profiles
License: GPL-3.0-only
Packager: Furq <contactfurq@gmail.com>
BuildArch: x86_64
AutoReqProv: yes
Requires: (vulkan-loader or libvulkan1)
Requires: (fontconfig or libfontconfig1)
Requires: (freetype or libfreetype6)
Requires: (libwayland-client or libwayland-client0)
Requires: (libxkbcommon-x11 or libxkbcommon-x11-0)
Requires: (libxcb or libxcb1)
Requires: (mesa-libGL or libGL1)
Requires: (mesa-libEGL or libEGL1)
Requires: (libglvnd-gles or mesa-libGLESv2 or libGLESv2)
Requires: xdg-utils
Requires: tar
Requires: polkit

%description
Finds Project Zomboid installs, manages mod lists and profiles, edits
options.ini and ModOptions.ini, installs Workshop items through Steam, and
launches the game with one loader.

%prep

%build

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}
cp -a %{stage}/. %{buildroot}/

%files
%{_bindir}/knox-launcher
%{_bindir}/knox-steam
%{_datadir}/applications/knox-launcher.desktop
%{_datadir}/icons/hicolor/scalable/apps/knox-launcher.svg
%{_datadir}/metainfo/io.github.furqit.KnoxLauncher.metainfo.xml
%{_datadir}/licenses/knox-launcher/LICENSE
%{_datadir}/doc/knox-launcher/copyright
%{_datadir}/doc/knox-launcher/OFL.txt
%{_datadir}/doc/knox-launcher/APACHE-2.0.txt
EOF
rpmbuild -bb --quiet \
    --define "_topdir $work/rpm" \
    --define "stage $pkgroot" \
    "$work/rpm/SPECS/knox-launcher.spec" >/dev/null
cp "$work/rpm/RPMS/x86_64/"*.rpm "$root/dist/$name.rpm"

rm -rf "$work"

ls -lh "$root/dist/$name.deb" "$root/dist/$name.rpm"
