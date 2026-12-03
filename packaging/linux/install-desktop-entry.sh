#!/bin/sh
# Puts OWNO Scope with its icon into the applications menu of the current user (Linux
# and FreeBSD desktops), and gives its windows that icon (on Wayland there is no other
# way). Run it from the unpacked package, or give the path of the program:
# install-desktop-entry.sh [program]
# Run it again after moving the program.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
program=${1:-$here/ownoscope}
[ -x "$program" ] || { echo "no program at $program: give its path" >&2; exit 1; }
program=$(cd "$(dirname "$program")" && pwd)/$(basename "$program")
data=${XDG_DATA_HOME:-$HOME/.local/share}
mkdir -p "$data/applications" "$data/icons/hicolor/256x256/apps" "$data/icons/hicolor/scalable/apps"
if [ -f "$here/ownoscope-256.png" ]; then
    cp "$here/ownoscope-256.png" "$data/icons/hicolor/256x256/apps/ownoscope.png"
    cp "$here/ownoscope.svg" "$data/icons/hicolor/scalable/apps/ownoscope.svg" 2>/dev/null ||
        cp "$here/../../assets/images/logo-icon.svg" "$data/icons/hicolor/scalable/apps/ownoscope.svg"
else
    echo "the icon files are not beside this script" >&2
    exit 1
fi
# Quoted, as the desktop entry rules ask where a path has spaces.
sed "s|^Exec=.*|Exec=\"$program\"|" "$here/OWNOScope.desktop" > "$data/applications/OWNOScope.desktop"
# Desktops that cache their icons look at the folder's date to see that one was added.
touch "$data/icons/hicolor"
echo "installed: $data/applications/OWNOScope.desktop"
