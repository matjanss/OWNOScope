#!/bin/sh
# Installs, updates or removes OWNO Scope on Linux and FreeBSD.
#   curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh
#   ... | sh -s -- --uninstall
# FreeBSD has no curl of its own: `fetch -qo - <the same address> | sh`.
#
# It installs the release it is attached to: the .deb (apt), .rpm (dnf) or FreeBSD
# package where there is one, else the .tar.gz into /usr/local. It checks the download
# against the release's SHA256SUMS, says what it will do, and uses sudo or doas only to
# install or remove. Settings, calibration and firmware are never touched.
#
# For trying it: OWNOSCOPE_DOWNLOAD=<address of the folder with the packages and
# SHA256SUMS>. OWNOSCOPE_ROOT=<command> is what runs the installing as root (the program's
# window, which has no terminal for a password, gives pkexec).
#
# Everything is in functions and `main` is called on the last line, so that a download
# that was cut off runs nothing.
set -eu

# Filled in by packaging/package.sh.
VERSION='@VERSION@'
REPOSITORY='https://github.com/matjanss/OWNOScope'
# What the .tar.gz install puts there, listed for updating and removing it.
LIST=/usr/local/share/ownoscope/installed-files

say() { printf '%s\n' "$*"; }
fail() { printf 'install.sh: %s\n' "$*" >&2; exit 1; }
have() { command -v "$1" > /dev/null 2>&1; }

usage() {
    say "Installs OWNO Scope, or updates it, on Linux and FreeBSD."
    say "  --tar        install the .tar.gz into /usr/local, not a native package"
    say "  --uninstall  remove OWNO Scope; your settings and data stay"
    say "  --help       this text"
}

# Sets `system` (linux, freebsd), `platform` (as in the file names) and `kind`
# (deb, rpm, pkg, tar).
find_system() {
    machine=$(uname -m)
    case $(uname -s) in
        Linux)
            system=linux
            case $machine in
                x86_64 | amd64) platform=linux-x86_64 ;;
                aarch64 | arm64) platform=linux-aarch64 ;;
                *) fail "there is no package for the processor $machine; build it from source: $REPOSITORY" ;;
            esac
            # A 64-bit kernel may run a 32-bit system, as on some Raspberry Pis.
            [ "$(getconf LONG_BIT 2> /dev/null || echo 64)" = 64 ] ||
                fail "this is a 32-bit system; there are packages for 64-bit systems only"
            if have apt-get && have dpkg; then
                kind=deb
            elif have dnf && [ ! -e /run/ostree-booted ]; then
                kind=rpm
            else
                kind=tar
            fi
            ;;
        FreeBSD)
            system=freebsd
            case $machine in
                amd64 | x86_64) platform=freebsd15-x86_64 ;;
                *) fail "there is no package for FreeBSD on $machine; build it from source: $REPOSITORY" ;;
            esac
            kind=pkg
            ;;
        Darwin) fail "on macOS, download the .zip from $REPOSITORY/releases" ;;
        *) fail "this script is for Linux and FreeBSD; see $REPOSITORY/releases" ;;
    esac
}

# The packages need the C library, or the FreeBSD, they were built with.
check_system() {
    if [ "$system" = freebsd ]; then
        release=$(uname -r)
        case $release in
            15.*) ;;
            *) fail "the packages are for FreeBSD 15, this is $release; build it from source: $REPOSITORY" ;;
        esac
    else
        libc=$(getconf GNU_LIBC_VERSION 2> /dev/null) || libc=
        printf '%s\n' "$libc" | awk '$1 == "glibc" { split($2, v, "."); found = v[1] > 2 || (v[1] == 2 && v[2] >= 35) }
            END { exit !found }' ||
            fail "the packages need glibc 2.35 or newer, this system has ${libc:-another C library}; build it from source: $REPOSITORY"
    fi
}

# Sets what is installed now: `has_package` and `has_tar` (yes or empty).
find_installed() {
    has_package=
    has_tar=
    [ -f "$LIST" ] && has_tar=yes
    case $kind_installed in
        deb) dpkg-query -W -f='${Status}' ownoscope 2> /dev/null | grep -q 'ok installed$' && has_package=yes ;;
        rpm) rpm -q ownoscope > /dev/null 2>&1 && has_package=yes ;;
        pkg) pkg info -e ownoscope > /dev/null 2>&1 && has_package=yes ;;
    esac
    return 0
}

