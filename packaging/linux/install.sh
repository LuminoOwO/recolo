#!/usr/bin/env bash
# Install Recolo for the current user (no root needed), with the `recolo`
# command and `recolo-mcp` in ~/.local/bin.
#
#   ./install.sh               install or update
#   ./install.sh --uninstall   remove (your boards are kept)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
bin_dir="${XDG_BIN_HOME:-$HOME/.local/bin}"
data_home="${XDG_DATA_HOME:-$HOME/.local/share}"
app_dir="$data_home/applications"
lib_dir="$data_home/recolo-app"
icon_dir="$data_home/icons/hicolor"

if [ "${1:-}" = "--uninstall" ]; then
  rm -f "$bin_dir/recolo-app" "$bin_dir/recolo" "$bin_dir/recolo-mcp" "$app_dir/recolo.desktop"
  rm -rf "$lib_dir"
  rm -f "$icon_dir"/{32x32,128x128,256x256,512x512}/apps/recolo-app.png
  echo "Removed Recolo. Your boards are still in $data_home/recolo."
  exit 0
fi

mkdir -p "$bin_dir"
if [ -d "$here/app" ]; then
  rm -rf "$lib_dir"
  mkdir -p "$lib_dir"
  cp -a "$here/app/." "$lib_dir/"
  ln -sfn "$lib_dir/recolo-app" "$bin_dir/recolo-app"
else
  install -Dm755 "$here/recolo-app" "$bin_dir/recolo-app"
fi
install -m755 "$here/bin/recolo" "$here/bin/recolo-mcp" "$bin_dir/"
for size in 32 128 256 512; do
  install -Dm644 "$here/icons/${size}x${size}.png" "$icon_dir/${size}x${size}/apps/recolo-app.png"
done
mkdir -p "$app_dir"
sed "s|^Exec=.*|Exec=$bin_dir/recolo-app|" "$here/recolo.desktop" > "$app_dir/recolo.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$app_dir" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$icon_dir" || true

echo "Installed Recolo (the app, the \`recolo\` command) and recolo-mcp into $bin_dir."
case ":$PATH:" in *":$bin_dir:"*) ;; *) echo "Add $bin_dir to your PATH to use \`recolo\` in a terminal." ;; esac
echo "Let Claude Code use it:  claude mcp add recolo -- $bin_dir/recolo-mcp"
if command -v ldd >/dev/null 2>&1 && ldd "$(readlink -f "$bin_dir/recolo-app")" 2>/dev/null | grep -q "not found"; then
  echo
  echo "⚠ Some system libraries are missing:"
  ldd "$(readlink -f "$bin_dir/recolo-app")" | grep "not found" | sed 's/^/    /'
  echo "  The Chromium build needs GTK 4.14 or newer (Mint 22 / Ubuntu 24.04 have it)."
fi
