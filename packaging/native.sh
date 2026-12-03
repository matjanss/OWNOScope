#!/bin/sh
# Makes the native packages of one system from the release build, into dist/.
#   packaging/native.sh <platform>
# Platforms: linux-x86_64, linux-aarch64 (.deb, needs cargo-deb)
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
        ;;
    *) echo "unknown platform $platform" >&2; exit 1 ;;
esac
