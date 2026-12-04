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

### Run 35: spectrum fixes, graph heights, persistence load
- [ ] Bug: check the spectrum's marker buttons "Peak", "◀ peak", "peak ▶" and "Δ": their
      behaviour seems off (user, 2026-12-04; what exactly was not said, so try each on a
      signal with several peaks). See `move_marker` in `src/app/views.rs` and the Marker
      row in `src/app/spectrum_settings.rs`
- [ ] Bug: the scroll bar of the spectrum's settings popup stands too far left; move it
      right, towards the popup's edge (user, 2026-12-04). The popups share
      `corner_button` in `src/app/corner.rs`, so check the others that scroll too
- [ ] Bug: choosing the other channel in the spectrogram window does not clear a held
      spectrum (average, peak or min hold), so the two channels mix in it (found while
      reading the code on 2026-12-04, not tried). The spectrum's own settings do clear it.
- [ ] Adjustable heights of the graphs (SW; asked by the user on 2026-12-04): when
      several are on screen (scope screen, zoom window, spectrum), drag the border
      between two to give one more height and the other less. The heights are fixed
      shares today (`central` in `src/app/views.rs`)
- [ ] Persistence "Last 10 captures" without colour is the dearest way to draw the screen
      (SW; found by the measurement of 2026-12-04, `docs/development.md` "Drawing load"):
      12 ms a frame, 17 frames a second without a GPU. Count it into the persistence
      picture like the other choices

