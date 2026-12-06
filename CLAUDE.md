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
  `cargo test`. A deliberate change: `OWNOSCOPE_BLESS=1 cargo test vds1022::commands
  sessions`, then read the diff. Recording anew needs the scope and generator and
  `OWNOSCOPE_RECORD=1` (docs/development.md, "What stays the same")
- On the scope without the window: `--autoset`, `--selftest`, `--scpi`, `--mcp`,
  `--trigger-check`, `--calibrate`, `--calibrate-gain <ch> <volts>`
  (both change the user's calibration files; the first needs the inputs disconnected,
  the second a known voltage: ask first)
- With the signal generator wired up: `--bench [name]`, `--siggen "<commands>"`
- Screenshots need an unblanked screen; they give up after 60 s
- A screenshot takes the window size saved in `XDG_DATA_HOME`: for `tools/docshots.py`
  set `DOCSHOTS_DATA` to a folder holding only a copy of the calibration files
- `OWNOSCOPE_VIEWS=fft,spectrogram,trend` opens views at the start (for measuring the
  load; give it its own `XDG_DATA_HOME` so the user's settings stay as they are)
- A terminal inside the VSCodium snap sets `XDG_DATA_HOME` to the snap's folder: set
  it to `~/.local/share` to use the settings, firmware and calibration of the app as
  the user starts it
- Release packages: built only for version tags (`.github/workflows/release.yml`; the
  repository is public, so the CI minutes cost nothing). The workflow runs the tests
  unoptimised on slow runners: tests must not depend on speed (try with
  `CARGO_PROFILE_DEV_OPT_LEVEL=0 taskset -c 0,1 cargo test`). Existing tag: `gh workflow run release -f tag=vX.Y.Z`.
  `gh workflow run release --ref <branch>` (no tag) only builds and packages, publishing
  nothing. The packages are made by `packaging/package.sh <platform>`, the native ones by
  `packaging/native.sh <platform>`, into `dist/` (`dist/` may hold the user's own builds:
  look before removing anything). `packaging/install.sh` is the one-line install script
  of the release (`docs/development.md` says how to try it)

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
rules: ARCHITECTURE.md. Until it is done, the layout below is the current one.

### Branch `multi`
All work on the layered architecture happens on the long-lived branch `multi`, so that
it can be thrown away and `main` stays the VDS1022-only program (user, 2026-12-06):
- each run's feature branch starts from `multi` and is merged back into `multi`, never
  into `main`; check out `multi` before starting such a run
- fixes and small changes to the VDS1022-only program go to `main` as before (their
  own feature branch, merged into `main`); `main` is then merged into `multi`
- `multi` is merged into `main` only when the user says so
- push only when asked, as always

## Layout
- `crates/instruments/src/owon_vds.rs` the VDS1022 driver: USB protocol, flash/calibration
  parsing, FPGA upload, data frames, talking through the `Link` trait;
  `configure(&Setup, Acquisition)` (roll mode and streaming are asked for, the multi
  port's output is the driver's state); `owon_vds/` the calibration procedures and
  values, the FPGA image table and its checks, the joining of streamed blocks;
  `owon_vds/device.rs` the VDS1022 behind `Scope` and its `Driver` (opening, firmware
  request, captures and chunks, calibration and multi port extras; the capture thread
  reaches the scope only through it since run 48). `src/vds1022.rs` re-exports it and
  holds the tests of its commands and recorded sessions (they start from `Settings`);
  `src/setup.rs` also has `setup::configure` (for `--trigger-check` and the tests of
  the command lists)
- `crates/instruments` (crate `ownoscope-instruments`, the instrument layer): `link.rs`
  the `Link` trait (test fakes, recorder and replay in `link/fake.rs`, feature `fake`,
  which the app's dev-dependency turns on); `usb.rs` the bulk transfers under it
  (`nusb`; the system's libusb on FreeBSD and with the `libusb` feature, which the app
  passes on), listing devices and `changes()` (plug-in events; none on FreeBSD);
  `registry.rs` the drivers, what they claim and connection strings
  (`owon-vds:usb:<serial>`; the VDS1022's USB serial is always "VDS1022", so its
  serial is the flash's, known once open); `hex`. `clock.rs`: the capture thread
  and the driver take their time and pauses from a `Clock` (a stepping one in tests);
  do not call `Instant::now`, `elapsed` or `thread::sleep` there. `scope.rs`, `scope/`
  (`setup.rs`, `capabilities.rs`, `mock.rs` with feature `fake`) and `driver.rs`: the
  instrument interface (docs/development.md, "The instrument interface"); the capture
  thread uses `Scope` (run 48), the registry (run 50) through `src/devices.rs`
  (opening with firmware and the device store, for the session and `--probe`).
  `src/setup.rs` turns `Settings` into a `Setup` and back
- `src/acquisition.rs` the capture thread (`Runner`: each step the session, then the
  engine), `Frame`, `Shared` (private to it), the software trigger's crossing search;
  `src/acquisition/api.rs` the core's API (run 51): `Core::send(Command)` (a `Change`
  per setting, `Load`, Run/Stop/Single/Force, the stores' commands), `subscribe` (an
  event queue per front end with a wake-up call), `Store::read`. Front ends use only
  it (docs/development.md, "The core's API"); a window's server gets `Core::another`;
  `src/acquisition/session.rs` having a device (finding the scope, opening it through the driver, or the demo or the sound input,
  firmware, status, calibration requests; nothing while the engine captures, unless it
  fails or a request needs the scope); `src/acquisition/engine.rs` capturing from the
  open `Scope` (triggered, roll, recording; frames, averaging, feeding the stores),
  whichever device it is: the demo signal (`src/demo/scope.rs`) and the sound input
  (`src/sound/scope.rs`) are opened by the session as devices since run 49
- `src/analysis.rs` everything derived from one capture (pure, tested)
- `src/autoset.rs` auto set state machine; `src/headless.rs` runs it without a window
  (`--autoset [--demo]`); `src/processing.rs` filter/averaging/high resolution;
  `src/calibration.rs` where self-calibration (zero values, and gain from a known
  voltage; the procedures are the driver's) is kept: per scope, in the user folder; `src/export.rs` capture files
  (CSV with a settings line; `from_csv` also reads files without one);
  `src/spectrum.rs` FFT, held spectra, quality; `src/decode.rs` logic thresholds and
  UART, `src/decode/` I2C, SPI, CAN (also FD), LIN, 1-Wire, K-line, smartcard, USB,
  infrared, magnetic stripe, PN532 frames (from CAN on they share `events.rs`) and
  `split.rs` (one wire seen from both ends), `quadrature.rs`, `ps2.rs`, `wiegand.rs`, `stack.rs` (Modbus, NMEA, AT and MIDI
  messages read from the UART's characters); `src/levels.rs` the signal's two levels,
  for thresholds and trigger levels (a spike must not move them);
  `src/persistence.rs` counts behind persistence
- `src/stream.rs` gapless recording (the file; the joining of roll blocks is the
  driver's; the capture thread drives it); `src/timeline.rs` the only store for looking back: samples, and captures as
  marks on them (pure) and
  `src/acquisition/live.rs`, which reads without gaps for it up to 100 kS/s and triggers
  in the program (`Command::Scrollback`: only the window switches it on);
  `src/app/timeline_bar.rs` its strip; `src/counter.rs`, `src/correction.rs` frequency counter, probe correction
- `src/search.rs`, `src/timeline_search.rs` (search over the timeline, in a thread), `src/recent.rs` (a short
  queue of new captures), `src/mask.rs`, `src/logger.rs`, `src/charge.rs` (charge counting; the
  capture thread feeds it every sample where it reads without gaps) pure parts of those
  features; the capture thread feeds timeline, mask test and logger so none misses a
  capture while the window is idle; `src/capture.rs` `--capture`; `src/awake.rs`,
  `src/beep.rs`
- `src/softtrig.rs` triggers made in software (the capture thread drops captures that
  do not match; in roll mode it gives the trigger places; its `tokens` are the decoded fields, shared with
  the search for decoded frames), `src/autorange.rs` ranges and
  level that follow the signal
- `src/scpi.rs` remote commands through the core's API (no files touched),
  `src/server.rs` the TCP port (this computer only unless allowed; web requests cut
  off), `src/app/remote.rs`; `src/mcp.rs` `--mcp`, tools made of those commands (nothing
  but protocol messages may go to its standard output)
- `src/selftest.rs` zero and noise of every range (a state machine like auto set)
- `src/formula.rs` math expressions (`MathOp::Formula`, kept `Copy` in a fixed buffer),
  `src/picture.rs` SVG of a whole capture
- `src/signal_files.rs` WAV and `.oszi`, `src/sound.rs` the sound input, `src/edit.rs`
  cutting captures, `src/phosphor.rs` (`src/app/replay.rs`, and the scope screen's digital phosphor in
  `src/app/digital.rs`), `src/convert.rs` export formats, `src/report.rs` the HTML report (filled in by
  `src/app/report_gather.rs`), `src/vendor.rs` OWON's BIN / CAP / CSV (layout learnt
  from Oszi Waveform Analyzer, GPL: no code or samples from it here),
  `src/probecomp.rs`
- `src/bode.rs` frequency response (pure), `src/sweep.rs` its stepped sweep (a state
  machine like auto set), `src/stimulus.rs` the sources a sweep sets
  (only the test generator tried on hardware); `src/generator.rs` the signal generator over serial (used by
  the sweep and the bench)
- `src/measure.rs` measurements and delay between edges (with statistics)
- `src/surface.rs` the spectrogram in three dimensions (pure: camera, back-to-front
  order, triangles; `src/app/spectrogram_window.rs` draws axes and cursor)
- `src/spectrogram.rs`, `src/eye.rs` (bit clock recovery), `src/jitter.rs`,
  `src/power.rs` pure parts of the analysis windows (zoom FFT is in `spectrum.rs`).
  The record's first samples, left of the screen, can be junk: take
  `Frame::on_screen`
- `src/app/` window: `screen.rs` plot, `panes.rs` how a split screen is shared out, `controls.rs` side panel, `corner.rs` (the icons
  and popups of settings in the corners of the screen and views; `OWNOSCOPE_POPUP=name`
  opens one for a picture), `spectrum_settings.rs`, `readouts.rs`, `decoding.rs`, `toolbar.rs`, `display.rs`, `references.rs`,
  `trend.rs`, `timeline_bar.rs` (the one strip for looking back), `search_window.rs`, `mask_window.rs`, `logger_window.rs`,
  `spectrogram_window.rs`, `eye_window.rs`, `jitter_window.rs`, `power_window.rs`,
  `tool_window.rs` (views as system windows drawn by themselves, reaching the program
  through the `Shell`'s lock; inside the main window in tests),
  `spectrum_cache.rs`,
  `theme.rs` (dark and light palettes, settings window; draw colours come from here);
  `src/lang.rs` German and French (`assets/lang/`): every text the window shows goes
  through `tr` or `fill(tr("… {} …"), …)` and needs a line in both files
  (`src/app/translations.rs` tests it; names shown through `tr(x.label())` must be
  listed there);
  `src/settings.rs` settings; `src/demo.rs` demo signal (`src/app/demo_scene.rs`: the
  signal and settings a window gets without a scope; only on in `OscApp::new`)
- `src/bench/` bench tests (`cases.rs`)
- `src/updates.rs` the latest release number on GitHub, `src/app/update_notice.rs` the
  first-start question and the notice (only after the user agreed; nothing is downloaded)
- `src/firmware.rs` fetches the firmware a driver asks for (`driver::Request`: for the
  VDS1022 OWON's FPGA images V1..V5) after asking the user and caches it under its name
  (which images and their checks: `owon_vds/firmware.rs`). `OWNOSCOPE_DIALOG=firmware`
  shows the dialog in a screenshot. Never commit the images to this repository.

## UI standard
What belongs to one graph or view is set in the popup of its corner icon (`corner.rs`),
not in the inspector (user, 2026-12-04).
A value that can be picked from a list and also set by hand is one box that is typed
into, with an arrow for the list (`ui_kit::type_or_pick`; user's choice, 2026-12-02):
never a field with a list or a second box beside it.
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
  `onewire` commands, and on 2026-12-03 with room for patterns of 4000 changes.
- `--bench` has 164 tests (about 10 min; all passed after runs 40 and 41 on 2026-12-05. Before that
  161 of 162, "probe corners" failed once and passed alone. On 2026-12-04 one failure was the
  "ps2" case's own expected text, fixed and passed alone). "scpi over tcp" (CH2 Vpp) and
  once "auto ranging" are marginal.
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

## Not yet verified
- The ARM Linux package on a Raspberry Pi.
- FreeBSD on a real desktop.
- USB access on Windows (WinUSB via Zadig). It builds in CI.
- Video trigger (built as OWON's program sends it; sync-like pulses did not trigger).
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

## Type checks for the other systems
`cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu` (or `aarch64-apple-darwin`)
(also `x86_64-unknown-freebsd`, with `PKG_CONFIG_ALLOW_CROSS=1`) works with a
stand-in C compiler: a script that creates the `-o` file, given in
`CC_<target>`, `CXX_<target>` and `AR_<target>`. Nothing is linked or run.

## Working through the list
The user is on a Pro plan and clears the session between runs to save usage.
"Do the next run" (or "the next items") means every unticked item of the first
unfinished run under **Next up** in TODO.md:
- build only that run's items, one after the other, with tests; no subagents unless asked
- run the checks above; try it on the scope if it is plugged in
- do not wait for the user: build and try what the present wiring allows, and put what
  needs rewiring, disconnected inputs, a meter or a look at the screen under "Your
  tests" in TESTPLAN.md. Do not run `--calibrate`. If screenshots time out, note it
  and go on
- commit each item on the run's feature branch as soon as it works, and tick it off in
  TODO.md in that commit, so a session that is cut short loses little
- finished runs and items then move from TODO.md to DONE.md; TODO.md holds open work only
- when the run is done, merge into `main`; push only when asked. Runs 43 to 57 (the
  layered architecture) are the exception: see "Branch `multi`"
- add results and bench tests to TESTPLAN.md, update the manual in docs/
- anything a later session needs goes into these files, not only into the chat
- finish by saying it is a good moment to type `/clear`
- do not start the cross-platform build unless asked
