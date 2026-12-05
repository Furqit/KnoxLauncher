<p align="center">
  <img src="assets/knox-logo.svg" alt="Knox Launcher" width="120">
</p>

<h1 align="center">Knox Launcher</h1>

<p align="center">
  A desktop launcher for Project Zomboid on Windows and Linux. It manages Workshop
  and local mods, jar mods and loaders, then starts the game with the set you pick.
</p>

<p align="center">
  <img src="assets/screenshots/browse.png" alt="Knox Launcher Browse" width="800">
</p>

## What it does

- Finds Project Zomboid in Steam libraries, GOG installs or a folder you choose.
- Browses and installs Steam Workshop mods, with SteamCMD as the fallback.
- Keeps named profiles with their own mod list, loader and load order.
- Edits `options.ini` and per-mod `ModOptions.ini` entries.
- Checks the active set before launch and explains what blocks it.
- Launches under Vanilla, ZombieBuddy, Avrix or Leaf.

## Install

Linux packages come as `.deb`, `.rpm`, Arch `pkg.tar.zst` and AppImage. They
need glibc 2.35 or newer, so the current targets are Arch, Fedora/Nobara,
Debian 12+ and Ubuntu 22.04+. X11 and Wayland sessions are both supported.

Windows ships as one installer,
`knox-launcher-0.1.0-windows-x86_64-setup.exe`, which installs the
launcher and the `knox-steam` helper together.

## Requirements

- Windows 10 version 1703 or newer, or a Linux desktop with Vulkan, fontconfig,
  xkbcommon, xkbcommon-x11 and Wayland or X11.
- Project Zomboid from Steam, GOG or a manual folder.
- Steam running for the Steamworks install path.
- `xdg-utils` to open folders and links, `tar` to install SteamCMD, and
  `polkit` (`pkexec`) to apply package updates. The Linux packages declare all
  three.

## Verify a release

Every release publishes `SHA256SUMS`, `SHA256SUMS.sig` and
`knox-release-pub.pem`. The signature uses the same Ed25519 key that signs the
update manifests:

```sh
openssl pkeyutl -verify -rawin -pubin -inkey knox-release-pub.pem \
  -in SHA256SUMS -sigfile SHA256SUMS.sig
sha256sum -c SHA256SUMS
```

## Run from source

```sh
cargo build --release --features steam,x11
./target/release/knox-launcher
```

Drop `x11` on a Wayland-only build.

Without the `steam` feature, Workshop installs use SteamCMD.