# The kind of native package this system can have installed.
native_kind() {
    if [ "$system" = freebsd ]; then
        echo pkg
    elif have dpkg-query && have apt-get; then
        echo deb
    elif have rpm && have dnf; then
        echo rpm
    else
        echo none
    fi
}

# Sets `root` to the command that runs another as root (empty for root itself).
find_root() {
    root=
    [ "$(id -u)" = 0 ] && return 0
    if [ -n "${OWNOSCOPE_ROOT:-}" ]; then
        root=$OWNOSCOPE_ROOT
        return 0
    fi
    if [ "$system" = freebsd ]; then
        tools="doas sudo"
    else
        tools="sudo doas"
    fi
    for tool in $tools; do
        if have "$tool"; then
            root=$tool
            return 0
        fi
    done
    fail "installing needs root, and there is neither sudo nor doas: run this as root"
}

# download <address> <file>
download() {
    if [ "${1#/}" != "$1" ]; then
        # A folder on this computer (OWNOSCOPE_DOWNLOAD, for trying it).
        cp "$1" "$2"
    elif have curl; then
        curl -fsSL -o "$2" "$1"
    elif have wget; then
        wget -q -O "$2" "$1"
    elif have fetch; then
        fetch -q -o "$2" "$1"
    else
        fail "curl, wget or fetch is needed to download"
    fi
}

checksum() {
    if have sha256sum; then
        sha256sum "$1" | awk '{ print $1 }'
    elif have sha256; then
        sha256 -q "$1"
    else
        fail "sha256sum is needed to check the download"
    fi
}

# Downloads $file into $work and checks it.
fetch_package() {
    say "Downloading $file ..."
    download "$from/SHA256SUMS" "$work/SHA256SUMS" || fail "could not download $from/SHA256SUMS"
    wanted=$(awk -v name="$file" '$2 == name || $2 == "*" name { print $1 }' "$work/SHA256SUMS")
    [ -n "$wanted" ] || fail "the release has no $file (its SHA256SUMS does not list it)"
    download "$from/$file" "$work/$file" || fail "could not download $from/$file"
    [ "$(checksum "$work/$file")" = "$wanted" ] ||
        fail "$file does not match its checksum in SHA256SUMS: nothing was installed"
    say "The checksum matches."
}

# Unpacks the .tar.gz and lays it out in $work/stage as it will be from / on.
stage_tar() {
    mkdir "$work/unpacked"
    tar -C "$work/unpacked" -xzf "$work/$file"
    src="$work/unpacked/ownoscope-$VERSION-$platform"
    [ -f "$src/ownoscope" ] || fail "$file does not hold the program where expected"
    prefix="$work/stage/usr/local"
    doc="$prefix/share/doc/ownoscope"
    icons="$prefix/share/icons/hicolor"
    mkdir -p "$prefix/bin" "$prefix/share/applications" "$doc" \
        "$icons/256x256/apps" "$icons/scalable/apps"
    cp "$src/ownoscope" "$prefix/bin/"
    cp "$src/OWNOScope.desktop" "$prefix/share/applications/"
    cp "$src/ownoscope-256.png" "$icons/256x256/apps/ownoscope.png"
    cp "$src/ownoscope.svg" "$icons/scalable/apps/ownoscope.svg"
    # The manual, in the folder layout its links need.
    for part in README.md LICENSE FONT-LICENSE.txt TODO.md DONE.md TESTPLAN.md \
        docs examples assets tools; do
        [ ! -e "$src/$part" ] || cp -R "$src/$part" "$doc/"
    done
    if [ "$system" = linux ]; then
        mkdir -p "$work/stage/etc/udev/rules.d"
        cp "$src/70-owon-vds1022.rules" "$work/stage/etc/udev/rules.d/"
    else
        mkdir -p "$prefix/etc/devd"
        cp "$src/ownoscope.conf" "$prefix/etc/devd/"
    fi
}

