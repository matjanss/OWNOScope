#!/bin/sh
# Lays out what a native package installs, except the program, under a prefix folder:
#   packaging/stage.sh <prefix> <linux|freebsd>
# <prefix> stands for /usr on Linux and /usr/local on FreeBSD.
set -eu
cd "$(dirname "$0")/.."

prefix=${1:?where to?}
system=${2:?linux or freebsd?}
version=$(sh packaging/version.sh)
doc="$prefix/share/doc/ownoscope"
icons="$prefix/share/icons/hicolor"

rm -rf "$prefix"
mkdir -p "$prefix/share/applications" "$icons/256x256/apps" "$icons/scalable/apps" \
    "$doc/assets/images" "$doc/assets/fonts" "$doc/tools/siggen"

# The menu entry and its icons.
cp packaging/linux/OWNOScope.desktop "$prefix/share/applications/"
cp packaging/linux/ownoscope-256.png "$icons/256x256/apps/ownoscope.png"
cp assets/images/logo-icon.svg "$icons/scalable/apps/ownoscope.svg"

# The manual, in the repository's layout so that its links hold. The lists of work are
# left out, and the links to them lead to the release's copy on GitHub.
cp README.md LICENSE "$doc/"
cp -R docs examples "$doc/"
cp assets/images/logo-wordmark.png assets/images/screenshot.png "$doc/assets/images/"
cp assets/fonts/*.txt "$doc/assets/fonts/"
cp tools/siggen/README.md "$doc/tools/siggen/"
web="https://github.com/matjanss/OWNOScope/blob/v$version"
find "$doc" -name '*.md' | while read -r page; do
    sed -E "s#\]\((\.\./)*(TODO|DONE|TESTPLAN)\.md#]($web/\2.md#g" "$page" > "$page.new"
    mv "$page.new" "$page"
done

# Who may open the scope.
case $system in
    linux)
        mkdir -p "$prefix/lib/udev/rules.d"
        cp packaging/linux/70-owon-vds1022.rules "$prefix/lib/udev/rules.d/"
        ;;
    freebsd)
        mkdir -p "$prefix/etc/devd"
        cp packaging/freebsd/ownoscope.conf "$prefix/etc/devd/"
        ;;
    *) echo "unknown system $system" >&2; exit 1 ;;
esac

# Readable by everyone, whatever the umask of who built it.
chmod -R u=rwX,go=rX "$prefix"
