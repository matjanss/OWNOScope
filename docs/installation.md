# Installation

[Manual](README.md) › Installation

Setting up takes three steps:

1. Get the program:
   - on Linux and FreeBSD, with the [one-line install script](#linux-and-freebsd-in-one-line)
     or a [package](#packages);
   - on macOS and Windows, with a [package](#packages);
   - or [build it from source](#build-from-source).
2. [Allow access to the USB device](#usb-access). Nothing is needed on macOS, and the
   install script and the `.deb`, `.rpm` and FreeBSD `.pkg` packages do it themselves.
3. Start it with the scope plugged in and let it fetch the
   [FPGA firmware](#fpga-firmware) once.

Without a scope the program shows a built-in demo signal, so you can try it first.
Already installed? See [Updating](#updating) and [Removing](#removing).

## Linux and FreeBSD in one line

This installs the latest release, or updates to it:

    curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh

FreeBSD has no `curl` of its own; use `fetch` in its place:

    fetch -qo - https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh

The script finds your system and processor, says what it is going to do, downloads the
package, checks it against the release's `SHA256SUMS` and installs it. It uses `sudo` or
`doas` only to install and remove, which may ask for your password. It installs the
`.deb` where there is `apt`, the `.rpm` where there is `dnf`, the package on FreeBSD, and
otherwise the `.tar.gz` into `/usr/local`; that last one does not install the libraries
the window needs, which a desktop normally has. Either way you get the menu entry, the
icons, this manual and [USB access](#usb-access). Plug the scope in (again) afterwards.

It needs a 64-bit x86 or ARM Linux with glibc 2.35 or newer, or FreeBSD 15 on x86-64,
and says so before doing anything where that is not so.

### Read it first

Running a script straight from the network means trusting it unseen. To read it before
running it, download it, look at it, then run the file you read:

    curl -fsSLO https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh
    less install.sh
    sh install.sh

On FreeBSD the first line is
`fetch https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh`.

It is a short shell script, the same as
[`packaging/install.sh`](../packaging/install.sh) in the source with the version filled
in. Each release has its own, which installs that release. Run it as yourself, not with
`sudo`: it asks for root itself where it needs it.

### Options

Options go after the file name (`sh install.sh --tar`), or after `sh -s --` in the
one-line form (`… | sh -s -- --tar`):

| Option | Effect |
| --- | --- |
| `--tar` | Install the `.tar.gz` into `/usr/local`, also where there is a native package |
| `--uninstall` | [Remove](#removing) OWNO Scope |
| `--help` | List the options |

## Packages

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

Releases up to 0.4.0 have no `.deb`, `.rpm` or `.pkg` packages and no install script.

On Linux and FreeBSD take the native package where there is one for your system: it adds
OWNO Scope to the applications menu, sets up [USB access](#usb-access), installs this
manual (in `share/doc/ownoscope/`) and can be removed again by the system's package
tool. The `.tar.gz` is for other systems and for trying the program without installing.

### macOS

Unpack, move `OWNO Scope.app` where you want to keep it (such as Applications) and start
it. The program is not signed by a registered developer, so macOS blocks the first
start. Either open it once and then allow it under System Settings → Privacy & Security
→ "Open Anyway", or remove the download mark first:

    xattr -dr com.apple.quarantine "OWNO Scope.app"

The sound input needs the microphone permission: macOS asks the first time it is used.
If it was refused (or the question never came, as with the packages up to 0.6.9, which
did not say why they ask), allow "OWNO Scope" under System Settings → Privacy & Security
→ Microphone; until then the input is silent.

[Command line options](advanced/command-line.md) go to the program inside the app:

    "OWNO Scope.app/Contents/MacOS/ownoscope" --probe

### Linux

The programs need glibc 2.35 or newer (Ubuntu 22.04, Debian 12 and Raspberry Pi OS
Bookworm are new enough).

On Debian, Ubuntu, Raspberry Pi OS and relatives, in the download folder:

    sudo apt install ./ownoscope-<version>-linux-x86_64.deb

On Fedora and relatives:

    sudo dnf install ./ownoscope-<version>-linux-x86_64.rpm

On 64-bit ARM the names end in `linux-aarch64`. Then start OWNO Scope from the menu, or
`ownoscope` in a terminal. If you added a menu entry earlier with
`install-desktop-entry.sh`, see [from the unpacked `.tar.gz` to a
package](#from-the-targz-to-a-package).

The `.rpm` names the libraries it needs by file name, so that it should also install on
openSUSE; that has not been tried.

With the `.tar.gz`: unpack it and start `ownoscope` in the unpacked folder. Set up
[USB access](#linux-1) before the scope can be opened. To add OWNO Scope with its icon
to the applications menu, run this in the unpacked folder (Wayland shows a window's icon
only for programs installed this way):

    ./install-desktop-entry.sh

When built from source, the same is
`packaging/linux/install-desktop-entry.sh target/release/ownoscope`.

The sound input uses the system's sound library (ALSA, through PipeWire or PulseAudio if they are there); `arecord` (package `alsa-utils`) is only the way out where that fails.

The ARM packages **have not been tried on a Raspberry Pi** yet.

### Windows

Unpack the `.zip` into a folder of its own and start `ownoscope.exe`. Windows may warn
about an unknown publisher. The scope needs the [WinUSB driver](#windows-1).

If the program crashes at start (an `igvk64.dll` error in the event log, a fault in some
Intel graphics drivers), open a command prompt in its folder and run
`set WGPU_BACKEND=dx12 && ownoscope.exe`; see [troubleshooting](troubleshooting.md).

### FreeBSD

**Little tried** (see [what has been tested](about.md#what-has-been-tested)). With the
package, as root, in the download folder:

    pkg install ./ownoscope-<version>-freebsd15-x86_64.pkg
    service devd restart

Use `pkg install` with the `./`: `pkg add` does not fetch the libraries the program
needs. Then plug the scope in (again).

With the `.tar.gz`: unpack it and start `ownoscope`. As on [Linux](#linux),
`./install-desktop-entry.sh` in the unpacked folder adds it with its icon to the
applications menu. Set up [USB access](#freebsd-1).

With either:

- A desktop normally has what the window needs: the X11 or Wayland libraries,
  `libxkbcommon` and Mesa.
- File dialogs go through `xdg-desktop-portal`.
- Install `sox` for beeps without a sound theme (the sound input needs nothing).
- The screen is kept on under GNOME, and on other X11 desktops with `xset`; not under
  other Wayland desktops.

## USB access

### macOS

Nothing to install.

### Linux

The install script and the `.deb` and `.rpm` packages do this themselves. Otherwise:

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

The install script does this itself. The `.pkg` package brings the file; only
`service devd restart` is left to do. Otherwise:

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

### USB instruments (USBTMC)

Other instruments that take SCPI over USB (USBTMC, see
[Remote control](advanced/remote-control.md#usb-instruments)) need the same kind of
access as the scope. Their USB ID is shown by `lsusb` on Linux, and by
`ownoscope --list-devices` once the program may open them.

- **macOS**: nothing to install.
- **Linux**: a rule like the scope's, with the instrument's USB ID (here a Rigol
  DS1000Z, 1ab1:04ce), in a file of its own such as
  `/etc/udev/rules.d/70-usbtmc.rules`:

      SUBSYSTEM=="usb", ATTRS{idVendor}=="1ab1", ATTRS{idProduct}=="04ce", MODE="0666"

  then `sudo udevadm control --reload-rules` and plug it in again. The kernel's
  `usbtmc` driver is detached while the program uses the instrument, and comes back
  when it is plugged in again. To go through that driver instead, give `/dev/usbtmc0`
  as the address (the device file needs its own permission).
- **FreeBSD**: a `devd` entry like the scope's, with the instrument's vendor and
  product.
- **Windows**: Windows has no USBTMC driver of its own; the drivers that come with
  VISA (NI-VISA, Keysight IO Libraries) can only be reached through VISA. Switch the
  instrument to WinUSB with Zadig, as for the scope (choose its USB ID). VISA programs
  will not find it until its driver is put back.

## New versions

When the program first starts it asks what to do about new versions, with three choices
(changeable under Settings → **About OWNO Scope**):

- **Do not check:** nothing is asked from GitHub.
- **Tell me only:** at each start it asks GitHub for the latest release. When that is newer
  than the one running, a card in the top right corner shows its release notes with a link
  to its page and an **Update now** button. **Nothing is fetched until you click it**; then
  it fetches, checks and puts the new version in place, and offers **Restart now** or
  **Later**.
- **Install updates automatically:** the same check, but a new version is fetched in the
  background (a small line in the corner says how far it is). When it is fetched and
  checked, the card asks once: **Restart and update**, or **Later** (asked again at the next
  start). The program never restarts on its own, and not while a recording, a sweep or a
  decoded log is running: the button waits until it ends.

What putting it in place means:

- **macOS:** the whole app is replaced (after `codesign --verify` of the new one passes) and
  started again. The old app stays beside it as `OWNO Scope.app.old` until the new one has
  run for ten seconds, and is then deleted. If the app's folder is not yours to change, the
  package is shown in Finder instead, and the card says why.
- **Windows:** the running `ownoscope.exe` is renamed to `ownoscope.exe.old`, the new files
  are written beside it and the program starts again; the `.old` files go when the new one
  has run for ten seconds.
- **Linux and FreeBSD, a folder you unpacked yourself:** the program and the files beside it
  are replaced in the same way and the program starts again.
- **Linux and FreeBSD, installed with a package or into `/usr/local`:** runs the release's
  [install script](#linux-and-freebsd-in-one-line), the one of the one-liner: the `.deb`,
  `.rpm` or `.pkg`, else the `.tar.gz` into `/usr/local`. Where there is a desktop and
  `pkexec`, the password is asked in its dialog, once per update. Without them (FreeBSD, a
  system with no desktop) the card shows the command to run in a terminal. (The script
  fetches the package itself, so in the automatic level nothing is fetched beforehand.)

If anything fails, the old version stays or is put back, and the card says what failed. A
new version that does not run for ten seconds in three starts in a row is taken back at
the next start. Nothing of an update stays behind: the package, unpacked files and the old
version are deleted once the new one has run.

Every download comes only from this project's release page on GitHub, and is checked
against that release's `SHA256SUMS`. A package that does not match is thrown away. The
checksums protect against a damaged or swapped download, **not against a hacked release
page**, which holds the sums as well: there is no signature, so someone who chooses the
automatic level trusts that page.

"Include pre-releases" sits beside the choice: releases marked as pre-releases (0.6.1
style: unstable development versions) are left out unless you switch that on. A setup file
changes none of this. Closing the first question without answering asks again at the next
start. The requests carry the program's name and nothing about you or your computer,
though GitHub sees your network address, as with any visit. A check or update that fails is
noted in the device log and shown in the card.

`ownoscope --update-check [--prereleases]` says what the newest release is and what an
update would do on this computer, and changes nothing.

Releases up to 0.4.0 do not check; watch the
[releases page](https://github.com/matjanss/OWNOScope/releases) there.

## Updating

Or close OWNO Scope and update the same way you installed it. The version you have is
shown under Settings → **About OWNO Scope**. Files are on the
[releases page](https://github.com/matjanss/OWNOScope/releases).

| Installed with | To update |
| --- | --- |
| The install script (Linux, FreeBSD) | Run the [one-liner](#linux-and-freebsd-in-one-line) again (with `--tar` if you used it the first time) |
| `.deb` | Download the new one: `sudo apt install ./ownoscope-<version>-linux-x86_64.deb` |
| `.rpm` | Download the new one: `sudo dnf install ./ownoscope-<version>-linux-x86_64.rpm` |
| FreeBSD `.pkg` | Download the new one, as root: `pkg install ./ownoscope-<version>-freebsd15-x86_64.pkg` |
| `.tar.gz`, unpacked (Linux, Raspberry Pi, FreeBSD) | Unpack the new one and use it in place of the old folder. With a menu entry, run `./install-desktop-entry.sh` in the new folder |
| macOS | Unpack the new `.zip` and replace the old `OWNO Scope.app`. macOS blocks the first start again: [allow it](#macos) as the first time |
| Windows | Unpack the new `.zip` and use it in place of the old folder; fix any shortcut of your own. The WinUSB driver stays |
| Source | `git pull`, then `cargo build --release` |

On 64-bit ARM, such as a Raspberry Pi, the names end in `linux-aarch64`. USB access
stays set up; it need not be done again. If a release's notes say that the USB rule
changed, copy the new one when you use a `.tar.gz` unpacked.

### What is kept

Updating and removing leave your own data alone: settings (also the answer about new
versions), calibration and downloaded firmware are in a folder of their own, and
captures, setups and reports are wherever you saved them.

| System | Folder |
| --- | --- |
| Linux, FreeBSD | `~/.local/share/ownoscope` |
| macOS | `~/Library/Application Support/OWNOScope` |
| Windows | `%APPDATA%\OWNOScope\data` |

A newer version reads the settings of an older one unless its release notes say otherwise:
0.6.8 does not read those of 0.6.7 and earlier, and starts with its default settings. Going
back to an older version is not supported: it may start with its default settings too. Copy
the folder first if you want to be able to return.

### Moving the program

A menu entry made with `install-desktop-entry.sh` holds the place of the program. Run
the script again after moving or renaming the folder.

### From the `.tar.gz` to a package

A menu entry of your own, made with `install-desktop-entry.sh`, hides the one a package
or the install script puts in, and goes on starting the old program. Delete it:

    rm ~/.local/share/applications/OWNOScope.desktop

Then delete the unpacked folder. A USB rule you copied by hand may stay.

## Removing

| Installed with | To remove |
| --- | --- |
| The install script | `curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh \| sh -s -- --uninstall` (FreeBSD: `fetch -qo -` in place of `curl -fsSL`) |
| `.deb` | `sudo apt remove ownoscope` |
| `.rpm` | `sudo dnf remove ownoscope` |
| FreeBSD `.pkg` | As root: `pkg delete ownoscope` |
| `.tar.gz`, unpacked, macOS, Windows | Delete the folder or the app, and any menu entry or shortcut of your own |

The install script also removes what was installed with the `.deb`, `.rpm` or `.pkg`.
Libraries installed along with the program stay. To remove your data too, delete the
[folder above](#what-is-kept).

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
  **Settings → Scope connection** → "Use other file…". It must be OWON's image for
  your board, byte for byte (the same checksum): any other file is refused, so that
  nothing unknown is loaded into the scope.
- Without the window: `ownoscope --probe --download-firmware`.

The images are kept here:

| System | Folder |
| --- | --- |
| Linux, FreeBSD | `~/.local/share/ownoscope/firmware` |
| macOS | `~/Library/Application Support/OWNOScope/firmware` |
| Windows | `%APPDATA%\OWNOScope\data\firmware` |

## Check the connection

![A working connection in the status pill.](images/status-connected.png)

    ownoscope --probe

This opens the scope without a window, loads the firmware if needed, takes one capture
and prints the conversation with the device. A line starting with `OK: OWON VDS1022` and
then one line for each channel mean all is well. `ownoscope --list-devices` lists the
scopes found. If not, see [Troubleshooting](troubleshooting.md).

Only one program can use the scope at a time: close OWON's software, and any other
OWNO Scope window, first.

## Build from source

Install Rust with [rustup](https://rustup.rs), then in the source folder:

    cargo build --release
    ./target/release/ownoscope

- On Linux, the sound output needs ALSA's headers: `libasound2-dev` (Debian, Ubuntu),
  `alsa-lib-devel` (Fedora).
- On FreeBSD, `pkg install rust pkgconf alsa-lib` brings all that building needs. Rust 1.95 or
  newer is needed (tried with 1.98 on FreeBSD 15.1).
- On Linux, `cargo build --release --features libusb` uses the system's libusb
  (`libusb-1.0-0-dev`) in place of the built-in USB code. It is there for testing; the
  default build is the one to use.

More about the source is in [Development](development.md).
