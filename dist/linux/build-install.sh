#!/usr/bin/env bash
# Builds mslicer and installs it for the current user with a desktop entry,
# icon and MIME types.
#
# OPTIONS:
# -u, --uninstall     Uninstalls mslicer
#     --force-x11     Forces running through X11 (XWayland)

set -euo pipefail

install=1
wayland=1

for arg in "$@"; do
  case $arg in
    -u|--uninstall) install=0 ;;
    --force-x11)   wayland=0 ;;
  esac
done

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

if (( install == 0 )) then
    rm -f "$bin" "$desktop" "$icon" "$mime"
    refresh
    echo "mslicer uninstalled"
else
    cargo build --release --manifest-path "$root/Cargo.toml" -p mslicer

    install -Dm755 "$root/target/release/mslicer" "$bin"
    install -Dm644 "$root/dist/icon/icon.svg" "$icon"
    install -Dm644 "$root/dist/linux/mime.xml" "$mime"
    mkdir -p "$(dirname "$desktop")"
    if (( wayland == 0 )) then
        sed -e "s|^Exec=|Exec=env -u WAYLAND_DISPLAY |" "$root/dist/linux/mslicer.desktop" > "$desktop"
    else
        cp "$root/dist/linux/mslicer.desktop" "$desktop"
    fi
    chmod 644 "$desktop"

    refresh
    echo "mslicer installed to $bin"
fi