# Run as root: copies the staged files and lists them. $1 the stage, $2 the list.
COPY='
set -eu
umask 022
stage=$1
list=$2
if [ -f "$list" ]; then
    while IFS= read -r path; do rm -f "$path"; done < "$list"
    find /usr/local/share/doc/ownoscope -depth -type d -empty -delete 2> /dev/null || true
fi
mkdir -p "${list%/*}"
(cd "$stage" && find . -type f) | sed "s|^\.||" > "$list"
while IFS= read -r path; do
    mkdir -p "${path%/*}"
    # Removed first: a program that is running cannot be written over.
    rm -f "$path"
    cp "$stage$path" "$path"
    chmod 644 "$path"
done < "$list"
chmod 755 /usr/local/bin/ownoscope
# Desktops that cache their icons look at the folder date.
touch /usr/local/share/icons/hicolor
'

# Run as root: removes what COPY listed. $1 the list.
REMOVE='
set -eu
list=$1
while IFS= read -r path; do rm -f "$path"; done < "$list"
rm -f "$list"
for folder in /usr/local/share/doc/ownoscope "${list%/*}"; do
    [ ! -d "$folder" ] || find "$folder" -depth -type d -empty -delete
done
'

# Makes the USB rule hold, or stop holding, without a restart.
reload_rules() {
    if [ "$system" = freebsd ]; then
        $root service devd restart || say "Could not restart devd: run 'service devd restart' as root."
    elif have udevadm; then
        $root udevadm control --reload-rules || true
        $root udevadm trigger --subsystem-match=usb --attr-match=idVendor=5345 \
            --attr-match=idProduct=1234 || true
    fi
}

remove_tar() {
    $root sh -c "$REMOVE" sh "$LIST"
}

# A menu entry of the user's own (install-desktop-entry.sh) hides the installed one.
warn_old_entry() {
    homes=${HOME:-}
    user=${SUDO_USER:-${DOAS_USER:-}}
    if [ -n "$user" ] && [ "$user" != root ]; then
        # The second field from the end of the user's line in the password file.
        home=$( (getent passwd "$user" || grep "^$user:" /etc/passwd) 2> /dev/null |
            awk -F: 'NR == 1 { print $(NF - 1) }')
        homes="$homes $home"
    fi
    seen=
    for entry in ${XDG_DATA_HOME:+"$XDG_DATA_HOME/applications/OWNOScope.desktop"} \
        $(for home in $homes; do echo "$home/.local/share/applications/OWNOScope.desktop"; done); do
        case " $seen " in *" $entry "*) continue ;; esac
        seen="$seen $entry"
        [ -f "$entry" ] || continue
        say ""
        say "Warning: $entry"
        say "is an older menu entry of your own. It hides the installed one and starts the old"
        say "program. Delete it:  rm '$entry'"
    done
}

warn_other_program() {
    case $kind in
        tar) installed=/usr/local/bin/ownoscope ;;
        pkg) installed=/usr/local/bin/ownoscope ;;
        *) installed=/usr/bin/ownoscope ;;
    esac
    found=$(command -v ownoscope 2> /dev/null) || return 0
    # /bin may be a link to /usr/bin.
    [ "$found" -ef "$installed" ] && return 0
    say ""
    say "Warning: in a terminal 'ownoscope' starts $found,"
    say "not the one just installed ($installed)."
}

