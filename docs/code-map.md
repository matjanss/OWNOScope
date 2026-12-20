# Code map

Where each part of the program lives, module by module. Moved out of CLAUDE.md on
2026-12-20 so that the file read at every start stays short; CLAUDE.md keeps the rules.
The layers and the plan behind them: [ARCHITECTURE.md](../ARCHITECTURE.md).

## Layers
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
