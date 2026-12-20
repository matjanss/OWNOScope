# OWNO Scope — notes for Claude Code

Native viewer for the OWON VDS1022 / VDS1022i USB oscilloscope (Rust, eframe/egui, nusb).
Targets macOS (Apple silicon), Linux, Windows and FreeBSD. No Java/Mono; no libusb except
on FreeBSD.

## Commands
- Build: `cargo build --release` (binary: `target/release/ownoscope`). A Cargo
  workspace: the app at the root, its layers in `crates/` (plain `cargo build` and
  `cargo test` take them all; CI says `--workspace`)
- USB check without the window: `./target/release/ownoscope --probe [connection]`
  (`--list-devices` gives the connection strings; `--probe demo` needs no scope)
- Only one program can use the scope: OWON's own (`com.owon.vds.tiny.Main`) or a window
  left open makes it "busy". Do not end the user's programs; ask
- Picture of the window: `--screenshot shots/now.png` (uses the demo signal;
  set `OWNOSCOPE_LIVE=1` to use the real scope).
- Before committing: `cargo fmt --all`, `cargo clippy --workspace --all-targets`,
  `cargo test --workspace`
  (includes headless drawing of the whole window)
- After changing a decoder or the VCD / `.sr` export: `cargo test sigrok -- --ignored`
  (needs `sigrok-cli`)
