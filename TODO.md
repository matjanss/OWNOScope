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

### Run 33: settings popups on the views; the Display tab goes
Asked by the user on 2026-12-04, after run 32: everything that belongs to one graph or
view is set through a settings icon on it, the same popup as the scope screen's. Then
the inspector's **Display** tab is empty and goes: the views are opened from the icon
rail and the Tools menu (`tools()` in `src/app/inspector.rs`), which have all of them
already. In this order:

- [x] Wider padding inside all popups (SW; user, 2026-12-04: the text is very close to
      the edges). First, so that the popups below are built with it. They share `menu` in
      `src/app/ui_kit.rs` (`popup`, `popup_above`, `popup_below`: `Frame::popup` after
      `menu_style`, so egui's narrow menu margin, as dialogs had before `dialog_frame`):
      give it one margin there, much like `DIALOG_MARGIN` or a little less
      - that covers the scope screen's settings, the measurement settings and the "…"
        menus; also look at the other things that pop up (the Open, Save, Tools and Help
        menus, drop-down lists of `pick`, tooltips are fine as they are) and give those
        with text close to the edge the same
      - look at pictures of them, and check that the screen's popup still fits at 900×560
- [ ] Settings icon on the spectrum, top left (SW): `icons::SLIDERS` opening a popup, made
      as run 32's (`graph_button` in `src/app/display.rs`, `ui_kit::popup_below`;
      `OWNOSCOPE_GRAPH` there for pictures, this one needs its like). Move the spectrum's
      settings from the **Views** card of the inspector (`spectrum_rows` in
      `src/app/controls.rs`) into it, all of them: source, window, scale, unit, top of
      scale, span, start, trace and its reset, marker buttons, finer steps (zoom FFT),
      channel power and bandwidth with its values, phase, 8-bit limit line, quality,
      cursors, frequency list, the note on the timebase
      - no on/off switch in it: the rail, the Tools menu and the view's × do that
      - what the move must keep: a change of source clears the held spectra (now done at
        the end of `views_box`); marker moves and "Centre on the marker or peak" are done
        after the controls; source and window are shared with the spectrogram window,
        which keeps its own controls
      - mind: the popup is long, so it scrolls, and it should not cover more of the
        spectrum than it has to (the spectrum is only part of the window, at 900×560 a
        low one: the popup may reach beyond it); labels and boxes on the plot move clear
        of the icon; a click or drag on the icon must not set the marker, drag a cursor
        or move the span
      - translations, headless tests (also that the popup's controls work by clicking),
        `docs/features/spectrum.md`, `docs/overview.md`, pictures (`tools/docshots.py`)
- [ ] Settings icon on the XY view (SW), top left: phosphor screen with afterglow,
      brightness and replay (`phosphor_rows` in `src/app/replay.rs`), and what else of
      the screen's looks the XY view uses (see `xy_view` in `src/app/views.rs`: grid,
      persistence). The XY view takes the scope screen's place, so without this its
      settings would have no home
- [ ] Settings icon on the zoom window (SW), top left: factor, height with "Whole
      height", and the two hints (drag to zoom, double click to go back; move by dragging,
      wheel for the factor). A click or drag on the icon must not move the zoomed part.
      The drag-to-zoom hint is wanted before the window is open too: add it to the rail's
      tooltip for the zoom window
- [ ] Reference traces behind their own icon on the scope screen (SW), right of the
      settings icon, opening its own popup (user, 2026-12-04): `references_box` in
      `src/app/references.rs` (keep screen, load, each one's switch, name, Δ, save,
      remove, the note); "Load references…" in the Open menu stays
      - the icon must say what it is at a glance: something like a line chart, from the
        Phosphor font (`src/app/icons.rs`), not one already used on the rail (Bode has
        `CHART_LINE`, Trend has `TREND`); tooltip "Reference traces". Look at a picture
        of it beside the settings icon
      - the channel labels move right of both icons, also on a narrow screen; a click or
        drag on the icon takes hold of nothing on the screen
      - typing a name, and the Save and Load file dialogs, must not close the popup
- [ ] Remove the Display tab (SW): `Tab::Display`, `views_box`, `OWNOSCOPE_TAB=display`,
      its translations; the tests that go through it, with a width check for the popups
      in all languages in place of what `nothing_widens_the_inspector` did for these
      cards; `docs/overview.md`, `docs/features/display.md`, `spectrum.md` and every
      other page that names the tab or the Views card

### Run 34: 3D spectrogram
Asked by the user on 2026-12-04, with run 32 (see DONE.md), whose research on graphics
acceleration it rests on.

- [ ] 3D spectrogram view (SW): the waterfall (`src/spectrogram.rs`) as a surface in
      frequency, time and level, in the manner of SignalScope Advanced 2020 (look for
      pictures of it first; only as a model for the look): choice of colour schemes,
      rotate, zoom, and what else those pictures suggest. Left out or simplified on
      FreeBSD and ARM, as the research of run 32 says (`docs/development.md`: project on the
      processor into an `egui::Mesh`, then nothing has to be left out)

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

- [ ] Persistence "Last 10 captures" without colour is the dearest way to draw the screen
      (SW; found by the measurement of 2026-12-04, `docs/development.md` "Drawing load"):
      12 ms a frame, 17 frames a second without a GPU. Count it into the persistence
      picture like the other choices. **Proposed to the user, not to be built without a
      yes.**
- [ ] eframe's `glow` renderer as a fallback where `wgpu` finds nothing (a Pi 3 without
      Mesa's Vulkan drivers does not start; `docs/development.md` "Graphics
      acceleration"). Only once someone has such a Pi.

### High priority
- [ ] Always-on scrollback (SW; asked by the user on 2026-12-04, important). **Ask the
      questions below before planning or building it.**
      Today (`src/history.rs`): finished captures are kept (500, up to 10 000, memory
      only), but not roll mode's moving trace, captures the software trigger rejects, or
      anything untriggered in Normal and Single; a change of timebase, ranges, coupling,
      filter, averaging or acquisition mode clears all; looking back needs Stop. The time
      between captures is never seen (at 100 MS/s well under 1 % is). Gapless sampling
      works only up to 100 kS/s, by joining roll blocks (`src/stream.rs`, now only to a
      file, 5 ms/div and slower).
      Proposed:
      - one timeline to drag back through while it keeps running, with "back to live"
      - up to 100 kS/s a continuous trace in memory (as f32, two channels: 256 MB holds
        about 5 min; as raw bytes about 20 min)
      - faster: captures placed on the same timeline, unseen gaps shown as gaps
      - history that survives setting changes, each stretch with its own settings
      Open questions: mainly for slow signals (continuous), fast ones (past captures) or
      both? In Normal mode, also show the signal while nothing triggers (streaming with
      triggers in software, so only up to 100 kS/s)? How far back, and memory only or
      also disk?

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
