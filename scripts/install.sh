#!/usr/bin/env bash

# Build and install Fyndyr from this checkout without a package.

set -euo pipefail

# Shown in the About window; empty when this is not a git checkout.
# Looked up before we cd, from this repo (the script lives in scripts/).
export FYNDYR_GIT_COMMIT="$(git rev-parse --short=7 HEAD 2>/dev/null || true)"

# cargo writes target/ next to Cargo.toml
# The script lives in scripts/, so stay in the parent or `target/release/fyndyr`
# (and assets/) will not exist.

cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")/.."
PREFIX="${PREFIX:-/usr/local}"

# Use sudo only when PREFIX isn't writable (a test install into a temp
# folder must not ask for a password or touch system files)
probe="$PREFIX"
while [[ ! -e "$probe" ]]; do probe="$(dirname "$probe")"; done
if [[ -w "$probe" ]]; then as_root=(); else as_root=(sudo); fi

# --locked builds exactly the versions in Cargo.lock (and the pinned iced),
# and cargo rebuilds whatever changed, so nothing is cleaned or updated first
echo "Building release..."
cargo build --release --locked

echo "Installing to $PREFIX..."
"${as_root[@]}" install -Dm755 target/release/fyndyr "$PREFIX/bin/fyndyr"
"${as_root[@]}" install -Dm644 assets/fyndyr.desktop "$PREFIX/share/applications/fyndyr.desktop"
"${as_root[@]}" install -Dm644 assets/icons/fyndyr.svg "$PREFIX/share/icons/hicolor/scalable/apps/fyndyr.svg"

# Refresh the icon and menu caches (pacman hooks do this for packages)

command -v gtk-update-icon-cache >/dev/null && "${as_root[@]}" gtk-update-icon-cache -qtf "$PREFIX/share/icons/hicolor" || true
command -v update-desktop-database >/dev/null && "${as_root[@]}" update-desktop-database -q "$PREFIX/share/applications" || true

echo "Done! Run: fyndyr"
