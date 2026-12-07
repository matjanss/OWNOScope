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

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Runs 43 to 57 rebuild the program in layers: front ends on a core without a window,
the core reaching scopes only through an instrument layer. Why and how:
[ARCHITECTURE.md](ARCHITECTURE.md) (planned and decided with the user 2026-12-06).
Code is moved, not rewritten; nothing is copied from projects read for ideas. All of
it is done on the branch `multi`, never merged into `main` unless the user says so
(CLAUDE.md, "Branch `multi`"). From run 43 on, the commands sent to the scope must stay
identical and the recorded sessions must play back as they did (`tests/data/`, checked
by `cargo test`; run 43 in DONE.md), and the bench is compared case by case with run
43's baseline (TESTPLAN.md).

Phase 6 is tested over a real network as well: our own SCPI server (`--scpi
--network`) or the mock scope run in one of the test machines (CLAUDE.md, "Package
test machines"), reached from this computer.

Runs 43 to 57 (the layered rebuild, phases 0 to 6) are done (DONE.md), and so are runs
58 and 59. Phase 7 waits for a second scope (ARCHITECTURE.md). Whether `multi` goes into
`main` is the user's to say; until then runs 58 and on are done on `multi` too.

### Run 60: what the window shows, the wheel, and moving about the history
Picked from the Backlog on 2026-12-07 (Claude's pick, at the user's request). The
"discuss first" items carry a recommendation; per the standing rule it is taken unless
the user says otherwise at the start of the run.
- [x] Parts of the window shown or hidden, all in one place and alike: one "Show" group
      (switches, `ui_kit::toggle_row`) in the Display settings, kept in the settings,
      also in the View menu if there is one. Recommended parts: the measurements panel
      below the screen, the readout at the mouse pointer, the scrollback strip, the
      toolbar and the inspector (hiding the inspector gives the screen the room). A
      look through the window during the run may add others; keyboard and menus stay
      the way back to anything hidden
- [x] Scrollback: both options. "Hide the strip" is the switch above (still kept and
      gapless, PgUp/PgDn and the search still work). "Scrollback off" (Display
      settings, `Command::Scrollback(false)`): nothing kept, no gapless reading, the
      strip and its shortcuts gone, the capture history (`recent.rs`) still there.
      Docs say what each leaves working
- [x] Roll mode in Auto with the scrollback off (from "To check later"): recommended:
      keep nothing more; the manual says that looking back at a roll trace needs the
      scrollback on, and the strip offers to switch it on when the trace rolls
- [x] Mouse wheel on the screen: today it changes time/div (`screen.rs`). Recommended:
      plain wheel time/div as now; Shift + wheel volts/div of the channel nearest the
      pointer (the selected one if no trace is near); Ctrl/Cmd + wheel moves the trigger
      position (or zooms the strip when over it, as now). Views keep their own wheel.
      Listed in the shortcuts help (F1) and the manual
- [x] Moving about the history, thought through and written down in the manual first
      (one page saying what can be done: captures, the strip, zoom, search, live),
      then the keys: PgUp / PgDn a capture back / forward as now; Shift + PgUp / PgDn
      a screen's width back / forward in the scrollback; End to the oldest sample kept,
      Home back to live (as the user wrote them); Esc also back to live. In the F1
      help
- [ ] Views in windows of their own: "always on top" (`egui::WindowLevel::AlwaysOnTop`)
      as a switch in a settings icon at the view window's top left (the corner popup
      of `corner.rs`), kept per view

Left for later runs: probe compensation from the harmonics (an analysis run of its
own), the macOS "Window" menu (needs native menus and a Mac to try), updating itself,
and the brainstorm items.

Virtual machines for trying packages may be downloaded (Ubuntu, Fedora); give them little
memory, as the FreeBSD one has (see "FreeBSD notes"), or the computer runs out. The
Ubuntu and Fedora images (`~/.cache/ownoscope-vms/`, 1.4 GB) are kept for testing SCPI
over a real network in phase 6; `target/` may be deleted if wanted.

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
Not in a run. The user picks from here (2026-12-04).

