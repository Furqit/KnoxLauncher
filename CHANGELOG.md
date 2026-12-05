# Changelog

## [0.1.0] - 2026-12-06

First public version.

### Features

- Detects Project Zomboid installs from Steam libraries, GOG installs and a manually chosen folder.
- Browses and installs Steam Workshop mods with a relevance-ranked search, pagination and cached thumbnails.
- Shows Workshop mod details, creator names, subscriber counts and clickable description links.
- Manages local and Workshop mods with search, filters, load order, bulk selection and bulk actions.
- Creates named profiles that keep their own mod set and loader, and shares them with a compact code.
- Keeps the active profile in sync with the native default mod list and recovers the previous file if a write fails.
- Imports shared profiles and queues missing Workshop downloads automatically.
- Validates the active set before launch and explains missing, disabled or conflicting mods.
- Installs ZombieBuddy, Avrix or Leaf automatically when a profile or mod needs it, then launches under the right loader.
- Edits `options.ini` and per-mod `ModOptions.ini` entries.
- Checks for signed launcher updates and supports AppImage, deb, rpm, Arch and Windows packages.
- Includes keyboard focus, screen reader labels and high-DPI image loading.