### Run 36: always-on scrollback
- [ ] Always-on scrollback (SW; asked by the user on 2026-12-04, important).
      Today (`src/history.rs`): finished captures are kept (500, up to 10 000, memory
      only), but not roll mode's moving trace, captures the software trigger rejects, or
      anything untriggered in Normal and Single; a change of timebase, ranges, coupling,
      filter, averaging or acquisition mode clears all; looking back needs Stop. The time
      between captures is never seen (at 100 MS/s well under 1 % is). Gapless sampling
      works only up to 100 kS/s, by joining roll blocks (`src/stream.rs`, now only to a
      file, 5 ms/div and slower).
      To build (the user's answers of 2026-12-04):
      - for slow and fast signals alike: one timeline to drag back through while it keeps
        running, with "back to live"
      - up to 100 kS/s a continuous trace; faster: captures placed on the same timeline,
        unseen gaps shown as gaps
      - Normal mode, up to 100 kS/s: the signal is shown and kept also while nothing
        triggers (read continuously, trigger in software); faster timebases as now
      - memory only, not disk: samples kept as raw bytes, 256 MB at most (about 20 min of
        two continuous channels)
      - history that survives setting changes, each stretch with its own settings
      If it does not fit one session, commit what works and leave the rest as items here.

### Runs 37 to 42: from the brainstorm (not yet agreed in detail)
Imported on 2026-12-04 from "Useful engineering stuff" in the artifact "OWNOScope —
feature brainstorm backlog"
(https://claude.ai/artifact/9DdFti44SAWuu2jjBNN6Dk). The number in brackets is its
usefulness score there (0–10). The order follows the scores and the user's wishes
(automatic thresholds, protocol stacking and 2-wire decoders first). Its "Always-on
rewind buffer" is run 36.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion for these runs.

### Run 37: automatic thresholds, protocol stacking
- [ ] Automatic threshold and trigger level from the histogram of the two levels [7].
      Today decoders take the middle between lowest and highest sample (`digitize` in
      `src/decode.rs`), so one tall spike spoils it; auto set and auto ranging set the
      trigger level the same way. One shared finder for decoders, software triggers,
      search and the trigger level
- [ ] Protocol stacking on the UART bytes: Modbus RTU and ASCII, NMEA 0183, AT
      commands [7]
- [ ] MIDI: 31250 baud preset and message names on the same layer (part of [6] "More
      2-wire decoders")

### Run 38: more 2-wire decoders, export for other programs
- [ ] Quadrature encoder (A/B): direction, count, speed [6]
- [ ] PS/2 (clock and data) [6]
- [ ] Wiegand (D0/D1) [6]
- [ ] VCD and sigrok `.sr` export, to open captures in GTKWave or PulseView [6]. Also a
      way to check our decoders against sigrok's

### Run 39: working with decoded data
- [ ] Device and register-map profiles: a file the user can edit gives I2C/SPI
      registers names and scaling ("humidity: 47.2 %") [8]
- [ ] Search and filter decoded frames ("next write to 0x50") [7]. The protocol
      trigger already matches fields (`src/softtrig.rs`); `src/search.rs` knows only
      waveform events
- [ ] Bus statistics: frames, errors, frames a second, bus load, over time in the
      Trend window [7]

### Run 40: logs and correlation (after run 36, whose timeline it uses)
- [ ] Show a timestamped firmware or serial log along the capture timeline [8]. The
      matching of the two clocks is the thing to discuss
- [ ] Mains brownout logging: gapless log and a capture on a sag, to compare with
      outside events [6]
- [ ] Charge counting through a shunt: mAh and discharge curve from the slow logger
      [6]. Gaps between captures limit the accuracy

### Run 41: timing checks and pass/fail
- [ ] Timing limits from a small spec file (rise, fall, setup, hold), pass or fail on
      the readings [7]
- [ ] Setup and hold check between clock and data [6]. 10 ns a sample at best; builds
      on Delay A→B. Needed for the setup and hold limits above
- [ ] Pass/fail over SCPI for go/no-go testing [6]. The mask test drives the multi
      port, but `src/scpi.rs` has no query for its result

### Run 42: rare events and special measurements
- [ ] Unattended trigger hunt: tries levels and holdoff until a rare glitch is caught
      [7]. What counts as caught is to be defined
- [ ] Score a capture against saved reference traces (rise time, overshoot, ringing,
      spectrum) [6]
- [ ] Stitch captures of a repeating event into a timeline of more than two rails [6].
      One channel has to stay on the trigger signal, so one new rail a pass
- [ ] A short written account of a capture in the report [5]
- [ ] Cable fault finding by reflection (TDR) [5]. 10 ns a sample is about 1 m of
      cable

Virtual machines for trying packages may be downloaded (Ubuntu, Fedora); give them little
memory, as the FreeBSD one has (see "FreeBSD notes"), or the computer runs out. The
Ubuntu and Fedora images (`~/.cache/ownoscope-vms/`, 1.4 GB) have served their purpose:
delete them if the user agrees, and `target/` if wanted.

A bug that turns out to be a single freak occurrence is closed, not chased: move it to
"Closed without a fix" in DONE.md. If it comes back, it gets a new item (decided
2026-12-02).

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

### Low priority
- [ ] eframe's `glow` renderer as a fallback where `wgpu` finds nothing (a Pi 3 without
      Mesa's Vulkan drivers does not start; `docs/development.md` "Graphics
      acceleration"). Only once someone has such a Pi.
- [ ] SWD decoder (SWDIO and SWCLK; from the brainstorm [6], parked by the user on
      2026-12-04). The largest of the 2-wire decoders; fast clocks leave little of the
      5K record

## Platforms and project
- [ ] Verify USB access on Windows with WinUSB
- [ ] Signing and notarizing for macOS

### Packaging notes (planned 2026-12-03; native packages built in run 29, see DONE.md)
Under `/usr` on Linux, `/usr/local` on FreeBSD:
- program in `bin/`
- `packaging/linux/OWNOScope.desktop` in `share/applications/`, the PNG and SVG icons in
  `share/icons/hicolor/` (this makes the menu entry in GNOME, KDE and others)
- `docs/`, `examples/` and the licences in `share/doc/ownoscope/`, in the repository's
  folder layout so that the manual's relative links hold (check them; TODO, DONE and
  TESTPLAN are left out). `install-desktop-entry.sh` is left out
- USB access: `packaging/linux/70-owon-vds1022.rules` in `lib/udev/rules.d/`; on
  FreeBSD `packaging/freebsd/ownoscope.conf` in `etc/devd/`
`packaging/package.sh` makes the `.tar.gz` and `.zip` files; the native packages go
beside it.
Fonts, pictures and languages are compiled in. User files (settings, calibration,
firmware) stay where they are, in `~/.local/share/ownoscope/`: do not move them.
The files are named `ownoscope-<version>-<platform>.deb`, `.rpm`, `.pkg`; the install
script (`packaging/install.sh`) builds these names. FreeBSD needs `pkg install ./file.pkg`
(`pkg add` fetches no dependencies) and `service devd restart`; the `.deb` and `.rpm`
reload the udev rules themselves. Test machines for Ubuntu and Fedora are described in
CLAUDE.md.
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

Test machine (FreeBSD 15.1): **disks deleted 2026-12-03**; `~/.cache/ownoscope-freebsd/`
keeps `start.sh`, `vmssh`, the login key and `seed/`. To make it again: download
`FreeBSD-15.1-RELEASE-amd64-BASIC-CLOUDINIT-ufs.qcow2.xz`, unpack it as `vm.qcow2`, grow
it (`qemu-img resize`), copy `/usr/share/OVMF/OVMF_VARS_4M.fd` to `vars.fd`. `start.sh`
(with the argument `scope` the VDS1022 goes to the machine; a running one takes devices
with `device_add usb-host,...` on `monitor.sock`, as the generator, 10c4:ea60, did),
`vmssh` runs a command in it. 2 GB and 4 GB of swap, in a memory-capped scope: a 4 GB
machine ran the computer out of memory and the editor was killed. Build with `-j3`; the
source goes to `/root/ownoscope` (copy with `git archive`). Never cut it off while it
first boots (make `vm.qcow2` again if it hangs); if SSH refuses the key after that, run
`seed/user-data` in it from the console (login `root`, no password). Shut down with
`vmssh poweroff`.

### Raspberry Pi notes (looked into 2026-12-01)
Releases carry an ARM package (`linux-aarch64`, built on `ubuntu-22.04-arm`, glibc
2.35) since run 28. **Not run on a Pi yet**; the user is to try one on a Pi 4 with the
latest Raspberry Pi OS (the 0.4.0 release also has one). What to try is under "Your
tests" in TESTPLAN.md.

- Aim: 64-bit Raspberry Pi OS (Bookworm or newer) on a Pi 4 or 5. A Pi 3 would likely
  need eframe's `glow` renderer instead of `wgpu`.
- If it has to be built on the Pi, 2 GB or less may need swap.
- The window needs 900×560: an 800×480 touch screen is too small (separate item if
  wanted).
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
