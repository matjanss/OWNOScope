# Installation

[Manual](README.md) › Installation

Setting up takes three steps:

1. [Get the program](#get-the-program), as a package or by building it.
2. [Allow access to the USB device](#usb-access), which most systems other than macOS
   need. The `.deb`, `.rpm` and FreeBSD `.pkg` packages set this up themselves.
3. Start it with the scope plugged in and let it fetch the
   [FPGA firmware](#fpga-firmware) once.

Without a scope the program shows a built-in demo signal, so you can try it first.

## Linux and FreeBSD in one line

From release 0.5.0. This installs the release, or updates to it:

    curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh

FreeBSD has no `curl` of its own; use `fetch` in its place:

    fetch -qo - https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh

The script finds your system and processor, says what it is going to do, downloads the
package, checks it against the release's `SHA256SUMS` and installs it. It uses `sudo` or
`doas` only to install, which may ask for your password. It installs the `.deb` where
there is `apt`, the `.rpm` where there is `dnf`, the package on FreeBSD 15, and otherwise
the `.tar.gz` into `/usr/local`; that last one does not install the libraries the window
needs, which a desktop normally has. Either way you get the menu entry, the icons, this
manual and [USB access](#usb-access). Plug the scope in (again) afterwards. Settings,
calibration and firmware are not touched.

To read the script before running it:

    curl -fsSLO https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh
    less install.sh
    sh install.sh

To remove OWNO Scope again:

    curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh -s -- --uninstall

Options go after `sh -s --`: `--uninstall`, `--tar` (the `.tar.gz` into `/usr/local`
also where there is a native package) and `--help`. The libraries installed along with
the program stay when it is removed.

## Get the program

Each [release](https://github.com/matjanss/OWNOScope/releases) has these packages:

| System | Package |
| --- | --- |
| macOS, Apple silicon | `ownoscope-<version>-macos-arm64.zip` |
| Linux, x86-64 | `ownoscope-<version>-linux-x86_64.deb`, `.rpm` or `.tar.gz` |
| Linux, 64-bit ARM (Raspberry Pi) | `ownoscope-<version>-linux-aarch64.deb`, `.rpm` or `.tar.gz` |
| Windows, x86-64 | `ownoscope-<version>-windows-x86_64.zip` |
| FreeBSD 15, x86-64 | `ownoscope-<version>-freebsd15-x86_64.pkg` or `.tar.gz` |

`SHA256SUMS`, next to them, holds their checksums. On Linux,
`sha256sum --check --ignore-missing SHA256SUMS` checks the files you downloaded.

Releases up to 0.4.0 have no `.deb`, `.rpm` or `.pkg` packages.

On Linux and FreeBSD take the native package where there is one for your system: it adds
OWNO Scope to the applications menu, sets up [USB access](#usb-access), installs this
manual (in `share/doc/ownoscope/`) and can be removed again by the system's package
tool. The `.tar.gz` is for other systems and for trying the program without installing.

### macOS

Unpack and start `OWNO Scope.app`. The program is not signed by a registered developer,
so macOS blocks the first start. Either open it once and then allow it under System
Settings → Privacy & Security → "Open Anyway", or remove the download mark first:

    xattr -dr com.apple.quarantine "OWNO Scope.app"

[Command line options](advanced/command-line.md) go to the program inside the app:

    "OWNO Scope.app/Contents/MacOS/ownoscope" --probe

### Linux

On Debian, Ubuntu, Raspberry Pi OS and relatives, in the download folder:

    sudo apt install ./ownoscope-<version>-linux-x86_64.deb

On Fedora and relatives:

    sudo dnf install ./ownoscope-<version>-linux-x86_64.rpm

On 64-bit ARM the names end in `linux-aarch64`. Then start OWNO Scope from the menu, or
`ownoscope` in a terminal. Remove it with `sudo apt remove ownoscope` or
`sudo dnf remove ownoscope`. If you added a menu entry earlier with
`install-desktop-entry.sh`, delete `~/.local/share/applications/OWNOScope.desktop`: it
hides the installed one and starts the old program.

The `.rpm` names the libraries it needs by file name, so that it should also install on
openSUSE; that has not been tried.

With the `.tar.gz`: unpack and start `ownoscope`. Set up [USB access](#linux-1) before the scope can be
opened.

The ARM packages are for 64-bit systems with glibc 2.35 or newer, such as Raspberry Pi OS
(64-bit) Bookworm. They **have not been tried on a Raspberry Pi** yet.

To add OWNO Scope with its icon to the applications menu, run this in the unpacked
folder (Wayland shows a window's icon only for programs installed this way):

    ./install-desktop-entry.sh

When built from source:
`packaging/linux/install-desktop-entry.sh target/release/ownoscope`. Run the script
again after moving the program.

### Windows

Unpack and start `ownoscope.exe`. Windows may warn about an unknown publisher. The
scope needs the [WinUSB driver](#windows-1).

### FreeBSD

**Little tried** (see [what has been tested](about.md#what-has-been-tested)). With the
package, as root, in the download folder:

    pkg install ./ownoscope-<version>-freebsd15-x86_64.pkg
    service devd restart

Use `pkg install` with the `./`: `pkg add` does not fetch the libraries the program
needs. Then plug the scope in (again). Remove the program with `pkg delete ownoscope`.

With the `.tar.gz`: unpack and start `ownoscope`. As on [Linux](#linux), `./install-desktop-entry.sh` in the unpacked
folder adds it with its icon to the applications menu.

With either:

- A desktop normally has what the window needs: the X11 or Wayland libraries,
  `libxkbcommon` and Mesa.
- File dialogs go through `xdg-desktop-portal`.
- Install `sox` for the sound input, the sound output and, without a sound theme, beeps.
- The screen is kept on under GNOME, and on other X11 desktops with `xset`; not under
  other Wayland desktops.
- Set up [USB access](#freebsd-1).

## USB access

### macOS

Nothing to install.

### Linux

The `.deb` and `.rpm` packages do this themselves. Otherwise:

Ordinary users may not open USB devices by themselves. Add a rule for the scope, then
unplug it and plug it in again:

    sudo cp 70-owon-vds1022.rules /etc/udev/rules.d/
    sudo udevadm control --reload-rules

The rule file is in the unpacked package, and in `packaging/linux/` in the source. It
holds one line:

    SUBSYSTEM=="usb", ATTRS{idVendor}=="5345", ATTRS{idProduct}=="1234", MODE="0666"

Newer kernels attach a serial port driver to the scope. The program detaches it by
itself; there is nothing to do about that.

### FreeBSD

The `.pkg` package brings the file; only `service devd restart` is left to do. Otherwise:

Only root may open USB devices. To let every user open the scope, copy
`ownoscope.conf` (in the unpacked package, and in `packaging/freebsd/` in the source)
to `/usr/local/etc/devd/`. It holds:

    notify 100 {
        match "system" "USB";
        match "subsystem" "DEVICE";
        match "type" "ATTACH";
        match "vendor" "0x5345";
        match "product" "0x1234";
        action "chmod 0666 /dev/$cdev";
    };

Then run `service devd restart` as root and plug the scope in again. Without this the
program says that no scope is found.

### Windows

The program talks to the scope through WinUSB. If the scope has the vendor's driver,
switch it to WinUSB once with [Zadig](https://zadig.akeo.ie): choose the device with
USB ID 5345:1234, choose WinUSB, and replace the driver. OWON's own software will no
longer find the scope until its driver is put back.

## New versions

When the program first starts it asks whether it may check for new versions. If you
agree, it asks GitHub at each start for the number of the latest release; when that is
newer than the one running, a card in the top right corner says so, with a link to the
release's page. **Nothing is downloaded or updated by the program**: get new versions
from the [releases page](https://github.com/matjanss/OWNOScope/releases).

The answer is saved and can be changed under Preferences → **About OWNO Scope** →
"Check for new versions at startup". Closing the question without answering asks again
at the next start. A setup file does not change the answer. The request carries the
program's name and nothing about you or your computer, though GitHub sees your network
address, as with any visit. A check that fails is noted in the device log and in
Preferences.

## FPGA firmware

The scope has a programmable chip (an FPGA) that forgets its contents at every
power-on. The program uploads them when it connects, which takes a moment. The
firmware images belong to OWON and are **not part of this program or repository**.

- The first time one is needed, the program asks before downloading it from
  [FlorentBR's OWON-VDS1022 repository](https://github.com/florentbr/OWON-VDS1022)
  (a fixed version of it). Only the image for your board version (V1 to V5) is fetched.
- The download is checked against a known checksum (SHA-256) and kept on your computer.
  After that no internet connection is needed.
- If you already have the file, choose it in the same question, or under
  "Scope connection" → "Use other file…".
- Without the window: `ownoscope --probe --download-firmware`.

The images are kept here:

| System | Folder |
| --- | --- |
| Linux | `~/.local/share/ownoscope/firmware` |
| macOS | `~/Library/Application Support/OWNOScope/firmware` |
| Windows | `%APPDATA%\OWNOScope\data\firmware` |

## Check the connection

![A working connection in the status pill.](images/status-connected.png)

    ownoscope --probe

This opens the scope without a window, loads the firmware if needed, takes one capture
and prints the conversation with the device. A line starting with `OK: board` means all
is well. If not, see [Troubleshooting](troubleshooting.md).

Only one program can use the scope at a time: close OWON's software, and any other
OWNO Scope window, first.

## Build from source

Install Rust with [rustup](https://rustup.rs), then in the source folder:

    cargo build --release
    ./target/release/ownoscope

- On FreeBSD, `pkg install rust pkgconf` brings all that building needs. Rust 1.95 or
  newer is needed (tried with 1.98 on FreeBSD 15.1).
- On Linux, `cargo build --release --features libusb` uses the system's libusb
  (`libusb-1.0-0-dev`) in place of the built-in USB code. It is there for testing; the
  default build is the one to use.

More about the source is in [Development](development.md).
