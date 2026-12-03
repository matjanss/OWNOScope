#!/bin/sh
# Prints the version in Cargo.toml. With a tag as argument, fails unless it names that
# version.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
if [ -n "${1:-}" ] && [ "v$version" != "$1" ]; then
    echo "tag $1, but Cargo.toml says $version" >&2
    exit 1
fi
echo "$version"
