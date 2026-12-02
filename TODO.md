# OWNO Scope — to-do list

Source: "Oscilloscope Software Functional Spec — VDS1022i Feasibility"
(https://claude.ai/code/artifact/c0d39995-e6da-4361-b8c3-d87b15cb757a, rev 29, taken
in full on 2026-11-30) plus a code review and comparisons with FlorentBR's software and
Oszi Waveform Analyzer (both 2026-11-29; see the Reference sections at the end).

Work through the runs under **Next up** in order; they are ordered by how useful they
are and how likely they are to be used. New wishes and bugs go in the **Backlog** until
they are placed in a run. Each item is listed once. Only open work is here: finished
runs and items are in [DONE.md](DONE.md).

No run waits for anyone (decided 2026-11-30). What needs hands or eyes (rewiring,
disconnected inputs, a meter, looking at a screen) is built and tried as far as it
goes with the wiring as it is, then written under "Your tests" in TESTPLAN.md, saying
what is still unverified. Such an item is ticked off, with that note.

Tags: **Yes** = the spec says the scope supports it · **SW** = software only ·
**USB** = needs protocol work first (FlorentBR's documentation or a USB capture) ·
**Bug** = found in review · **FB** = found in FlorentBR's or the vendor's software ·
**OWA** = found in Oszi Waveform Analyzer · **§n** = section n of the spec.

## Next up (in this order, one run per session; a run holds several items)

| Run | Subject | Needs |
| --- | --- | --- |
| 23 | Auto set bugs | Scope, generator |
| 24 | Opening the scope | Scope |
| 25 | Bode sweep and generator bugs | Scope, generator |
| 26 | Shaky bench cases | Scope, generator; a resistor divider for one item |

A bug that turns out to be a single freak occurrence is closed, not chased: move it to
"Closed without a fix" in DONE.md. If it comes back, it gets a new item (decided
2026-12-02).

### Run 23: auto set bugs
- [ ] Bug: auto set can take noise on an idle channel for a signal. With 3.3 V, 1 kHz
      on CH2 and CH1 idle (0.4 Vpp crosstalk), 20 runs: 12 right, 4 left CH1 overloaded
      at 20 mV/div, 4 triggered on CH1 (once "locked" to 16.67 MHz). `is_signal` in
      `src/autoset.rs` accepts anything from 30 mVpp; consider the size relative to the
      other channel. Bench case "auto set on CH2" fails now and then because of it
- [ ] Bug: auto set sometimes leaves a fast signal overloaded (100 kHz from the
      generator, about 1 run in 8). At 10 ms/div the signal is sampled at 50 kS/s and
      aliases to a few hertz, so a capture can show only part of its swing. Look at the
      fitted ranges again when the channel clips. Bench case "auto set 100000 Hz" fails
      now and then because of it

### Run 24: opening the scope
- [ ] Bug: opening the scope straight after another program used it can end in "USB
      read failed: device disconnected" (probably the kernel's serial driver coming
      back; 5 of 24 bench starts in quick succession on 2026-12-01). Try again before
      giving up
- [ ] Bug: after a program was stopped while the scope streamed, the next start said
      "unexpected flash header 0xd6d6" (seen twice, 2026-11-30). Drain the USB pipe
      when opening

### Run 25: Bode sweep and generator bugs
- [ ] Bug: a Bode sweep with an unrelated signal on CH2 (found 2026-11-30 with the 5 V
      probe compensation square) never ends: each change of range starts the point's
      time limit afresh, and the ranges go back and forth. Give a point a limit that
      range changes do not move
- [ ] Bug: a Bode sweep with nothing on CH2 plots noise (about -100 dB, random phase)
      without saying so; the bench wiring does this, as the sweep drives only generator
      output 1. Stop with "no signal on CH2" instead, without mistaking a deep stopband
      for it, and offer to drive output 2 as well as a self-test
- [ ] Bug: the signal generator's firmware aborts and reboots on `run` with a long
      pattern (found 2026-12-02): 2000 changes play, 2400 and more crash, though
      `tools/siggen/README.md` allows 4000

### Run 26: shaky bench cases
First repeat each case alone to see how often it fails. One that does not fail again
is closed.
- [ ] "can extended" fails a third to half of the time with "the bit rate was not
      found" (also on the build from before runs 9 to 11). Find out whether the
      decoder's rate search or the captured stretch is at fault
- [ ] "averaging" fails now and then: the 100 kHz sine with Average 16 keeps 94 to
      97 % of its size, and the limit is 95 % (ten samples a period, aligned to whole
      samples). Align finer for this, or widen the limit
