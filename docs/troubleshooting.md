# Troubleshooting

[Manual](README.md) › Troubleshooting

Start with the status pill at the top of the window, **Help** → **Device log**, and:

    ownoscope --probe

## Installing and updating

| Problem | Likely cause and remedy |
| --- | --- |
| The install script says "the packages need glibc 2.35 or newer", "this is a 32-bit system" or that there is no package | The system is too old or of a kind without packages: [build from source](installation.md#build-from-source) |
| The install script says the release has no such file, or the download fails | Try again later: the packages of a new release appear one after the other, FreeBSD's last |
| `apt` does not find packages the program needs | Run `sudo apt update`, then install again |
| The script says "remove it first (--uninstall)" | A package is installed and `--tar` was asked for: [remove](installation.md#removing) the package first, or leave `--tar` out |
| The old version still starts from the menu | A menu entry of your own hides the new one: see [from the unpacked `.tar.gz` to a package](installation.md#from-the-targz-to-a-package) |
| `ownoscope` in a terminal starts another copy | An older one comes first in your `PATH`: `command -v ownoscope` shows which |
| No icon, or a plain one, on Wayland | Install a package, or run `./install-desktop-entry.sh`: see [Linux](installation.md#linux) |
| The window does not open after installing the `.tar.gz` | A library is missing: start `ownoscope` in a terminal to see which, or use a native package |
| Windows or macOS refuses to start it | The program is unsigned. See [Windows](installation.md#windows) or [macOS](installation.md#macos) |
| On Windows, it crashes on start with an `igvk64.dll` / `0xc0000005` error in the Windows event log | A bug in Intel's own Vulkan graphics driver. Workaround until it's fixed: open a command prompt in the program's folder and run `set WGPU_BACKEND=dx12 && ownoscope.exe` |

## The scope

### "DEMO SIGNAL" or "Looking for the scope…"

![The status pill when no scope is found.](images/status-demo.png)

The program finds no scope.

- Check the cable and try another USB port, directly on the computer rather than a hub.
- Under **Settings → Scope connection**, choose **Auto** or **Scope
  only**, and press **Reconnect**.
- **FreeBSD**: without the [devd rule](installation.md#freebsd-1) an ordinary user sees
  no scope. After installing the `.pkg` by hand, run `service devd restart` as root and
  plug the scope in again.
- **Windows**: the scope needs the [WinUSB driver](installation.md#windows-1).

### "Could not open the scope"

Usually permissions. The install script and the native packages set up access: after
installing, unplug the scope and plug it in again. With an unpacked `.tar.gz` or a build
from source, on Linux add the [udev rule](installation.md#linux-1) first.

### "Could not claim the scope's USB interface"

Another program is using the scope. Close OWON's software (`com.owon.vds.tiny.Main`) and
any other OWNO Scope window, also a minimised one, and any running `--scpi`, `--mcp`,
`--capture` or `--record`. Then press **Reconnect**.

### "Scope found — it needs its firmware"

The program needs OWON's [FPGA image](installation.md#fpga-firmware). Allow the
download in the question, or choose a file you have under **Settings → Scope
connection** → "Use other file…". Without the window: `ownoscope --probe --download-firmware`.

### It stopped working after unplugging or sleep

Press **Reconnect**. If that does not help, unplug the scope, wait a moment and plug it
in again.

## The picture

| Problem | Likely cause and remedy |
| --- | --- |
| The trace jumps about | The trigger is not firing or is on the wrong channel. Check source and level, or press H or **Auto set**. See [Triggers](features/triggers.md#basics) |
| Nothing updates | Stopped (press Run), or Normal / Single mode waiting for a trigger (choose Auto, or press Force) |
| Short pulses are missed | Switch on [peak detect](features/acquisition.md#sample-peak-detect-high-resolution). If you cannot, set the scrollback to keep captures only (the [scrollback settings](features/history-testing.md#what-is-kept)) and use the pulse width trigger: [why](features/history-testing.md#the-scopes-trigger-and-the-programs) |
| No pulses on the multi port at 5 ms/div or slower | Switch the [scrollback](features/history-testing.md#scrollback) off (its [settings](features/history-testing.md#what-is-kept)): while it is on the program triggers, not the scope. In roll mode (500 ms/div and slower) there are none either way |
| A flat line | Coupling on GND, channel off, probe not connected, or the range far too wide |
| "OVERLOAD" | The signal leaves the range: choose more volts/div, move the position, or use a ×10 probe |
| Voltages wrong by 10 times | The probe ratio does not match the switch on the probe |
| Voltages slightly off, or 0 V not at zero | Run the [self-test](features/maintenance.md#self-test), then [self-calibration](features/maintenance.md#self-calibration) |
| Rounded or peaked square waves | [Compensate the probe](features/maintenance.md#probe-compensation) |
| A frequency that cannot be right | Too slow a timebase for the signal (aliasing): choose a faster one |
| A fast edge looks rounded | A ×1 probe or high resolution limits the bandwidth: use ×10 and "Sample" |
| No frequency or duty reading | The swing is too small, or fewer than two periods are on screen. See [readings](features/measurements.md#getting-good-readings) |
| A very noisy idle input | Normal in part on the finest ranges; peak detect shows more of it. Use averaging, high resolution or a filter |

## Other

| Problem | Remedy |
| --- | --- |
| Keys do nothing | A control has the keyboard focus, or a separate window is active: click on the screen of the main window |
| Decoded text is garbled | Check thresholds with "Show logic trace", the bit rate, and idle level or bit order. See [Decoding](features/decoding.md) |
| `--screenshot` gives up after 60 s | The screen is blanked or locked |
| The Bode sweep gives up | Check the generator's port, the wiring and that both channels are on |

## Reporting a problem

Open an [issue](https://github.com/matjanss/OWNOScope/issues) and include:

- your system, how you installed the program, and its version (Settings → **About
  OWNO Scope**);
- the scope's model and board version (shown when pointing at the status pill);
- the text of the **Device log** ("Copy all");
- what you did and what you saw, with a picture or saved capture if it helps.

The log and the status pill contain your scope's serial number; remove it if you prefer.
