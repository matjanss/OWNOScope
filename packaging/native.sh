#!/bin/sh
# Makes the native packages of one system from the release build, into dist/.
#   packaging/native.sh <platform>
# Platforms: linux-x86_64, linux-aarch64 (.deb and .rpm; they need cargo-deb and
# cargo-generate-rpm), freebsd15-x86_64 (.pkg)
# Run it on that system, after `cargo build --release`.
set -eu
cd "$(dirname "$0")/.."

platform=${1:?which platform?}
version=$(sh packaging/version.sh)
name="ownoscope-$version-$platform"
program=target/release/ownoscope
[ -f "$program" ] || { echo "no $program: build it first" >&2; exit 1; }
mkdir -p dist

case $platform in
    linux-*)
        # Where Cargo.toml says the packages' files are.
        sh packaging/stage.sh dist/stage/usr linux
        cargo deb --no-build --output "dist/$name.deb"
        cargo generate-rpm --auto-req builtin --output "dist/$name.rpm"
        ;;
    freebsd*)
        stage=dist/stage
        rm -rf "$stage"
        sh packaging/stage.sh "$stage/usr/local" freebsd
        mkdir -p "$stage/usr/local/bin"
        cp "$program" "$stage/usr/local/bin/"
        chmod 755 "$stage/usr/local/bin/ownoscope"
        strip "$stage/usr/local/bin/ownoscope"
        (cd "$stage/usr/local" && find . -type f | sed 's|^\./||' | sort) > dist/plist
        # The window's libraries are loaded while it runs, so that pkg cannot find
        # them. libusb is part of FreeBSD. ALSA, for the sound output, reaches the sound
        # system through alsa-plugins. dejavu: with fontconfig but no font at all,
        # the window's font thread panics.
        deps="libX11 libXcursor libXi libxcb libxkbcommon wayland libglvnd mesa-libs
            mesa-dri fontconfig dejavu alsa-lib alsa-plugins"
        {
            cat <<MANIFEST
name: ownoscope
version: "$version"
origin: science/ownoscope
comment: "Viewer for the OWON VDS1022 and VDS1022i USB oscilloscopes"
desc: "OWNO Scope shows the traces of the OWON VDS1022 and VDS1022i USB oscilloscopes, with measurements, spectrum, protocol decoding and more."
maintainer: "77330282+matjanss@users.noreply.github.com"
www: "https://github.com/matjanss/OWNOScope"
prefix: /usr/local
categories: [science]
licenselogic: single
licenses: [MIT]
messages: [
  { type: install, message: "To let every user open the scope, run 'service devd restart' as root, then plug the scope in (again)." }
]
deps: {
MANIFEST
            for dep in $deps; do
                pkg rquery '  %n: { origin: "%o", version: "%v" }' "$dep" | grep . ||
                    { echo "$dep is not in the package catalogue" >&2; exit 1; }
            done
            echo "}"
        } > dist/manifest
        pkg create -M dist/manifest -p dist/plist -r "$stage" -o dist
        mv "dist/ownoscope-$version.pkg" "dist/$name.pkg"
        rm dist/manifest dist/plist
        ;;
    *) echo "unknown platform $platform" >&2; exit 1 ;;
esac