- [ ] "power readings" fails now and then (49.89 Hz read for 50, on Linux and FreeBSD)
- [ ] More bench cases: sensitivities and small signals (needs a resistor divider)

## Blocked
Not to be built, and not part of "the next run", until the user says there is a valid
reason (decided 2026-11-30).

### Run 17: writing calibration data to the scope (USB)
Calibration is applied on the fly from the files in the user folder, so nothing needs to
be written. It would be the only thing that writes the scope's flash, and a mistake could
spoil the factory values.
- [ ] Writing calibration data to the scope (§14; reading it from flash already works;
      a mistake could spoil the factory values)

## Backlog
Not yet in a run.

- [ ] ARM Linux package (Raspberry Pi, 64-bit) in every release (asked 2026-12-03): add
      it to the regular release workflow, with its line in `SHA256SUMS` and in
      `docs/installation.md` and `docs/about.md`. See "Raspberry Pi notes" below
- [ ] Update instructions in the manual (asked 2026-12-03): how to go from one version
      to the next on each system (macOS, Linux, Pi, Windows, FreeBSD; later the packages
      and the install script), what is kept (settings, calibration, firmware), and what
      to redo (`install-desktop-entry.sh` after moving the program). In
      `docs/installation.md`, near "New versions"
- [ ] The icon on every system (asked 2026-12-03): in the file manager, menu or dock and
      on the window, checked on each. So far: macOS `.icns` made in the release
      workflow; Windows `.ico` put into the program by `build.rs`; Linux desktop entry,
      PNG and SVG through `install-desktop-entry.sh`. Missing: the FreeBSD package has
      none of the desktop entry, icons or script. The packages and the install script
      (below) must install them so that GNOME, KDE, Xfce and others show the icon in
      the menu and on the windows (Wayland needs the entry; also refresh the desktop's
      caches where needed). What cannot be checked here goes under "Your tests"
- [ ] Native packages for Linux and FreeBSD (asked 2026-12-03), made by the release
      workflow, in this order: `.deb` (x86-64 and ARM; `cargo-deb`), `.rpm`
      (`cargo-generate-rpm`), FreeBSD (`pkg create`). Keep the `.tar.gz`. See
      "Packaging notes" below
- [ ] One-line install script for Linux and FreeBSD (asked 2026-12-03), as
      `curl -fsSL <url>/install.sh | sh`: finds system and processor, downloads the
      latest release, checks it against `SHA256SUMS`, installs program, menu entry,
      icons, manual and the udev or devd rule, and reloads the rules. Installs the
      native package where there is one (item above), else the `.tar.gz` into
      `/usr/local`, so it need not wait for the packages. Says what it will do before
      it asks for `sudo` / `doas`; uses it only for those steps. Can uninstall, and
      running it again updates; user files are left alone. POSIX `sh`, the whole of it
      in a function called on the last line (a cut-off download then runs nothing).
      `docs/installation.md` gives the one-liner and how to read the script first.
      For a Pi it needs the ARM package (first item above)

## Platforms and project
- [ ] Verify USB access on Windows with WinUSB
- [ ] Signing and notarizing for macOS

### Packaging notes (planned 2026-12-03; nothing built)
Under `/usr` on Linux, `/usr/local` on FreeBSD:
- program in `bin/`
- `packaging/linux/OWNOScope.desktop` in `share/applications/`, the PNG and SVG icons in
  `share/icons/hicolor/` (this makes the menu entry in GNOME, KDE and others)
- `docs/`, `examples/` and the licences in `share/doc/ownoscope/`, in the repository's
  folder layout so that the manual's relative links hold (check them; TODO, DONE and
  TESTPLAN are left out). `install-desktop-entry.sh` is left out
- USB access: the udev rule of `docs/installation.md` in `lib/udev/rules.d/`; on
  FreeBSD its devd rule in `etc/devd/`
Fonts, pictures and languages are compiled in. User files (settings, calibration,
firmware) stay where they are, in `~/.local/share/ownoscope/`: do not move them.
Not planned: AppImage (installs no menu entry or USB rule), Flatpak (cannot install
the rule; USB access from its sandbox is awkward). Distribution repositories and
FreeBSD ports maybe later. Update `docs/installation.md` with the packages.

### FreeBSD notes (built 2026-12-01)
`nusb` has no FreeBSD support, so `src/usb.rs` uses the system's libusb there. Results
and what is still to try are in TESTPLAN.md ("Other platforms").
- The generator's port is not searched for on FreeBSD (`--port /dev/cuaU0`).
- Keeping the computer awake works only under GNOME; the screen also through `xset`.
- Nobody is known to use it on a FreeBSD desktop (asked, not yet answered): claim only
  what was tried.

