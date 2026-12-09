#!/usr/bin/env bash
# Builds mslicer and installs it for the current user with a desktop entry,
# icon and MIME types. Run with --uninstall to remove it again.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin_dir="$HOME/.local/bin"

bin="$bin_dir/mslicer"
desktop="$data/applications/mslicer.desktop"
icon="$data/icons/hicolor/scalable/apps/mslicer.svg"
mime="$data/mime/packages/mslicer-mime.xml"

refresh() {
    update-mime-database "$data/mime" 2>/dev/null || true
    update-desktop-database "$data/applications" 2>/dev/null || true
    gtk-update-icon-cache -q -t "$data/icons/hicolor" 2>/dev/null || true
}

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$bin" "$desktop" "$icon" "$mime"
    refresh
    echo "mslicer uninstalled"
    exit 0
fi

cargo build --release --manifest-path "$root/Cargo.toml" -p mslicer

install -Dm755 "$root/target/release/mslicer" "$bin"
install -Dm644 "$root/dist/icon.svg" "$icon"
install -Dm644 "$root/dist/flatpak/com.connorcode.mslicer-mime.xml" "$mime"
mkdir -p "$(dirname "$desktop")"
sed "s|@BIN@|$bin|" "$root/dist/linux/mslicer.desktop" > "$desktop"
chmod 644 "$desktop"

refresh
echo "mslicer installed to $bin"