- The layered rebuild must not change the commands sent or what comes out of recorded
  sessions: `tests/data/` (`commands.txt`, `blocks.bin.gz`, `sessions/`), checked by
  `cargo test`. A deliberate change: `OWNOSCOPE_BLESS=1 cargo test --
  vds1022::commands sessions` (the data stays at the root; the tests are the core's),
  then read the diff. Recording anew needs the scope and generator and
  `OWNOSCOPE_RECORD=1` (docs/development.md, "What stays the same")
- On the scope without the window: `--autoset`, `--selftest`, `--scpi`, `--mcp`,
  `--trigger-check`, `--calibrate`, `--calibrate-gain <ch> <volts>`
  (both change the user's calibration files; the first needs the inputs disconnected,
  the second a known voltage: ask first)
- With the signal generator wired up: `--bench [name]`, `--siggen "<commands>"`
- A mock SCPI scope on the network (development only; `cargo build --release
  --features mock`): `--mock-scpi-scope [--allow-network] [--delay ms] [--rate B/s]`,
  then `--probe scpi:tcp:127.0.0.1:5025` (docs/development.md, "The mock SCPI scope")
- SCPI client: `--scpi-query <address> <command>…` (try it against `--scpi --demo`)
- Screenshots need an unblanked screen; they give up after 60 s. `OWNOSCOPE_SOURCE=<address>`
  (with `OWNOSCOPE_LIVE=1`) takes a picture on that source, `OWNOSCOPE_SHOT_FRAMES=900`
  waits longer (default 120 frames) for a slow instrument
- A screenshot takes the window size saved in `XDG_DATA_HOME`: for `tools/docshots.py`
  set `DOCSHOTS_DATA` to a folder holding only a copy of the calibration files
- `OWNOSCOPE_VIEWS=fft,spectrogram,trend` opens views at the start (for measuring the
  load; give it its own `XDG_DATA_HOME` so the user's settings stay as they are)
- A terminal inside the VSCodium snap sets `XDG_DATA_HOME` to the snap's folder: set
  it to `~/.local/share` to use the settings, firmware and calibration of the app as
  the user starts it
- Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
  development release, published as a pre-release with notes saying the new functions
  need polishing and the usability must improve; a minor release (0.6.0) is the "sort of
  stable and usable" one
- Release packages: built only for version tags (`.github/workflows/release.yml`; the
  repository is public, so the CI minutes cost nothing). The workflow runs the tests
  unoptimised on slow runners: tests must not depend on speed (try with
  `CARGO_PROFILE_DEV_OPT_LEVEL=0 taskset -c 0,1 cargo test`). Existing tag: `gh workflow run release -f tag=vX.Y.Z`.
  `gh workflow run release --ref <branch>` (no tag) only builds and packages, publishing
  nothing. The packages are made by `packaging/package.sh <platform>`, the native ones by
  `packaging/native.sh <platform>`, into `dist/` (`dist/` may hold the user's own builds:
  look before removing anything). `packaging/install.sh` is the one-line install script
  of the release (`docs/development.md` says how to try it)

- Never `pkill -f "ownoscope --mock…"`: the pattern matches the shell running it and
  ends the command; stop a process by its pid or `pkill -x ownoscope`

## Other projects' code
Nothing is copied from projects read for ideas (sigrok, scopehal, pyvisa-py, FlorentBR
and the like), whatever their licence, MIT and BSD included: they are read to learn how
things work, and our code is written by us. Copying needs the user's explicit approval,
asked for first, naming the code, its source, its licence and why (user, 2026-12-06).
Using crates as dependencies is fine, if their licence lets the program stay MIT (no
GPL).

## Architecture and layout
Three crates, each layer depending only on the one below ([ARCHITECTURE.md](ARCHITECTURE.md)
has the plan and rules; [docs/code-map.md](docs/code-map.md) lists every module, read it
when looking for where something lives):
- `crates/instruments` (`ownoscope-instruments`): the scopes and signal sources behind the
  `Scope` and `Driver` traits (VDS1022 over USB, SCPI instruments over LAN/serial/USBTMC,
  generators). Time and pauses come from a `Clock`, never `Instant::now`, `elapsed` or
  `thread::sleep` in the capture thread or a driver
- `crates/core` (`ownoscope-core`, no egui): capture thread, settings, analysis, decoders,
  stores. Front ends reach it only through its API (`Core::send(Command)`, `subscribe`,
  `Store::read`; docs/development.md, "The core's API"); it reaches scopes only through the
  instrument layer
- the app at the root (`ownoscope`: the window and the other front ends, `src/`)

Rules that are easy to break:
- The app names each core module at its own root (`use ownoscope_core::{…}` in
  `src/main.rs`), so app code says `crate::settings`. Items the app's tests need beyond the
  API are behind the core's `testing` feature: give a new one
  `cfg(any(test, feature = "testing"))`, not `cfg(test)`. Tests find `tests/data/` at the
  workspace root
- Core and tests touch no user files: `data_folder` is set once in `main`
- What a feature keeps between frames is a `State` in its own file, a field of `OscApp`;
  whether a window is open is in `OscApp::open`. Views are `tool_window`s
  (`src/app/tool_window.rs`; `.lively()` for ones that follow every capture)
- Anything that can have a shortcut (a window, Open, Save, Help) goes in the one table in
  `src/app/shortcuts.rs`. Every saved setting is listed in `src/app/files.rs` as layout,
  setup or preference (a test says so for a new one)
- Every text the window shows goes through `tr` (`fill(tr("… {} …"), …)`) and needs a line
  in both `assets/lang/` files (German, French); names shown through `tr(x.label())` must be
  listed in `app/translations.rs`
- Settings and setup files have a `VERSION` (`src/app/mod.rs`): a change of form raises it
  and gets a step in `Saved::migrate`. Capture files hold `Settings` too
- Limits come from the scope that is open (`Settings::limits`, `Capabilities`): no list of
  the VDS1022's outside its driver. Greying and hiding go by `st().limits`
- Never commit the firmware images (OWON's FPGA images are fetched after asking the user,
  `firmware.rs`)
- `docs/` is the user manual; a changed function changes its page and the table in
  `docs/about.md`

## Hardware facts
What was verified on the real scope, generator and testers' logs is in
[docs/hardware-facts.md](docs/hardware-facts.md), with what is **not yet verified**.
Read it before touching the VDS1022 driver, triggers, roll mode or calibration, and
verify a protocol fact on the scope rather than trusting another project's description.
The few that bite most:
- Only one program can use the scope; a stopped program may leave data blocks waiting
  (the driver drains them)
- Slope mode bit and negative-pulse condition codes differ from FlorentBR's description;
  an arming level of -128 never arms (the driver keeps ±126)
- Roll mode (500 ms/div and slower): the first samples are junk, `ROLL_LAG` leaves out 8
- GND coupling grounds nothing: coupling codes 2 and 3 read as AC; the driver overwrites a
  grounded channel's samples with its zero position, as OWON's program does
- Never ask a Rigol a command its firmware may not know (a hung LAN port needs a power
  cycle); each hang of a Siglent costs its owner a trip: keep fetch series short and spaced

## UI standard
An option or setting is changed in one place only. Shortcuts to it (rail icons, keys, a
menu item or button that opens or shows something) are not a second place (user,
2026-12-10).
General behaviour of the program goes in the Settings window; what changes how a graph or view
looks, or steers that feature, goes in the popup of its corner icon (`corner.rs`), not
in the inspector (user, 2026-12-04 and 2026-12-10).
A value that can be picked from a list and also set by hand is one box that is typed
into, with an arrow for the list (`ui_kit::type_or_pick`; user's choice, 2026-12-02):
never a field with a list or a second box beside it.
In the main window every graph is its own rounded panel (`Palette::graph_block`), the
cards under them share its width, a graph's corner icon is at `corner::on_graph`, and
every panel but the scope screen's has an × top right (user, 2026-12-10).
A box of text on a graph is drawn with `Palette::movable_box` (`src/app/text_boxes.rs`),
after the graph's own `allocate`, under a name that starts with its graph's
("spectrum/marker"); the rows along the top of the scope screen and axis labels stay
fixed (user, 2026-12-11).
Windows, tabs and dialogs are built with `ui_kit`: `group` cards, `segmented` for a few
choices, `pick` for lists, switches (`toggle_row`) instead of tick boxes, `value_box`
for numbers; in the narrow inspector `line` for a name and its control and `choose`
(drop-down where the words do not fit). `nothing_widens_the_inspector` checks the width.
Dialogs and notices must look finished (user, 2026-12-02): `ui_kit::dialog` (or
`dialog_frame` with `title`) gives the margin and the title; never `ui.heading`, a bare
`egui::Modal` or `Frame::popup` for them, and no font sizes of your own: the style's
text and `ui_kit::TITLE`. Look at a picture of a new window before calling it done.
## Test signal generator (`tools/siggen`)
ESP32 firmware (pioarduino, platform version pinned) that makes known signals from text
commands over USB serial; commands in its README. In that folder: `pio test -e native`,
`pio run`; run both before committing changes there.
- Uploading firmware to the board needs no asking (permission given 2026-11-30); its
  program may be overwritten without a backup; uploads at 115200 only
- The board is an ESP32-WROVER (38 pins, CP2102) from the user's opensights project.
  Wiring: GPIO25 → scope CH1, GPIO26 → CH2, grounds joined, probes ×1. GPIO16/17 belong to
  the PSRAM
- `--bench` (179 tests, about 14 min): run it after changes to capture, trigger, readings,
  decoding or auto set, and add a case for new features the generator can feed. Results and
  what failing cases usually mean: docs/hardware-facts.md ("The test generator's bench
  run"). A failure in the eight "auto ranging" cases is a fault to look into

## Manual
Pictures: `tools/docshots.py [name…]` (needs the scope and the generator wired up; see
`docs/development.md`). `--screenshot` embeds the views in the window.
`docs/` is the user manual (index: `docs/README.md`); `README.md` only describes and
links. A changed function changes its page, and the table of what has been tested in
`docs/about.md`. Release packages carry the manual (`.github/workflows/release.yml`).

## Names
"OWNO Scope" where people read it, `ownoscope` for binary, package and release files.
The spellings `OWNOScope` (storage folder, captures' first line, repository) and
`owonscope` (settings key, `owonscope-siggen`) stay on purpose: changing them loses
saved data or needs a generator upload.
## More than two channels (runs 78 and 79)
- `MAX_CHANNELS` (4, `ownoscope_instruments::scope`, also `crate::settings::MAX_CHANNELS`)
  is the room, `Settings::channels()` what the scope has: arrays of a channel's things are
  `[T; MAX_CHANNELS]`, loops over `0..MAX_CHANNELS` skip what is off or `None`. Something
  saved per channel needs `settings::padded` or `read_list` so that files of two read
  (RON writes the array as a tuple: test with a stored `Saved`, not only JSON)
- A stored channel number is a `Chan` (`settings.rs`), which indexes only lists of
  `MAX_CHANNELS`; a choice of a channel the scope has not got is kept. `.index()` gets past
  that check: look at what it indexes
- Where two channels are used (two-line decoders, split view, math, XY, Bode) they are a
  `Pair` (`settings.rs`), chosen with `decoding::pair_lines`; `MATH_CURSOR` and
  `logger::MATH` come after the channels. Still on CH1 and CH2: power analysis's volts and
  amps (BACKLOG.md). **CH3 and CH4 on real scopes: nothing tried.**
- Settings and setup files have a version (`VERSION` in `src/app/mod.rs`): a change of
  form raises it and gets a step in `Saved::migrate`. Capture files hold `Settings` too
- `OWNOSCOPE_DEMO_CHANNELS=4` gives the demo four inputs, for pictures (`--screenshot`)
- A `.min(1)` on a channel number is a hidden two-channel limit: look for them

## Where things are
TODO.md open features, BACKLOG.md the rest, DONE.md finished work, TESTPLAN.md bench tests
still to do. Libusb on Linux, the package test machines and the cross-platform type checks:
[docs/dev-machines.md](docs/dev-machines.md).

## Working through the list
The user is on a Pro plan and clears the session between runs to save usage.
"Do the next run" (or "the next items") means the next run planned in TODO.md or the items of BACKLOG.md that the user picks:
- build only that run's items, one after the other, with tests; no subagents unless asked
- run the checks above; try it on the scope if it is plugged in
- do not wait for the user: build and try what the present wiring allows, and put what
  needs rewiring, disconnected inputs, a meter or a look at the screen under "Your
  tests" in TESTPLAN.md. Do not run `--calibrate`. If screenshots time out, note it
  and go on
- commit each item on the run's feature branch as soon as it works, and tick it off in
  TODO.md in that commit, so a session that is cut short loses little
- finished runs and items then move from TODO.md to DONE.md; TODO.md holds open work only
- when the run is done, merge into `main`; push only when asked
- add results and bench tests to TESTPLAN.md, update the manual in docs/
- anything a later session needs goes into these files, not only into the chat
- **Do not stop mid-run** (user, 2026-12-20): once the run's items are agreed, work through
  all of them in one go. Do not end a turn with a summary and a question while items are
  open; the only reasons to stop are the whole run being done or a real block (hardware
  gone, a decision only the user can make, something destructive). Long jobs (picture
  retakes, bench runs) go in the foreground, or in the background only while other items
  are being worked on: never end a turn just to wait for a background job. Permissions
  already given stand (uploading the test generator's firmware, taking pictures on the
  connected scope): do not ask again. What was left over goes into TODO.md, then carry on
  to the next item
- Pictures on macOS (run 101): `tools/docshots.py` works there (it finds
  `/dev/cu.usbserial*`, works in a copy of the data folder under a fake `HOME`, and
  downscales the Retina picture to 1360 x 820). Live pictures need a wait in wall-clock time,
  not frames: `OWNOSCOPE_SHOT_FRAMES` per shot (default 1200; roll mode 20000)
- finish by saying it is a good moment to type `/clear`
- do not start the cross-platform build unless asked
