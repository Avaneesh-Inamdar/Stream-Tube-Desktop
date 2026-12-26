#!/bin/sh
# Installs Stream Tube for the current user (no root needed).
# Usage: ./install.sh            install
#        ./install.sh --uninstall remove
set -e
here="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)"
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"

if [ "$1" = "--uninstall" ]; then
    rm -f "$bin/streamtube" "$apps/streamtube.desktop" "$icons/streamtube.png"
    echo "Stream Tube removed. Your data is still in ~/.local/share/StreamTube"
    exit 0
fi

mkdir -p "$bin" "$apps" "$icons"
install -m 755 "$here/streamtube" "$bin/streamtube"
install -m 644 "$here/streamtube.png" "$icons/streamtube.png"
# The Exec path is quoted as one argument per the Desktop Entry spec (escape
# double quote, backtick, dollar and backslash inside the quotes), then the
# value is escaped again for the sed replacement (&, | and backslash), so a
# HOME with spaces or shell metacharacters still produces a working launcher.
exec_value=$(printf '%s' "$bin/streamtube" | sed 's/[\\"`$]/\\&/g' | sed 's/[\\&|]/\\&/g')
sed "s|^Exec=streamtube|Exec=\"$exec_value\" %u|" "$here/streamtube.desktop" > "$apps/streamtube.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$apps" >/dev/null 2>&1 || true
# streamtube:// links (the browser userscript) open the app
command -v xdg-mime >/dev/null 2>&1 && xdg-mime default streamtube.desktop x-scheme-handler/streamtube >/dev/null 2>&1 || true

echo "Stream Tube installed to $bin/streamtube"
if ! ldconfig -p 2>/dev/null | grep -q "libmpv\.so"; then
    echo
    echo "Stream Tube plays video through libmpv, which isn't installed yet:"
    echo "  Debian/Ubuntu:  sudo apt install libmpv2   (Ubuntu 22.04: libmpv1)"
    echo "  Fedora:         sudo dnf install mpv-libs"
    echo "  Arch:           sudo pacman -S mpv"
fi
echo "Downloads above 360p use yt-dlp and FFmpeg. Install them with your package manager,"
echo "or let Stream Tube fetch them (Settings -> Downloads)."
