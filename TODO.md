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

### Run 39: split scope view, charge counting
Put together by the user on 2026-12-04, agreed in detail on 2026-12-05.
- [x] Split scope view (agreed 2026-12-05): off, stacked or side by side, one pane for
      each channel that is on; every pane is a whole screen drawn smaller (all divisions,
      same settings); math in its own pane or with a channel, chosen in the screen's popup
      (`src/app/panes.rs`)
- [ ] Charge counting (agreed 2026-12-05): a window of its own. mAh through a shunt on
      CH1; with CH2 on the battery voltage also mWh and a curve of voltage against mAh.
      Every sample at 5 ms/div and slower with the scrollback on; otherwise from
      captures, marked as an estimate with the share of time seen. **Zero** button for
      the offset, saying what it subtracts. Start, Stop, chart, Save CSV

### Run 40: one store for looking back (scrollback and capture history merged)
Agreed in outline with the user on 2026-12-04. The scrollback becomes the only store.
Faster than 5 ms/div it holds captures, as now; at 5 ms/div and slower the continuous
samples, with captures as marks on them (the samples are not copied or replaced).
- [ ] Marks (SW): trigger place, triggered or an Auto picture without one, matched the
      software trigger, failed the mask, frequency counter value, overload. Roll mode
      gets marks where a trigger is found (`softtrig` gives the places). A capture is cut
      out of the samples when needed; probe correction is the one in use at the time,
      not today's
- [ ] Averaging (SW): keep the averaged result beside the raw samples, in 8 bits like
      them (user: 16 bits would suggest an accuracy that is not there). Filters and high
      resolution are not stored: they are applied again with the stretch's settings
- [ ] "Scrollback off" means captures only, without continuous reading (the scope
      triggers itself, the multi port works), so there is always something to look back
      at. One memory limit replaces **Keep** 100 to 10 000
- [ ] One control (SW): the strip. The history bar and the Capture history card go; the
      strip gets capture "n of N", time since the one before, captures a second and share
      of time seen, Play, PgUp / PgDn, stepping capture by capture, Search…, Save series…
      (asks for the time range; default what the strip shows) and Clear. **Open series…**
      puts its captures on the strip
- [ ] Search over the whole timeline (SW): where = this screen, what the strip shows
      (default) or everything. Edge, pulse and runt look at all samples, between captures
      too; readings and rarest values at captures, and at screen-wide pieces where a
      continuous stretch has none. Averaged values at captures, filtered raw samples
      between them (noisier: say so in the manual). Long stretches filtered in
      overlapping pieces; in the background with progress and cancel; ranges may differ
      (compare in volts, say what was too coarse and left out); the scope keeps measuring
- [ ] Move the other users of the history over: mask failures (marks, instead of
      replacing the list), series files, `--capture`, and the spectrogram, held spectra
      and Bode sweep, which only need each new capture (a short queue)
- [ ] Manual: set out very clearly what the scope's trigger and the program's trigger
      (scrollback, 5 ms/div and slower) are each good and bad at, and tell the reader to
      switch the scrollback off for what it disables: the multi port's trigger pulses,
      the scope's own trigger for pulses shorter than a sample, and whatever else the
      code shows. For short pulses say first to switch on **peak detect**: with it both
      triggers caught every pulse down to 200 ns (measured 2026-12-05, "Facts verified"
      in CLAUDE.md). Say it where the reader meets it too (scrollback, triggers, multi
      port, troubleshooting pages) (asked by the user on 2026-12-04)

### Run 41: searching decoded frames
After run 40, so that it is built on its search and strip (user, 2026-12-05).
- [ ] Search and filter decoded frames ("next write to 0x50") [7]. The protocol
      trigger already matches fields (`src/softtrig.rs`); `src/search.rs` knows only
      waveform events. Over the whole timeline, the continuous stretches too: decode
      long stretches in pieces without cutting a frame in two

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
Not in a run. The user picks from here (2026-12-04).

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
