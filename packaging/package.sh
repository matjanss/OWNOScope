#!/bin/sh
# Makes the package of one system from the release build: dist/<name>.zip or .tar.gz.
#   packaging/package.sh <platform>
# linux-x86_64 also writes dist/install.sh (packaging/install.sh with the version).
# Platforms: macos-arm64, linux-x86_64, linux-aarch64, windows-x86_64, freebsd15-x86_64
# Run it on that system, after `cargo build --release`.
set -eu
cd "$(dirname "$0")/.."

platform=${1:?which platform?}
version=$(sh packaging/version.sh)
name="ownoscope-$version-$platform"
out="dist/$name"
program=target/release/ownoscope
case $platform in
    windows-*) program=$program.exe ;;
    macos-* | linux-* | freebsd*) ;;
    *) echo "unknown platform $platform" >&2; exit 1 ;;
esac
[ -f "$program" ] || { echo "no $program: build it first" >&2; exit 1; }
rm -rf "$out"
mkdir -p "$out"

# What every package carries, in the repository's layout so that the manual's links hold.
cp README.md LICENSE TODO.md DONE.md TESTPLAN.md "$out/"
cp -R docs examples "$out/"
mkdir -p "$out/assets/images" "$out/assets/fonts" "$out/tools/siggen"
cp assets/images/logo-wordmark.png assets/images/screenshot.png "$out/assets/images/"
cp assets/fonts/*.txt "$out/assets/fonts/"
cp assets/fonts/Inter-OFL.txt "$out/FONT-LICENSE.txt"
cp tools/siggen/README.md "$out/tools/siggen/"

# Menu entry and icons, for the desktops of Linux and FreeBSD.
desktop() {
    cp packaging/linux/OWNOScope.desktop packaging/linux/ownoscope-256.png "$out/"
    cp packaging/linux/install-desktop-entry.sh "$out/"
    cp assets/images/logo-icon.svg "$out/ownoscope.svg"
}

case $platform in
    macos-*)
        app="$out/OWNO Scope.app"
        mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
        cp "$program" "$app/Contents/MacOS/"
        # The icon in the sizes macOS wants.
        work=$(mktemp -d)
        set_dir="$work/ownoscope.iconset"
        mkdir "$set_dir"
        for size in 16 32 128 256 512; do
            sips -z $size $size assets/images/logo-icon.png \
                --out "$set_dir/icon_${size}x${size}.png" > /dev/null
            double=$((size * 2))
            sips -z $double $double assets/images/logo-icon.png \
                --out "$set_dir/icon_${size}x${size}@2x.png" > /dev/null
        done
        iconutil -c icns "$set_dir" -o "$app/Contents/Resources/ownoscope.icns"
        rm -rf "$work"
        cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>OWNO Scope</string>
  <key>CFBundleIdentifier</key><string>io.github.matjanss.ownoscope</string>
  <key>CFBundleExecutable</key><string>ownoscope</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>ownoscope</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>OWNO Scope can show the sound input (microphone or line in) as a scope trace.</string>
</dict>
</plist>
PLIST
        plutil -lint "$app/Contents/Info.plist"
        # Ad-hoc signature only: macOS asks before the first start.
        codesign --force --sign - "$app"
        codesign --verify --strict "$app"
        (cd dist && ditto -c -k --keepParent "$name" "$name.zip")
        ;;
    linux-*)
        cp "$program" "$out/"
        desktop
        cp packaging/linux/70-owon-vds1022.rules "$out/"
        # The install script of this version, attached to the release once.
        if [ "$platform" = linux-x86_64 ]; then
            sed "s/^VERSION='@VERSION@'\$/VERSION='$version'/" packaging/install.sh > dist/install.sh
            grep -qx "VERSION='$version'" dist/install.sh
        fi
        tar -C dist -czf "dist/$name.tar.gz" "$name"
        ;;
    freebsd*)
        cp "$program" "$out/"
        desktop
        cp packaging/freebsd/ownoscope.conf "$out/"
        tar -C dist -czf "dist/$name.tar.gz" "$name"
        ;;
    windows-*)
        cp "$program" "$out/"
        (cd dist && 7z a "$name.zip" "$name")
        ;;
esac