do_install() {
    check_system
    case $VERSION in
        @*) fail "this copy has no version filled in: use the one attached to a release" ;;
    esac
    from=${OWNOSCOPE_DOWNLOAD:-$REPOSITORY/releases/download/v$VERSION}
    from=${from%/}
    case $kind in
        deb) file="ownoscope-$VERSION-$platform.deb" ;;
        rpm) file="ownoscope-$VERSION-$platform.rpm" ;;
        pkg) file="ownoscope-$VERSION-$platform.pkg" ;;
        tar) file="ownoscope-$VERSION-$platform.tar.gz" ;;
    esac
    find_installed
    if [ "$kind" = tar ] && [ -n "$has_package" ]; then
        fail "OWNO Scope is installed as a package: remove it first (--uninstall)"
    fi
    find_root

    say "OWNO Scope $VERSION for $platform"
    say "This will:"
    say "  - download $file"
    say "    from $from and check it against SHA256SUMS"
    [ -z "$has_tar" ] || [ "$kind" = tar ] ||
        say "  - remove the earlier install from the .tar.gz in /usr/local"
    case $kind in
        deb) say "  - install it with apt, with the libraries it needs" ;;
        rpm) say "  - install it with dnf, with the libraries it needs" ;;
        pkg) say "  - install it with pkg, with the libraries it needs" ;;
        tar)
            say "  - copy the program, menu entry, icons and manual into /usr/local"
            say "    (libraries are not installed; a desktop normally has them)"
            ;;
    esac
    case $system in
        linux) say "  - let every user open the scope (a udev rule), and reload the rules" ;;
        freebsd) say "  - let every user open the scope (a devd rule), and restart devd" ;;
    esac
    [ -z "$root" ] || say "$root will be used to install, and may ask for your password."
    say ""

    work=$(mktemp -d "${TMPDIR:-/tmp}/ownoscope-install.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    # apt reads the package as its own user.
    chmod 755 "$work"
    fetch_package
    chmod 644 "$work/$file"
    [ "$kind" != tar ] || stage_tar

    # The FreeBSD package puts its files where the .tar.gz's are, so those go first. On
    # Linux they go once the package is in, so that a failure leaves the old install.
    [ -z "$has_tar" ] || [ "$kind" != pkg ] || remove_tar
    # No questions from the package tools: their input is this script.
    case $kind in
        deb) $root env DEBIAN_FRONTEND=noninteractive apt-get install -y --allow-downgrades \
            "$work/$file" < /dev/null ||
            fail "apt could not install it, see above (if packages were not found, run 'sudo apt update' first)" ;;
        rpm) $root dnf install -y "$work/$file" < /dev/null || fail "dnf could not install it, see above" ;;
        pkg) $root env ASSUME_ALWAYS_YES=yes pkg install -y "$work/$file" < /dev/null ||
            fail "pkg could not install it, see above" ;;
        tar) $root sh -c "$COPY" sh "$work/stage" "$LIST" ;;
    esac
    case $kind in
        deb | rpm) [ -z "$has_tar" ] || remove_tar ;;
    esac
    # The Linux packages reload the udev rules themselves.
    case $kind in
        pkg | tar) reload_rules ;;
    esac

    say ""
    say "OWNO Scope $VERSION is installed. Start it from the menu, or with: ownoscope"
    say "Plug the scope in (again). To remove it, run this script with --uninstall."
    warn_old_entry
    warn_other_program
}

do_uninstall() {
    find_installed
    if [ -z "$has_package" ] && [ -z "$has_tar" ]; then
        say "OWNO Scope is not installed (by a package or by this script)."
        warn_old_entry
        return 0
    fi
    find_root
    say "This will remove OWNO Scope${root:+, using $root}."
    say "Your settings, calibration, firmware and files stay."
    if [ -n "$has_package" ]; then
        case $kind_installed in
            deb) $root env DEBIAN_FRONTEND=noninteractive apt-get remove -y ownoscope < /dev/null ;;
            # Without the setting dnf would also remove the libraries, unasked.
            rpm) $root dnf remove -y --setopt=clean_requirements_on_remove=False ownoscope \
                < /dev/null ;;
            pkg) $root pkg delete -y ownoscope < /dev/null ;;
        esac
    fi
    [ -z "$has_tar" ] || remove_tar
    reload_rules
    say ""
    say "OWNO Scope is removed."
    warn_old_entry
}

main() {
    action=do_install
    use_tar=
    for argument in "$@"; do
        case $argument in
            --uninstall) action=do_uninstall ;;
            --tar) use_tar=yes ;;
            --help | -h)
                usage
                return 0
                ;;
            *) fail "unknown option $argument (see --help)" ;;
        esac
    done
    find_system
    kind_installed=$(native_kind)
    [ -z "$use_tar" ] || kind=tar
    $action
}

# In braces, so that a download cut off in this line runs nothing either.
{ main "$@"; }
