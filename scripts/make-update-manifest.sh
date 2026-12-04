#!/usr/bin/env bash
set -euo pipefail

kind=${1:?usage: make-update-manifest.sh KIND VERSION URL SHA256 OUT}
version=${2:?}
url=${3:?}
sha256=${4:?}
out=${5:?}
key=${KNOX_UPDATE_KEY_FILE:?set KNOX_UPDATE_KEY_FILE to the Ed25519 private key}

case "$kind" in
    linux-appimage | linux-deb | linux-rpm | linux-pacman | windows) ;;
    *)
        echo "unknown update kind: $kind" >&2
        exit 2
        ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
manifest="$work/manifest.json"

printf '{"version":"%s","kind":"%s","url":"%s","sha256":"%s"}\n' \
    "$version" "$kind" "$url" "$sha256" > "$manifest"
openssl pkeyutl -sign -inkey "$key" -rawin -in "$manifest" \
    -out "$work/signature.bin"

mkdir -p "$(dirname "$out")"
cp "$manifest" "$out"
od -An -v -tx1 "$work/signature.bin" | tr -d ' \n' > "$out.sig"
printf '\n' >> "$out.sig"

echo "$out"
