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

### Run 51: the core API (phase 5)
Decided with the user (2026-12-06): each front end subscribes and gets its own queue
of events (new frame, status, settings changed remotely, calibration and recording
progress, log lines) with a wake-up callback (the window's asks egui to redraw, so the
capture thread takes no `egui::Context`); the stores are read through read access the
core hands out (lock guards), written only by commands.

Settings, confirmed with the user at the start of run 51 (2026-12-06):
1. The core's API is per setting: a `Change` enum with one variant for every field
   of `Settings` (channel range, coupling, offset, timebase, trigger level, …), plus
   one `Load(Settings)` for what really is a whole setup (a setup file, auto set's
   result, the defaults).
2. The window keeps its local copy for its widgets (they write into `&mut` fields);
   one function compares it before and after each frame and sends the `Change`s,
   tested on its own (it must cover every field). Controls can send their command
   directly later, one at a time.
3. SCPI, MCP, the headless commands and the bench send `Change`s directly.
4. Run, Stop, Single and Force are commands; Single finishing comes back as an event.
   `running` stays in the saved `Settings`.
5. Order, a commit each: the API module and the capture thread behind it; the
   window; SCPI and MCP; the headless commands and the bench; `Shared` private.
- [ ] Commands, state and events in place of `Shared`; a new frame is an event, not an
      egui redraw
- [ ] The window, SCPI server, MCP, the headless commands and the bench use only it

### Run 52: the core crate (phase 5)
- [ ] `crates/core` (`ownoscope-core`) without egui: session, engine, stores,
      procedures, settings, virtual devices, the signal toolkit
- [ ] CLAUDE.md's layout rewritten for the three crates; bench; the window on the scope
- [ ] **Stop: decide with the user whether phase 6 follows now**

Phase 6 is tested over a real network as well: our own SCPI server (`--scpi
--network`) or the mock scope run in one of the test machines (CLAUDE.md, "Package
test machines"), reached from this computer.

### Run 53: SCPI over LAN with a raw socket, and serial (phase 6)
- [ ] First look for crates with a licence fitting MIT (try omariglol's core, see
      ARCHITECTURE.md); use one where it holds up
- [ ] SCPI client: queries, IEEE 488.2 blocks, `*IDN?`, `*OPC?`, error queue, timeouts,
      reconnecting after the network drops, quirks
- [ ] Raw socket transport (SCPI over TCP, port 5025 and others) and serial line
- [ ] The Siglent SDG, the JDS6600 and the test generator moved onto them; tests against
      our own SCPI server, on this computer and from a test machine; the bench's
      generator cases

### Run 54: VXI-11, HiSLIP and finding instruments on the LAN (phase 6)
- [ ] VXI-11 (ONC RPC, port mapper; a crate if one holds up)
- [ ] HiSLIP (synchronous and asynchronous channel, port 4880; a crate if one holds up)
- [ ] Finding instruments: mDNS (`_scpi-raw._tcp`, `_lxi._tcp`, `_hislip._tcp`) and the
      VXI-11 broadcast; the LXI identification page for maker and model
- [ ] Tested against small servers in the tests; no real VXI-11 or HiSLIP instrument
      is at hand: add them to "Not yet verified" in CLAUDE.md

### Run 55: USBTMC (phase 6)
- [ ] A crate for it if one holds up (licence fitting MIT); otherwise USBTMC on `nusb`
      (Linux's `/dev/usbtmc*` kept as another way), udev and Windows notes
- [ ] Tested against a fake only: there is no USBTMC device or test board (user,
      2026-12-06). Add it to "Not yet verified" in CLAUDE.md

### Run 56: a mock SCPI scope over the LAN (phase 6)
- [ ] A mock SCPI scope, served over a raw socket and VXI-11 (`--mock-scpi-scope`, for
      development only): identification, block transfer, rounded settings, changes made
      on the scope itself, a slow network
- [ ] A reference driver for it, through the registry, tested end to end on this
      computer and from a test machine

### Run 57: connecting to a network instrument from the window (phase 6)
- [ ] The source picker lists instruments found on the LAN and takes an address
      (`host`, `host:port`, the transport chosen or tried); saved as a connection string
- [ ] Status and errors of a network connection shown (unreachable, refused, slow);
      the window keeps working while a connection waits
- [ ] Tried with the mock scope in a test machine; the manual's page on connecting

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

### To check later
- [ ] **Bug** "probe corners" (bench) fails now and then with "Too few samples between
      edges" (run 50: once in the full bench, 2 of 10 alone; 0 of 4 on the build before).
      Likely, not proved: an edge cut off at the start or end of the record counts as
      two edges close together (one passing capture had an edge at sample 8). Fix:
      `probecomp::corner_error` ignores edges within a few samples of the record's ends
      (also helps the probe compensation in the window); the bench keeps a failing
      capture under a name of its own instead of overwriting it on the next run. Also
      seen: CH2 undershoots to −0.38 V where CH1 reaches −0.12 V (the probe the user
      knows to be a bit off, or its ground clip)
- [ ] **Bug** Peak detect can give a wrong frequency, period and duty on a fast-edged
      square: 100 kHz at 10 µs/div read 141 or 153 kHz in 3 of 4 captures (duty up to
      99.7 %), sample mode right in 4 of 4 (scope and generator, 2026-12-06). Likely, not
      checked: the (minimum, maximum) pair at a falling edge comes out as low then high,
      an extra crossing (OWON's CAP files show the same, `src/vendor.rs`)
- [ ] Roll mode (500 ms/div and slower) in Auto with the scrollback off keeps nothing:
      the moving trace cannot be looked back at. Decide whether it should be kept anyway
      (user, 2026-12-05; found reading the code, not tried on the scope)

### Asked for by the user (2026-12-06)
- [ ] FFT window: a logarithmic frequency axis, as a setting in its corner popup (off by
      default). The spectrogram has one already (`src/surface.rs`, run with the 3D view)
- [ ] FFT window: besides the line where 8-bit data stops being reliable, the noise
      floor of the spectrum shown, as a setting (off by default)
- [ ] FFT window: the white box of readings on the spectrum (SINAD, THD and the like)
      can be dragged out of the way, so that it does not hide the signals that matter;
      its place is kept
- [ ] Scrollback: an option to hide its strip, or to switch it off altogether (nothing
      kept, no gapless reading). Which of the two, or both, and what each leaves
      working: **discuss when we get to it**
- [ ] The measurements panel below the screen: an option to show or hide it. **Discuss
      first** which other parts of the window need the same option (there are probably
      more), so they are done together and alike
- [ ] The readout at the mouse pointer: an option to show or hide it (one of the parts
      of the item above)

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

Logs and correlation (uses the timeline of `src/timeline.rs`, run 36):
- [ ] Show a timestamped firmware or serial log along the capture timeline [8]. The
      matching of the two clocks is the thing to discuss
- [ ] Mains brownout logging: gapless log and a capture on a sag, to compare with
      outside events [6]

Timing checks and pass/fail:
- [ ] Timing limits from a small spec file (rise, fall, setup, hold), pass or fail on
      the readings [7]
- [ ] Setup and hold check between clock and data [6]. 10 ns a sample at best; builds
      on Delay A→B. Needed for the setup and hold limits above
- [ ] Pass/fail over SCPI for go/no-go testing [6]. The mask test drives the multi
      port, but `src/scpi.rs` has no query for its result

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
