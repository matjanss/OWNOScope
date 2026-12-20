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

## Architecture
The program is being rebuilt in layers (runs 43 to 57): front ends on a core without a
window, the core reaching scopes only through an instrument layer. Plan, target and
rules: ARCHITECTURE.md. Since run 52 the three crates stand (layout below); phase 6
(runs 53 to 57) adds the SCPI transports and network instruments.

### Branch `multi`
Runs 43 to 61 were done on the long-lived branch `multi`, kept apart so that it could be
thrown away (user, 2026-12-06). The user had it merged into `main` on 2026-12-07, ahead
of release 0.6.0: since then runs start from `main` and are merged into it again, as
"Working through the list" says; `multi` is not used any more.

## Layout
Three crates, each layer depending only on the one below (ARCHITECTURE.md): the
instruments in `crates/instruments` (`ownoscope-instruments`), the core in
`crates/core` (`ownoscope-core`, no egui) and the app at the root (`ownoscope`: the
window and the other front ends). Paths below are given in full.

### Instruments (`crates/instruments/src/`)
- `owon_vds.rs` the VDS1022 driver: USB protocol, flash/calibration parsing, FPGA
  upload, data frames, talking through the `Link` trait; `configure(&Setup,
  Acquisition)` (roll mode and streaming are asked for, the multi port's output is the
  driver's state); `owon_vds/` the calibration procedures and values, the FPGA image
  table and its checks, the joining of streamed blocks; `owon_vds/device.rs` the
  VDS1022 behind `Scope` and its `Driver` (opening, firmware request, captures and
  chunks, calibration and multi port extras; the capture thread reaches the scope only
  through it since run 48)
- `link.rs` the `Link` trait (test fakes, recorder and replay in `link/fake.rs`,
  feature `fake`, which the core's and the app's dev-dependencies turn on); `usb.rs` the
  bulk transfers under it (`nusb`; the system's libusb on FreeBSD and with the `libusb`
  feature, which the app passes on), listing devices and `changes()` (plug-in events;
  none on FreeBSD); `registry.rs` the drivers, what they claim and connection strings
  (`owon-vds:usb:<serial>`; the VDS1022's USB serial is always "VDS1022", so its
  serial is the flash's, known once open); `hex`
- `clock.rs`: the capture thread and the driver take their time and pauses from a
  `Clock` (a stepping one in tests); do not call `Instant::now`, `elapsed` or
  `thread::sleep` there
- `scope.rs`, `scope/` (`setup.rs`, `capabilities.rs`, `mock.rs` with feature `fake`)
  and `driver.rs`: the instrument interface (docs/development.md, "The instrument
  interface"); `mock_scpi.rs` the reference SCPI scope driver (claims only the mock by
  `*IDN?`), `owno_scpi.rs` another OWNO Scope's SCPI server with its VDS1022 (`:SETup`
  carries a whole `Setup` in volts at the input, `:CAPTure:NEXT?` a capture; both sides
  of the text are there, the server's half is in `src/scpi.rs`; the command names are
  `owno_scpi::command`), `mock_scpi/server.rs` the mock SCPI scope (feature `fake`; the app's
  `mock` feature gives `--mock-scpi-scope`, `src/mock_scope.rs`; with `--sds1104xe` the fake
  Siglent). `sds1104xe.rs` the Siglent SDS1104X-E (run 81; since 0.6.7 also SDS1204X-E, SDS1102X-E,
  SDS1202X-E, channels from the name, never surveyed) on the thin `client.rs`; its rules are from `tools/survey/FINDINGS.md`, the recording beating the guide;
  `sds1104xe/fake.rs` the fake made from the recordings. Other makes' scopes: the
  drivers of runs 73 to 76 (Siglent, Rigol, Hameg) were deleted in run 81 (git has them, and
  0.6.5 is the last release with them). `link/log.rs` the traffic log testers send
  (`--scpi-log`, `src/scpi_log.rs`). An address in a
  connection string (`scpi:…`, VISA) is asked `*IDN?` (`registry::identify`) and the
  drivers claim it from `Scan::scpi`
- `link.rs` also has `MessageLink` (whole messages, `Fault`: timeout, lost, failed);
  `link/stream.rs` messages over a byte stream (line feed, blocks counted);
  `transport.rs` raw sockets, serial lines, device files and their addresses
  (`scpi:tcp:host:port`, `scpi:vxi11:host[:portmap]:inst0`, `scpi:hislip:host:hislip0`, VISA
  resource names read too); `vxi11.rs` (`vxi11/rpc.rs` ONC RPC and the port mapper)
  and `hislip.rs` the LAN instrument protocols, each with a small `server` for tests
  (feature `fake`); `lan.rs` finding instruments (mDNS, VXI-11 broadcast, LXI page;
  `--list-devices --network`); `usbtmc.rs` USBTMC/USB488 over a `Bus`
  (`usbtmc/fake.rs` the device side for tests, feature `fake`; `usb/tmc.rs` the bus on
  `nusb` or libusb, listing, detaching Linux's `usbtmc` driver; `scpi:usbtmc:vid:pid[:serial]`,
  VISA `USB0::…::INSTR`); `client.rs` what every driver of a
  text instrument talks through (blocks, `*IDN?`, numbers with units; closes on a timeout
  or a lost connection; `again_if_lost` and `errors` only where a driver asks, nothing on
  its own; standard and connection handling only, no vendor's peculiarity;
  docs/development.md, "SCPI instruments"). The older client `scpi.rs`, with quirks and
  recovery built in, went in run 84
- `generators.rs`, `generators/`: `Signal` carries `burst` and `modulation` (run 89),
  `Source` has `fire` and `sequence` beside `set`; the card's new controls show only where
  `Kind::modes()` (test generator, sound output). The test generator (`siggen.rs`, serial; the app
  names it `crate::generator`), Siglent SDG (SCPI), JDS6600 (serial), behind `Source`,
  which takes a `Signal` (only the test generator tried on hardware). Its DAC waves go
  out by DMA (run 88): the chip converts twice as fast as told, and one stream takes
  both DACs (a cosine beside it would repeat the wave). A block of 256 samples lasts
  640 µs and can take 570 µs to make (run 89): `tools/siggen/lib/siggen/wave.cpp` works in
  short passes over it, one job each; a new feature there is a pass or a loop of its own,
  timed on the board with everything on for both channels

### Core (`crates/core/src/`)
The app names each of its modules at its own root (`use ownoscope_core::{…}` in
`src/main.rs`), so the app's code says `crate::settings` as before. Items the app's
tests need beyond the API (`Store::lock`, `testutil`, the I2C test bus
`decode::i2c::testing`, `Raster::hits`) are behind the core's `testing` feature, which
only the app's dev-dependency turns on: give a new one `cfg(any(test, feature =
"testing"))`, not `cfg(test)`. Tests that read `tests/data/` find it at the
workspace's root (`vds1022::blocks::data`).
- `data_folder.rs` the user's data folder (calibration, firmware): the front end names
  it once at the start (`data_folder::set(eframe::storage_dir("OWNOScope"))` in
  `main`); unset in tests, so they touch no user files
- `vds1022.rs` re-exports the driver and holds the tests of its commands and recorded
  sessions (they start from `Settings`); `setup.rs` turns `Settings` into a `Setup`
  and back, and has `setup::configure` (for `--trigger-check` and the tests of the
  command lists); `devices.rs` the registry for the session and `--probe` (opening
  with firmware and the device store), what is typed into the source picker
  (`typed`: a host alone becomes `scpi:lan:host`, tried over HiSLIP, VXI-11 and a raw
  socket) and the LAN search's list (`on_lan`, `Command::SearchLan`)
- `acquisition.rs` the capture thread (`Runner`: each step the session, then the
  engine), `Frame`, `Shared` (private to it), the software trigger's crossing search;
  `acquisition/api.rs` the core's API (run 51): `Core::send(Command)` (a `Change` per
  setting, `Load`, Run/Stop/Single/Force, the stores' commands), `subscribe` (an event
  queue per front end with a wake-up call), `Store::read`. Front ends use only it
  (docs/development.md, "The core's API"); a window's server gets `Core::another`;
  `acquisition/session.rs` having a device (finding the scope, opening it through the
  driver, or the demo or the sound input, firmware, status, calibration requests;
  nothing while the engine captures, unless it fails or a request needs the scope;
  an address is asked `*IDN?` in a thread of its own, so nothing waits on the network);
  `acquisition/engine.rs` (with `engine/`: `frames.rs`, `record.rs`, `feed.rs`, `tests.rs`)
  capturing from the open `Scope` (triggered, roll, recording;
  frames, averaging, feeding the stores), whichever device it is: the demo signal
  (`demo/scope.rs`) and the sound input (`sound/scope.rs`) are opened by the session as
  devices since run 49
- `analysis.rs` everything derived from one capture (pure, tested)
- `autoset.rs` auto set state machine; `processing.rs` filter/averaging/high
  resolution; `calibration.rs` where self-calibration (zero values, and gain from a
  known voltage; the procedures are the driver's) is kept: per scope, in the data
  folder; `export.rs` capture files (CSV with a settings line; `from_csv` also reads
  files without one); `spectrum.rs` FFT, held spectra, quality; `decode.rs` logic
  thresholds and UART, `decode/` I2C, SPI, CAN (also FD), LIN, 1-Wire, K-line,
  smartcard, USB, infrared, magnetic stripe, PN532 frames (from CAN on they share
  `events.rs`) and `split.rs` (one wire seen from both ends), `quadrature.rs`,
  `ps2.rs`, `wiegand.rs`, `stack.rs` (Modbus, NMEA, AT and MIDI messages read from the
  UART's characters); `levels.rs` the signal's two levels, for thresholds and trigger
  levels (a spike must not move them); `persistence.rs` counts behind persistence
- `stream.rs` gapless recording (the file; the joining of roll blocks is the driver's;
  the capture thread drives it); `timeline.rs` the only store for looking back:
  samples, and captures as marks on them (pure) and `acquisition/live.rs`, which reads
  without gaps for it up to 100 kS/s and triggers in the program
  (`Command::Scrollback`: only the window switches it on); `counter.rs`,
  `correction.rs` frequency counter, probe correction
- `limits.rs` what the settings may be on the scope that is open: `Settings::limits`, its
  `Capabilities` (the VDS1022's until one was opened), `fit` (the nearest it has),
  `step_volts`, `step_time`. Since run 77 `volts_per_div` (at the input) and
  `time_per_div` are numbers: no list of the VDS1022's outside its driver, old files and
  tests; greying and hiding in the window go by `st().limits`
- `declog.rs` the decoded log: one channel read without gaps (`Live::add` feeds it in
  `acquisition/live.rs`, as it feeds the charge count; `Shared::declog_on` makes the
  engine read without gaps even with the scrollback off), cut into characters and
  messages, written as CSV, text, raw bytes or JSON lines; `hunt.rs` the trigger hunt
  (a state machine like the sweep, driven by `src/app/hunt_window.rs`)
- `search.rs`, `timeline_search.rs` (search over the timeline, in a thread),
  `recent.rs` (a short queue of new captures), `mask.rs`, `logger.rs`, `charge.rs`
  (charge counting; the capture thread feeds it every sample where it reads without
  gaps) pure parts of those features; the capture thread feeds timeline, mask test and
  logger so none misses a capture while the window is idle; `beep.rs`
- `softtrig.rs` triggers made in software (the capture thread drops captures that do
  not match; in roll mode it gives the trigger places; its `tokens` are the decoded
  fields, shared with the search for decoded frames), `autorange.rs` ranges and level
  that follow the signal (the numbers are agreed: docs/features/following-the-signal.md,
  "Following the signal"; `autorange/sim.rs` tests it against a simulated converter)
- `selftest.rs` zero and noise of every range (a state machine like auto set)
- `formula.rs` math expressions (`MathOp::Formula`, kept `Copy` in a fixed buffer),
  `picture.rs` SVG of a whole capture
- `signal_files.rs` WAV and `.oszi`, `sound.rs` the sound input (`cpal`, any device and rate, the recording programs the fallback; `sound/scope.rs` as a scope with one timebase of its own rate that streams every sample), `edit.rs` cutting
  captures, `phosphor.rs` (used by `src/app/replay.rs`, and the scope screen's digital
  phosphor in `src/app/digital.rs`), `convert.rs` export formats, `report.rs` the HTML
  report (filled in by `src/app/report_gather.rs`), `vendor.rs` OWON's BIN / CAP / CSV
  (layout learnt from Oszi Waveform Analyzer, GPL: no code or samples from it here),
  `probecomp.rs`
- `bode.rs` frequency response (pure), `sweep.rs` its stepped sweep (a state machine
  like auto set), `stimulus.rs` the sources a sweep and the card set, and what each has
  (`Kind`; the generators are the instruments'), `stimulus/sound.rs` the sound output
  (`cpal`: building on Linux needs `libasound2-dev`)
- `measure.rs` measurements and delay between edges (with statistics)
- `surface.rs` the spectrogram in three dimensions (pure: camera, back-to-front order,
  triangles; `src/app/spectrogram_window.rs` draws axes and cursor)
- `spectrogram.rs`, `eye.rs` (bit clock recovery), `jitter.rs`, `power.rs` pure parts
  of the analysis windows (zoom FFT is in `spectrum.rs`); `jitter/breakdown.rs` the
  jitter's parts (a part is claimed only when it stands out: after a change to that,
  `cargo test breakdown -- --ignored` tries many signals that must get none; no
  dual-Dirac fit, which invents jitter in pure noise). The record's first samples,
  left of the screen, can be junk: take `Frame::on_screen`
- `settings.rs` settings; `demo.rs` demo signal (`src/app/demo_scene.rs`: the signal
  and settings a window gets without a scope; only on in `OscApp::new`)
- `firmware.rs` fetches the firmware a driver asks for (`driver::Request`: for the
  VDS1022 OWON's FPGA images V1..V5) after asking the user and caches it under its name
  in the data folder (which images and their checks:
  `crates/instruments/src/owon_vds/firmware.rs`). `OWNOSCOPE_DIALOG=firmware` shows
  the dialog in a screenshot. Never commit the images to this repository.

### App (`src/`)
- `main.rs` the command line and the start of the window; names the data folder;
  `scpi_query.rs` `--scpi-query`;
  `output.rs` `println!` that does not panic when the reader has gone
- `headless.rs` runs auto set without a window (`--autoset [--demo]`); `capture.rs`
  `--capture`; `awake.rs` keeps the computer awake
- `scpi.rs` remote commands through the core's API (no files touched), `server.rs` the
  TCP port (this computer only unless allowed; web requests cut off),
  `app/remote.rs`; `mcp.rs` `--mcp`, tools made of those commands (nothing but
  protocol messages may go to its standard output)
- `bench/` bench tests (`cases.rs`)
- `macos_menu.rs` the "Window" menu of macOS (the system lists the windows in it; only
  type-checked here: the user tries it on a Mac); `capture.rs` also `--log-decoded`
- `updates.rs` (`updates/apply.rs`: the replacing of the running program per system, `.old` kept until the new one has run, roll-back, cleaning of `updates/` in the data folder) the releases on GitHub (notes, pre-releases), the checked download for macOS and
  Windows (`download`: the project's release page only, `SHA256SUMS`, nothing left on a mismatch),
  and Linux/FreeBSD's install through the built-in `packaging/install.sh` (`install`; `OWNOSCOPE_ROOT`
  names the root command, `pkexec` from the window); `--update-check` says what it would do.
  `app/update_notice.rs` the
  first-start question (three levels: `UpdateMode`), the background fetch of the automatic level
  and the notice. Nothing is downloaded unless the user chose *Install updates automatically* or
  clicked Update now (runs 104 and 104b, user, 2026-12-20; before them the program never downloaded anything)
- `app/files.rs` setup and layout files, Reset setup and Reset UI: every saved setting
  is listed there as layout, setup or preference (a new one too: a test says so)
- `app/outputs.rs` the signal sources the window drives, a thread each, one device one
  user; `app/generator_card.rs` the Signal generator card under the Trigger card (run 87)
- `app/` window: what a feature keeps between frames is a `State` (or the like) in its own
  file, a field of `OscApp`; whether a window is open is in `OscApp::open` (`Open`,
  `app/mod.rs`). `screen.rs` plot (and the wheel over it), `layout.rs` the parts of
  the window that can be hidden, `panes.rs` how a split screen is shared out,
  `text_boxes.rs` (boxes of text that can be dragged), `controls.rs` side panel (`inspector.rs`: channel, Timebase and Trigger cards),
  `shortcuts.rs` (the icon rail, the Tools menu and the one table of everything that can
  have a shortcut: a new window or Open, Save or Help item goes there;
  `rail_settings.rs` its tab in Settings), `corner.rs` (the icons and popups of settings in the corners of the screen
  and views; those of cursors and math and of decoding are floating windows that stay
  open; `OWNOSCOPE_POPUP=name` opens one for a picture),
  `spectrum_settings.rs`, `readouts.rs`, `decoding.rs`, `toolbar.rs`, `display.rs`,
  `references.rs`, `trend.rs`, `timeline_bar.rs` (the one strip for looking back),
  `search_window.rs`, `mask_window.rs`, `logger_window.rs`, `spectrogram_window.rs`,
  `eye_window.rs`, `jitter_window.rs` (`jitter_breakdown.rs`), `power_window.rs`, `tool_window.rs` (views as
  system windows drawn by themselves, reaching the program through the `Shell`'s lock;
  inside the main window in tests; their pin keeps one on top, which Wayland ignores), `spectrum_cache.rs`, `theme.rs` (dark and light
  palettes, settings window; draw colours come from here)
- `lang.rs` German and French (`assets/lang/`): every text the window shows goes
  through `tr` or `fill(tr("… {} …"), …)` and needs a line in both files
  (`app/translations.rs` tests it; names shown through `tr(x.label())` must be listed
  there)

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
- Uploading firmware to the board needs no asking (permission given 2026-11-30).
- The board is an ESP32-WROVER (38 pins, CP2102) taken from the user's opensights
  project. Its program may be overwritten without a backup. Uploads at 115200 only.
- Wiring: GPIO25 → scope CH1, GPIO26 → CH2, grounds joined, probes ×1. GPIO16/17
  belong to the PSRAM.
- Uploaded and checked 2026-11-29; uploaded again 2026-11-30 with the `can`, `lin` and
  `onewire` commands, on 2026-12-03 with room for patterns of 4000 changes, and on
  2026-12-08 with `wave`, `ramp` and `float`.
- Run 89 added "bursts", "modulations" and "sequences" (182 in all)
- `--bench` has 179 tests (about 14 min; all passed after run 65 on 2026-12-08,
  "jitter parts", "decoded log" and "trigger hunt", added since, on 2026-12-09, and
  "couplings" on 2026-12-10; "generator card", 2026-12-17). 178 of 179 passed on
  2026-12-17 with the DMA firmware of run 88; the one left, "generator card", passed after.
  "scpi over tcp" (CH2 Vpp) and "probe corners" are marginal. The eight "auto ranging"
  cases passed 20 times in a row then: a failure of one is a fault to look into
  (`--bench "auto ranging"` runs them alone; `OWNOSCOPE_AUTORANGE_LOG=1` says why).
  "turned down" failed 3 of 11 times on 2026-12-15, then 0 of 20 (0.6.4 and 0.6.6): see
  `docs/history/testplan-results.md`; CH1's square had larger spikes then.
  With a probe off the generator (once on the probe compensation output) the cases of
  that channel and the serial cases fail, and so do the Bode cases.
  If many cases read the other channel, the probes are swapped; if only fast squares
  fail on one channel, look at its ground clip. Run it after changes to capture, trigger, readings,
  decoding or auto set, and add a case for new features the generator can feed.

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

## Facts verified on real hardware (Linux unless noted, 2026-11)
- Scope enumerates as 5345:1234, board V5.0.1; commands, flash read, FPGA check and
  two-channel data capture work; 1 kHz probe-comp signal measures correctly.
- A program stopped while the scope streams leaves whole data blocks (5211 bytes)
  waiting; the next one must drain them before reading the flash.
- Linux needs a udev rule (see docs/installation.md); the app detaches the kernel serial driver.
- Triggers: edge, pulse width, slope, holdoff and levels to ±5 divisions work. The slope
  mode bit and the negative-pulse condition codes differ from FlorentBR's description
  (`trigger_word` in `crates/instruments/src/owon_vds.rs`): verify protocol facts from there on the scope.
  An arming level of -128 never arms; the driver keeps it within ±126.
- Roll mode (500 ms/div and slower): `GET_DATA` always answers with the newest samples,
  the latest at the end, moving on by single samples; the first three are junk. The
  cursor in the header counts in eights and restarts when settings are sent: not used.
  The first 4 samples counted after settings are sent are still older ones (`ROLL_LAG`
  leaves out 8).

- Peak detect: pairs of samples are minimum and maximum, from 50 MS/s down and in
  roll mode (150 ns pulses always seen). Which comes first changes between captures:
  do not rely on it. At 100 MS/s it changes nothing, so the program leaves it off.

- Self-calibration: offsets settle within 80 ms, but the first capture fetched after a
  change was made while they moved and is dropped.

- macOS (Apple silicon): the user confirmed the 0.1.0 release package working
  (2026-11-29).

- GND coupling grounds nothing (2026-12-10): coupling codes 2 (GND) and 3 read as AC.
  OWON's program overwrites a grounded channel's samples with its zero position; our
  driver does the same (`owon_vds/device.rs`).

- One channel switched off: the highest sample rate stays 100 MS/s (timebase divider 1;
  with 0 no capture arrives), but captures come about a third faster (45/s against 34/s).

- The generator's `pair` delay is only as fine as its timers: at some frequencies a
  2 µs delay comes out as 0, so use the delay in its answer. Its sine is far from the
  frequency asked for (127 Hz for 200).

- Streaming (`Acquisition::Stream`): for about 15 ms after it (13 samples at 1 kS/s) the
  memory holds samples never written, beyond the 8 old ones; peak detect streams too,
  and the cursor and the joining work down to 500 S/s.
- OWON's files (program 1.1.5-cf19): 20 divisions per record, trigger position in
  fiftieths of a division from the middle (positive = left), CAP frames are
  (max, min) pairs, converter ends at ±125 counts. The program is installed in
  `/opt/owon-vds-tiny`.

- Noise with the generator holding both inputs at 0 V (probes ×1): 4 to 5 counts RMS
  at 5 mV/div (0.9 mV), under 2 counts from 20 mV/div up; zero within 0.8 counts.

- Without new generator firmware, any single-line waveform can be sent with `pulse`
  commands (`at=` places them) and shown upside down with the channel's invert.

- External trigger: bit 0 of the trigger word with `SET_MULTI` 2 (as OWON's program
  builds it) stops all triggering on the channels with nothing wired.
- Alternate trigger: one `SET_TRIGGER` word per channel (bit 15, channel bit 14, slope
  bit 13, pulse bits 13 and 8), each followed by its values and `SET_EMPTY`. There is no
  sweep mode: captures come always, and `GET_TRIGGERED` says which channels triggered.
- Holdoff works as set up to 30 s (the field reaches 102 s).
- The record cannot be longer: any `SET_DEEPMEMORY` gives the same 5100-sample block.
- The 100 trigger bytes are a copy of samples 2490..2589 at the same rate, so there is
  no trigger time finer than a sample: equivalent-time sampling is not built.
- Converter: 8 bits, every code appears; code widths vary by about ±0.3 steps (CH1 even
  codes 1.7 times as frequent as odd ones).
- No trigger types besides edge, video, slope and pulse found. Bit 9 of the edge word
  (FlorentBR: coupling; OWON's program: always 0) changes nothing.
- Roll mode with `SET_DEEPMEMORY` 5120 (pre-trigger the same, post 0): the header's
  cursor counts new samples modulo 5120 to within ±7, at 5 to 250 kS/s (at 5103 it
  stands still from 25 kS/s up). While two blocks are fetched, CH2's oldest 7 ms are
  written over.
- OWON's Java program (`javap` on its jar, read for protocol facts only, no code taken)
  agrees with the trigger words above; `TinyTrgSubmitHandler` builds them. It places
  fast traces by interpolating the trigger bytes.

- The amplification value (`SET_VOLT_GAIN`) acts logarithmically, about 125 to 140
  steps for double the reading at 1 V/div; setting it from a known voltage converges
  within 0.3 % (tried without saving).

- FreeBSD 15.1 (virtual machine, scope passed through, 2026-12-01): no kernel driver
  takes the scope; nodes are root-only; a libusb claim with automatic driver detach is
  refused to other users, so `crates/instruments/src/usb.rs` claims plainly first. The FPGA upload works.
- Short pulses in Normal mode at 5 and 50 ms/div (2026-12-05, 200 ns to 300 µs): with
  peak detect the scope's and the program's trigger (scrollback) caught every one, edge
  and pulse-width. Without it, pulses shorter than a sample (10 and 100 µs there) are
  caught by chance, except by the scope's pulse-width trigger, which caught all of them
  though the trace mostly does not show them. With the scope's edge trigger the program
  drops captures whose edge is not in the samples (`make_frame`, `trusted`), so that
  case says nothing about the scope's comparator.

## What the Siglent logs showed
Two SDS1000X-E with the old driver (run 75; logs in `tests/data/scopes/`). What the
SDS1104X-E does is now in `tools/survey/FINDINGS.md`, recorded on the scope itself; where
the old logs or the guide disagree with it, it counts. The old driver is in git (0.6.5).

## What the Rigol log shows (DS1104Z fw SP3, run 76; `tests/data/scopes/rigol-ds1104z.log`)
- Right as they were: scaling by the preamble, the level with the probe factor, the sign
  of `:TIMebase:MAIN:OFFSet`; a triggered edge is on the sample the preamble gives.
- `SYST:ERR?` is not answered after a trigger level beyond ±5 divisions of the centre.
  Ask a Rigol nothing its firmware may not know: an unanswered question can leave the LAN
  port dead until it is switched off (others' reports).
- After `:SINGle` the state says `STOP` for 80 to 200 ms, and the whole `RUN` can pass
  unseen: then only the samples tell a new capture from the old one.
- Each setting takes about 50 ms; a capture of two channels 0.5 s, mostly `PREamble?`.
- Hameg: the report has answers only, no capture. The old driver was all from manuals.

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

## Not yet verified
- The sound input beyond this Mac's microphone (run 102b): a whole Sweep or Multitone test through a sound card as input; Linux, Windows, FreeBSD.
- The sound output on a scope (run 88): no cable yet. Through PipeWire and the default
  output the hardware of this computer stayed at 48 kHz whatever was asked.
- The SDS1000X-E driver on a real scope (run 83): only the fake; the SDS1204X-E, SDS1102X-E and
  SDS1202X-E not even surveyed (the two-channel ones' depths are a guess). Nothing on the fake is
  evidence for what the survey did not see.
- The ARM Linux package on a Raspberry Pi.
- FreeBSD on a real desktop.
- USB access on Windows (WinUSB via Zadig). It builds in CI.
- Video trigger (built as OWON's program sends it; sync-like pulses did not trigger).
- The thin client on a real instrument other than the SDS1104X-E (raw socket). Since run
  84 identification, the LAN search, the OWNO-to-OWNO driver and the SDG generator are on
  it, tried only against our own server, the mock SCPI scope and fakes; its device clear
  after a reconnect not on the real Siglent. (Owners' logs of 0.6.4 show the old client
  working over VXI-11 with two Siglents and over a raw socket with a Rigol.) The window's
  LAN search against a real instrument.
- HiSLIP against a real instrument, and VXI-11 from here; tried only against the small servers in
  the tests. Finding instruments on a real LAN (mDNS, the VXI-11 broadcast, an LXI
  page): mDNS only against an announcement on this computer, nothing on the LAN here
  answers. The Siglent SDG and JDS6600 as sweep sources (fakes only).
- USBTMC against a real instrument (on any system); tested only against the fake
  instrument in the tests (`usbtmc/fake.rs`): there is no USBTMC device or test board
  (user, 2026-12-06). Not tried with Windows' WinUSB either.
- External trigger with a signal on the multi port; the port's output levels
  (`SET_MULTI` b8 is from FlorentBR only).

## Next steps
See TODO.md for open features, DONE.md for finished ones and TESTPLAN.md for bench
tests still to be done.

## The libusb side on Linux
`cargo build --release --features libusb` uses the system's libusb
(`libusb-1.0-0-dev`); without that package add `,rusb/vendored`, which builds libusb
from the crate's source. CI builds only the default features.

## Package test machines
`~/.cache/ownoscope-vms/` (Ubuntu 26.04 and Fedora 44 images, 2.6 GB): `start.sh <image in
images/> [scope]` boots a fresh one (changes are dropped at the next start), `vmssh` runs
a command in it, `vmssh poweroff` ends it. The login key goes in as a systemd credential
(the seed disk's cloud-init files arrive garbled). One machine at a time. Locally built
packages need this computer's glibc, so they install only on such new systems.

FreeBSD 15.1 machine: `~/.cache/ownoscope-freebsd/` (`start.sh [scope]`, `vmssh`, login
key, `seed/`); its disks were deleted 2026-12-03. To make it again: download
`FreeBSD-15.1-RELEASE-amd64-BASIC-CLOUDINIT-ufs.qcow2.xz`, unpack as `vm.qcow2`, grow it
(`qemu-img resize`), copy `/usr/share/OVMF/OVMF_VARS_4M.fd` to `vars.fd`. Give it 2 GB
and 4 GB of swap in a memory-capped scope (a 4 GB machine ran the computer out of
memory). Build with `-j3`; source to `/root/ownoscope` (`git archive`). Never cut it off
while it first boots (make `vm.qcow2` again if it hangs); if SSH refuses the key after
that, run `seed/user-data` in it from the console (login `root`, no password). USB
devices go in with `device_add usb-host,...` on `monitor.sock`; `vmssh poweroff` ends it.

## Type checks for the other systems
`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu` (or `aarch64-apple-darwin`)
(also `x86_64-unknown-freebsd`, with `PKG_CONFIG_ALLOW_CROSS=1`) works with a
stand-in C compiler: a script that creates the `-o` file, given in
`CC_<target>`, `CXX_<target>` and `AR_<target>`. Nothing is linked or run.

## Working through the list
The user is on a Pro plan and clears the session between runs to save usage.
"Do the next run" (or "the next items") means the next run planned in TODO.md (68 to
72: tidying the interface; 73 on: other scopes over the LAN), or the items of BACKLOG.md that the user picks:
- build only that run's items, one after the other, with tests; no subagents unless asked
- run the checks above; try it on the scope if it is plugged in
- do not wait for the user: build and try what the present wiring allows, and put what
  needs rewiring, disconnected inputs, a meter or a look at the screen under "Your
  tests" in TESTPLAN.md. Do not run `--calibrate`. If screenshots time out, note it
  and go on
- commit each item on the run's feature branch as soon as it works, and tick it off in
  TODO.md in that commit, so a session that is cut short loses little
- finished runs and items then move from TODO.md to DONE.md; TODO.md holds open work only
- when the run is done, merge into `main` (the interface runs: see below); push only when asked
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
- the interface runs (68 to 72) are to be easy to undo (user, 2026-12-10): a branch per
  run, a commit per item, and no merge into `main` until the user has tried the run and
  agreed; merge with `--no-ff`, so that a whole run can be reverted
