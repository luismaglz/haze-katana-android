#!/bin/sh
# Installs Haze Keys for the current user: binary, icon, desktop entry. Re-run to update.
# Works from a git checkout (builds with cargo) and from the release tarball (prebuilt
# `haze-keys` next to this script, no Rust needed).
# Undo: rm ~/.local/bin/haze-keys ~/.local/share/applications/haze-keys.desktop ~/.local/share/icons/hicolor/scalable/apps/haze-keys.svg
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}

if [ -x "$here/haze-keys" ]; then
    bin="$here/haze-keys"
else
    root=$(cd "$here/.." && pwd)
    cargo build --release -p haze-keys --manifest-path "$root/Cargo.toml"
    bin="$root/target/release/haze-keys"
fi
install -Dm755 "$bin" "$HOME/.local/bin/haze-keys"
install -Dm644 "$here/haze-keys.svg" "$data/icons/hicolor/scalable/apps/haze-keys.svg"
install -Dm644 "$here/haze-keys.desktop" "$data/applications/haze-keys.desktop"
# the full path: a launcher does not always have ~/.local/bin in its PATH
sed -i "s|^Exec=haze-keys|Exec=$HOME/.local/bin/haze-keys|" "$data/applications/haze-keys.desktop"
gtk-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
update-desktop-database -q "$data/applications" 2>/dev/null || true
echo "Haze Keys zainstalowany: ~/.local/bin/haze-keys"