Test machine (FreeBSD 15.1): `~/.cache/ownoscope-freebsd/` (20 GB; may be deleted).
`start.sh` (with the argument `scope` the VDS1022 goes to the machine; a running one
takes devices with `device_add usb-host,...` on `monitor.sock`, as the generator,
10c4:ea60, did), `vmssh` runs a command in it. The source is in `/root/ownoscope`
there (copy with `git archive`), packages installed. 2 GB and 4 GB of swap, in a
memory-capped scope: a 4 GB machine ran the computer out of memory and the editor was
killed. Build with `-j3`. Never cut it off while it first boots (recreate `vm.qcow2`
from the image if it hangs); if SSH refuses the key after that, run `seed/user-data`
in it from the console (login `root`, no password). Shut down with `vmssh poweroff`.

### Raspberry Pi notes (looked into 2026-12-01)
On 2026-12-03 v0.4.0 was built once for ARM on `ubuntu-22.04-arm` (tests passed, glibc
2.35) and attached to that release; the user is to try it on a Pi 4 with the latest
Raspberry Pi OS. Not run on a Pi yet. The one-off workflow was removed afterwards
(`git log -- .github/workflows/pi-once.yml`). Regular releases have no ARM package.

- Nothing x86-specific found; the x86 Linux build installs no extra system packages.
- Aim: 64-bit Raspberry Pi OS (Bookworm or newer) on a Pi 4 or 5. A Pi 3 would likely
  need eframe's `glow` renderer instead of `wgpu`.
- Try on the Pi first (copy the source, build there; 2 GB or less may need swap): window,
  speed (`OWNOSCOPE_VIEWS`), udev rule, USB power on a Pi 5 with a weak supply, file
  dialogs (desktop portal), screen blanking (`src/awake.rs`), `arecord`/`aplay`, beeps.
- The window needs 900×560: an 800×480 touch screen is too small (separate item if
  wanted).
- Release: a matrix entry `ubuntu-22.04-arm`, platform `linux-aarch64`; the Linux
  packaging step does (it built `v0.4.0`). A failing build there blocks `publish`, and
  `publish`'s artifact pattern `linux-*` already takes it.
- Ask the user: which Pi and memory, OS and screen, SSH access.

## Reference: FlorentBR's software
github.com/florentbr/OWON-VDS1022 (checked 2026-11-29). GitHub reports **no license**:
use it to learn how the scope behaves and write our own code; do not copy.

`api/python/vds1022/vds1022.py` shows the USB commands for the items above:
`set_trigger` (holdoff, pulse, slope, alternate, external), `_push_sampling` (roll mode,
peak detect), `force_trigger`, `read_iter` (continuous reading), `calibrate`,
`set_multi`. `decoder.py` in the same folder has I2C, UART and 1-Wire. The vendor
manual is `doc/manual_en.pdf`. The vendor program's Java classes were read with
`javap` for protocol facts only (2026-11-30, run 6).

## Reference: Oszi Waveform Analyzer
github.com/Elmue/Oszi-Waveform-Analyzer, described at
netcult.ch/elmue/Oszi-Waveform-Analyzer (checked 2026-11-29: version 3.0, commit
2ce3e93). C# for Windows, actively developed. It analyses captures after the fact and
has no live view of the VDS1022. License **GPL-3.0**, ours is MIT: use it to learn and
write our own code; do not copy code, and do not commit its sample files.

Where to look:
- `Compiled/Manual.htm`: manual with every feature
- `SourceCode/ExImport/Owon.cs`: OWON's BIN, CAP and CSV formats, worked out from the
  vendor's Java software; `Compiled/Samples/` has VDS1022 files in all three formats
- `SourceCode/Operations/`: decoders (`Decode*.cs`), A/D conversion, math, filter
- `SourceCode/PostDecoder/`: ISO 7816, ISO 14230, PN532

Left out on purpose: transfer from other makes of scope, and the VDS2052 (this program
is for the VDS1022).

## Not planned (decided 2026-12-01)
Other makes of scope as live scopes (the Siglent SDS1204X-E was looked into, and SCPI
scopes in general): ngscopeclient already covers them, and this program is not going to
compete with it. The Siglent SDG generator in Bode sweeps stays.

## Not planned (decided 2026-12-02)
Writing CAP or OWON's other formats: their files are read, but there is no backward
compatibility with OWON's software.

## Not planned (the hardware cannot)
Segmented memory without dead time (the history in run 0 is the software stand-in),
delayed/dual timebase, digital (logic analyzer) channels, a frequency counter on the
trigger comparator, LAN/web control on the device itself, true power analysis without a
current probe, eye diagrams or analysis beyond the 25 MHz analog bandwidth.