### Ideas
- [ ] A `visa` transport that loads an installed VISA library (NI-VISA, Keysight IO
      Libraries) at run time: on Windows the only way to instruments that keep their
      vendor's USBTMC driver instead of WinUSB (run 55, 2026-12-07). Needs a licence
      check of whatever binding is used, and a machine with VISA to try it

### Asked for by the user (2026-12-07)
- [ ] Probe compensation another way, as an option: from the phase relations of the
      odd harmonics of the 1 kHz square (the user's note: "Ik denk dat de probe
      afregel software naar de fase verhoudingen kijkt van de oneven harmonischen van
      de aangeboden 1KHz blokgolf"). Today `crates/core/src/probecomp.rs` looks at the
      corners in time. Would let faster scopes and probes be compensated with it once
      other scopes are supported
- [ ] macOS: no "Window" menu in the menu bar listing the open windows (views)
- [ ] Updating itself from the update check? **Think it through with the user
      first**: today the program never downloads anything (`src/updates.rs`, the
      first-start question), and this would break that rule

### From the brainstorm
Imported on 2026-12-04 from "Useful engineering stuff" in the artifact "OWNOScope —
feature brainstorm backlog"
(https://claude.ai/artifact/9DdFti44SAWuu2jjBNN6Dk); the number in brackets is its
usefulness score there (0–10). Its "Always-on rewind buffer" was run 36, and runs 37 and
38 took the thresholds, protocol layers, decoders and export.

Working with decoded data:
- [ ] Device and register-map profiles: a file the user can edit gives I2C/SPI
      registers names and scaling ("humidity: 47.2 %") [8]
- [ ] Bus statistics: frames, errors, frames a second, bus load, over time in the
      Trend window [7]

Logs and correlation (uses the timeline of `crates/core/src/timeline.rs`, run 36):
- [ ] Show a timestamped firmware or serial log along the capture timeline [8]. The
      matching of the two clocks is the thing to discuss
- [ ] Mains brownout logging: gapless log and a capture on a sag, to compare with
      outside events [6]

Timing checks and pass/fail:
- [ ] Timing limits from a small spec file (rise, fall, setup, hold), pass or fail on
      the readings [7]
- [ ] Setup and hold check between clock and data [6]. 10 ns a sample at best; builds
      on Delay A→B. Needed for the setup and hold limits above

Rare events and special measurements:
- [ ] Unattended trigger hunt: tries levels and holdoff until a rare glitch is caught
      [7]. What counts as caught is to be defined
- [ ] Score a capture against saved reference traces (rise time, overshoot, ringing,
      spectrum) [6]
- [ ] Stitch captures of a repeating event into a timeline of more than two rails [6].
      One channel has to stay on the trigger signal, so one new rail a pass
- [ ] A short written account of a capture in the report [5]
- [ ] Cable fault finding by reflection (TDR) [5]. 10 ns a sample is about 1 m of
      cable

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
`nusb` has no FreeBSD support, so `crates/instruments/src/usb.rs` uses the system's libusb there. Results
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

## Later (decided 2026-12-06)
Other makes of scope as live scopes. Decided 2026-12-01 not to (ngscopeclient covers
them); reversed 2026-12-06: runs 43 to 57 make the program ready for them
([ARCHITECTURE.md](ARCHITECTURE.md)), and a driver for one waits until such a scope is
at hand. Phase 7 there (more channels, lists from the device, wider samples) comes with
it.

## Not planned (decided 2026-12-02)
Writing CAP or OWON's other formats: their files are read, but there is no backward
compatibility with OWON's software.

## Not planned (the hardware cannot)
Segmented memory without dead time (the history in run 0 is the software stand-in),
delayed/dual timebase, digital (logic analyzer) channels, a frequency counter on the
trigger comparator, LAN/web control on the device itself, true power analysis without a
current probe, eye diagrams or analysis beyond the 25 MHz analog bandwidth.
