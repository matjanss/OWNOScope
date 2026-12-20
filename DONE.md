# OWNO Scope — done

Finished runs and items, moved here from [TODO.md](TODO.md), which explains the tags.
What is still to be tried is under "Your tests" in [TESTPLAN.md](TESTPLAN.md).
Runs 71 and earlier, and the older items: [docs/history/done-to-run71.md](docs/history/done-to-run71.md).

## Run 103: probe compensation for probes with several trimmers (2026-12-20)
`probecomp::spectrum` reads the odd harmonics of the square (amplitude against the ideal of the measured duty, phase
against the fundamental's carried up), `Spectrum::band_error(BANDS[k])` judges a band, `edge_view` lays the rising
edges over each other. The window has "Trimmers: One / Several": three steps (flat top by the old corner reading,
knee and first edge by the bands), each with its own coach, verdict and a picture of the edge over the ideal. A scope
that samples below `probecomp::FAST_RATE` (500 MS/s) offers step 1 only and says why. Decided without asking: the
sample rate stands for the bandwidth, because `Capabilities` has no analog bandwidth; no phase is shown yet (it is
computed per harmonic, unused by the verdicts). Not tried on a fast scope and probe (TESTPLAN.md).

## Run 108: what depends on the depth (2026-12-20, branch `run-108`)
Agreed with the user: 24 bits dropped completely; the SDS1104X-E `WIDTH WORD` dropped too (`tools/survey/FINDINGS.md`
has no recording of it; it needs a survey, see BACKLOG.md). `Settings::effective_bits` starts from
`limits.bits()`; `spectrum::ideal_snr(bits, fill)`; `spectrum::reliable_db(bits)` is `RELIABLE_DB` moved 6.02 dB a bit
(an estimate: no wider converter measured); the quality box, the limit line, its label and the settings toggle name
and use the source's bits (lang files take `{}`). Found, no change needed: the mock SCPI server is an 8-bit
instrument on the wire (bytes, announces `bits: 8`), so its clamp is right; `levels::common`'s 256 bins span min to
max, not codes. Found: the Blackman-Harris window leaks about 90 dB, so a perfect 16-bit sine reads some 14.5 ENOB
(documented, tested). Manual: acquisition.md "Bit depth", spectrum.md, audio-tests.md.

## Run 107: wide samples in the timeline (2026-12-20, branch `run-107`)
Decided with the user: `i16` (memory of the capped timeline doubles; the same limit holds half the time), 16 bits
the limit, no 24-bit path. The timeline's pieces and marks, `Live.ring`, `Timeline::samples()`, the engine's
`newest` and the decoded log keep `i16` readings. A reading is in units of `Settings::counts_per_div()`: 25 for an
8-bit converter (the VDS1022: `tests/data` sessions unchanged), 256 times as many for each eight bits more
(`ChannelSettings::volts_at` / `counts_at`; `volts` and `counts` are the 8-bit forms). `engine::counts(s, …)`
clamps the codes of an 8-bit device as before and builds the readings of a wider one from its values, so the
sound input's tone is 0.5 V in the timeline and the gapless read. `live::can` no longer refuses such a device.
Tests: `engine/tests.rs` (12 and 16 bits, the sound input through the timeline), `timeline.rs`.
Leftover done (2026-12-20): `analysis.rs` (`min_swing`, clipping, the math division's zero) and `autorange.rs`
(`extremes`, its step) take the step from `Settings::volts_per_step(c)` (`vdiv / counts_per_div`) and
`ChannelSettings::adc_range_at(per_div)`; test `a_wide_converter_is_judged_by_its_own_step`.
Then every other reader of 8-bit readings: the timeline search (readings to volts, `too_coarse`: it found nothing on a
16-bit source before), averaged values put back (`put_averages`), the timeline bar's frames, the decoded log's read,
the charge count's clipping ends, the trigger hysteresis, the export's full scale and the spectrum's fill. Tests:
`timeline_search`, `charge`. Checked and left: `setup.rs`, `autoset.rs`, the SCPI import, the demo and `vendor.rs` are the
VDS1022's or OWON's files (8-bit by definition); persistence and the other exports work from volts.

## Run 106: stop the wrap (2026-12-20, branch `run-106`)
First of the bit-depth runs (TODO.md, "Full bit depth"). `engine::counts` cut every code to a byte, so a 16-bit
sample from the sound input wrapped: a recording of a 0.5 V tone wrote 4.58 V, and the gapless read showed the
same. Now: `counts` clamps; a recording from a converter of more than 8 bits keeps its values (`Taping.wide`,
from the capture's own scale) and leaves the timeline alone; `live::can` says no to such a device, with the reason
in the decoded log's note. Tests in `engine/tests.rs`. Left to run 107: the timeline, scrollback, decoded log and
charge count on the sound input.

## Run 104b: installing updates on every platform (2026-12-20, branch `run-104b`)
Three levels (*Do not check*, *Tell me only*, *Install updates automatically*) replace the two questions
(`update_mode`, the old two answers migrated: check + fetch = automatic). Automatic fetches in the background
(corner line), then one card "restart and update now?" (never while a recording, sweep, logger or decoded log
runs). `updates/apply.rs`: `route` (macOS bundle, a folder, the install script, or manual with the reason),
`apply` (unpack with `ditto`/`tar`, `codesign --verify`, rename the old aside as `.old`, put the new in, everything
back on a failure), `on_start`/`confirm` (the new version deletes `.old` after ten seconds; three starts
without that roll it back), `clean` (nothing of an update stays: package, unpacked folder, install script, older
packages), `relaunch`. Linux/FreeBSD packages: the script under `pkexec` as before; the script fetches itself, so
nothing is fetched beforehand there. Manual: installation.md "New versions".
Left over: signed `SHA256SUMS`; the real tries on each system (TESTPLAN.md).

## Run 104: the program updating itself (2026-12-20, branch `run-104`)
Design agreed with the user: download, check, then hand over; `SHA256SUMS` over HTTPS (no signature: a hacked
release page is not caught, said so in the manual); all install kinds go through the install script's rules; off by
default, stable releases only unless asked. First start asks twice (check; then "Allow updating from here" or "Tell me
only"). The notice shows the release's notes and a pre-release warning; **Update now** (only if allowed, only on the
click) does the work in a thread. `updates.rs`: `Release`/`Asset`, `check` (the pre-release rule), `download`
(project's release page only, size limit, hash while streaming, `.part` removed on any failure, the old version never
touched), `install` (the release's `install.sh` embedded in the program with its version, run with
`OWNOSCOPE_ROOT=pkexec` where there is a desktop, else the terminal command is shown), `reveal` (macOS, Windows: the
zip in the file manager; the program does not replace itself). Restart only on the user's click (Unix). Settings:
"Allow updating from the notice", "Include pre-releases"; a setup file never allows updating. `--update-check
[--prereleases]`. `install.sh` got `OWNOSCOPE_ROOT` and a local folder as `OWNOSCOPE_DOWNLOAD`. Pictures:
`OWNOSCOPE_DIALOG=update` and `update-fetch`. Manual: installation.md "New versions".
Left over: a real update on each system (TESTPLAN.md); a signed `SHA256SUMS` if the repository's trust is a concern.

## Run 102: one generator, and the sound card as the audio tests' input (2026-12-20, branches `run-102a`, `run-102b`)
**102a, one generator.** The Signal generator card holds the program's one source, port and rate
(`GeneratorSetup`; `chosen`/`choose`). The Bode window and the Impedance, Sweep and Multitone tabs
show it as one line (`outputs::source_line`) that opens the same picker; their own copies are
mirrors, filled in each frame by `follow_generator` (not saved), and levels set for another kind
go back to the usual (`BodeSetup::level_for`, the tones' `source`). One rule, `take_generator`, ends
whatever else uses the generator and says by whom (it replaces six hand-written checks). The Sweep
tab, which needs the sound output, says so and offers **Use the sound output**. No file version
step: the old per-window fields are ignored on reading.
**102b, the sound card as input.** The sound input records through `cpal` (`sound::Recorder`, any
device and rate; `sound::inputs`, `rates`; the recording programs are the fallback). It is a
scope with one timebase of exactly its own rate (`time_per_div`, `sample_rates`) and streams every
sample at that rate (`Acquisition::Stream`), so the audio tests record from it; the recording limit
is the open scope's `Streaming::up_to`, not `MOST_RATE`. `Command::SoundInput(Choice)` names the
input. In the Audio tests window an **Input** card (Scope | Sound card; device and sample rate)
sets the program's source; Settings → Sound input shows the choice and a button to it (one place
to change it). Tried on this Mac's microphone (48 kS/s, 1.5 s recorded; `cargo test -p
ownoscope-core sound_input_here -- --ignored --nocapture`), not yet through a whole test.
Left over: a calibration of the card's level to volts, THD+N etc. (run 102 "more audio tests").

## Run 101: the manual's pictures, drawings and ways in (2026-12-19/20, branches `run-101` to `run-101d`; closed by the user 2026-12-20)
`tools/docshots.py` now runs on macOS (finds `/dev/cu.usbserial*`, versioned setup files, a copy of
the data folder under a fake `HOME`, Retina pictures taken down to 1360 x 820, waits by frames per shot,
a retry for the generator, and it carries on after a failed picture). All 52 pictures were retaken on the
VDS1022 with the test generator. New pictures: the inspector cards, five Settings sections, Identify,
reference traces, decoded log, software trigger, trigger hunt, scrollback and Bode settings, keyboard
shortcuts, Auto against Normal, Sample against High resolution, and every decoder that had none
(PS/2, Wiegand, quadrature, infrared, magnetic stripe, smartcard, USB low speed, K-line, Modbus, NMEA,
MIDI). The lines the test board has no command for are played from the bench's own patterns:
`ownoscope --pattern <name>` prints the pulse commands (`src/bench/patterns.rs`; PS/2 and Wiegand rest
high, so they are sent upside down and shown with the channels inverted); `OWNOSCOPE_VIEWS=keys`
opens the shortcuts window. Drawings (`docs/images/*.svg`): generator wiring, Bode, shunt, trigger anatomy,
network instruments, sample/peak/high resolution, alternate trigger. New pages: `docs/tasks.md`
("I want to..."), `docs/glossary.md`, `docs/features/following-the-signal.md` (split off
`acquisition.md`). README rewritten with a gallery. **Run 101c** (2026-12-20): drawings of roll mode, eye folding, multi port, crosstalk and the scope's trigger against the program's; the trigger Level row became a table; "Not yet verified" notes on USBTMC, the sound output and input. **Run 101d**: the jitter parts drawing. What is left (pictures, pages without images) moved to BACKLOG.md. A finding:
with a trigger level beyond the signal in **Auto** mode a live VDS1022 showed no trace at all in
the pictures (level 4 V on a 3.3 V signal, 8000 frames waited); with nothing on the input and a
reachable level it free-runs as documented. Not looked into.

## Run 97: Audio tests, the Multitone tab (A3; 2026-12-19, branch `run-97`)
Agreed with the user (with a swept twin-tone test added at their request). `crates/core/src/tones.rs`,
pure: SMPTE (60 Hz and 7 kHz, 4:1) and DIN (250 Hz and 8 kHz) IMD read as the sidebands of the high
tone, CCIF twin tone (19 and 20 kHz: d2, d3), the **swept twin tone** (a pair a fixed spacing apart
moved up in half-second steps, each step read for d2 and d3; the worst step's spectrum is shown),
a multitone on the bins of the period it repeats at, and band-limited noise with a chosen crest factor
(peaks cut and the spectrum put back 60 times: 6, 9 and 12 dB come out within a dB). Reading: the
steady part of the record, Blackman-Harris, lines read by the sum over their lobe, searched a few bins
either side because the two clocks differ; tested on systems whose sidebands were worked out by hand.
`ess_run::Run` takes a `Reader` (sweep or tones): `Run::start_tones`, `Job::read` giving an `Outcome`.
Window: the Multitone tab of the Audio tests window (`src/app/tones_tab.rs`), spectrum and
tones/products views, Save CSV. Remote: `:GENerator:TONes:RUN`, `:STATus?`, `:DATA?` and the MCP tool
`generator_tone_test`. Manual: docs/features/audio-tests.md ("Multitone"). **Findings**: tones
spaced by the octave cannot be given a low crest factor by any choice of phases (a hill-climb on the
eighth power and a clip-and-project both stop near 10 dB, as do random phases at 11): the Schroeder phases
of the textbook give 12.4 dB for log-spaced tones. **The ESP32** plays the three fixed pairs: the firmware already
added a second sine (`hum`, `humhz`), so the only change there is `humhz` up to 50 kHz (it was 1000; a
native test reads 250 Hz and 8 kHz in the ratio 4:1 out of the samples). The host sets `Signal{ hum, hum_hz }`
(`Test::steady`, `Step::Set`: a source that stays on and has nothing to fire). The firmware was built and uploaded to the board on
2026-12-19 (PlatformIO core on this Mac raised from the IDE's patched 6.1.19 to the official 6.2.0, which the
pinned platform needs); `wave 1 sine 250 2 hum=0.5 humhz=8000` read on CH1 as 250 Hz and 8 kHz in the ratio
3.9:1 (fitted), the sizes about 0.8 of what was asked (not looked into). The swept pair, multitone and noise are not on the ESP32 (no arbitrary wave in its shapes;
the TODO table was ahead of the code) nor on the SDG and JDS6600. Nothing recorded on the scope.

## Run 96: Audio tests, the Sweep tab (A2; 2026-12-19, branch `run-96`)
Agreed with the user: the sweep is played once on the sound output and **recorded every sample** (the
stream recorder, at most 100 kS/s, to a temporary WAV file) rather than captured in screens; and remote
control included. `crates/core/src/ess.rs` is Farina's method, pure: the sweep, its inverse filter
(its start faded: left sharp it answered with a false second harmonic 40 dB down at half the top
frequency), the deconvolution by FFT, the linear impulse response (gated, started 3 periods of the
lowest frequency before its peak: shorter cut off the band edge's ringing and left 0.5 dB too little
below 100 Hz), and each harmonic order in a window of its own at L·ln k seconds ahead of it, read
against the fundamental it comes from; THD from them; CSV. Tested on simulated gain, low-pass and
added second and third harmonics (and one made by a real cube). `ess_run.rs` is the run's state
machine (settings, arm the source, record, fire, wait, read), driven by both the window
(`src/app/ess_tab.rs`) and remote control. The sound output plays the sweep as an arbitrary wave
with a burst of one cycle that waits to be fired (nothing new in the source; a test shows it plays
through sample for sample). Window: the Sweep tab of the Audio tests window, three views (response,
distortion, impulse response), Save CSV; `Chart::draw_all` draws several curves. Remote:
`:GENerator:ESS:RUN`, `:DATA?`, `:STATus?` and the MCP tool `generator_sine_sweep` (the recording
passes through a temporary file, unlike the other `:GENerator` commands). Manual:
docs/features/audio-tests.md ("Sweep"). **Nothing recorded on the scope; the sound output through a
system under test not tried.** The latency measured in run 92 is not used: the linear response is
found as the strongest pulse after the sweep, so the delay need not be known. Not built: a reference
channel to take the sound output's own response out (it is in the result), a log-time view of the
impulse response, a phase curve, a button to keep a sweep as a reference trace.

## Run 95: Audio tests, the Impedance tab (A1; 2026-12-19, branch `run-95`)
Agreed with the user: one window "Audio tests" with a tab per test (runs 96 and 97 add tabs), not
a window each. `crates/core/src/impedance.rs` (Z = Rref · H / (1 − H) from the Bode reading) and
`ts_params.rs` (Re from the smallest real part, Fs from the peak, Qms/Qes/Qts from the half-power
points; Vas from a sealed box or an added mass) are pure and tested on simulated drivers.
`src/app/audio_window.rs` is the window; it borrows the Bode plot's sweep (`Owner` in
`bode_window.rs`; the Bode points wait aside meanwhile). Remote control (user: yes):
`:GENerator:IMPedance:RUN`, `:DATA?`, `:RESult?` and the MCP tool `generator_impedance`.
Manual: docs/features/audio-tests.md with a wiring drawing (`docs/images/impedance-wiring.svg`) and
a picture from a simulated driver (`OWNOSCOPE_AUDIO_DEMO=1` makes it). **Nothing measured on the
scope or with a real driver.** The rail icon (`FUNCTION`) is borrowed: no speaker glyph was checked in the font.

## Run 94: the generator and the spectrum (G8; 2026-12-19, branch `run-94`)
Agreed with the user after discussing its use: not a gain trace (Bode does that), but a swept
peak hold that shows harmonics and spurs. In the spectrum's popup: tune the card to the marker or
peak, take the span on screen as Bode's sweep range (the fine sweep), and "Track this span":
`crates/core/src/tracking.rs` (pure state machine: steps, captures per step, stall) driven by
`src/app/tracking.rs`, which steps the Signal generator card's frequency, forces Peak hold, and
puts the card back. Tests: the state machine, and the window (tune, span, start, stop). Manual:
docs/features/spectrum.md. Tried on the scope and the ESP32 through an ignored test (not the buttons).

## Run 93: the generator over remote control (G7; 2026-12-19, branch `run-93`)
Agreed with the user: remote control only; reverse-direction triggering (the scope's trigger fires
the generator) is left in TODO.md. `:GENerator:` commands in `src/scpi/generator.rs` (source,
shape, frequency, level, offset, duty, output, fire, and a blocking `SWEep:RUN` with `DATA?`),
the source on a thread of its own per connection (sources are not `Send`), no file read or
written; MCP tools `generator_set` and `generator_sweep`. Tried on the ESP32 on this computer:
set and output work; a sweep ran and stopped correctly with CH2 unwired. Manual:
docs/advanced/remote-control.md, mcp.md.
Also the two wheel items of BACKLOG.md: the wheel over the spectrum zooms its span about the
pointer (linear and logarithmic axis), dragging works on both, the span is a number of hertz
(`fft_width`, old files' `fft_span` still read) typed or picked in the popup
(`spectrum_axes.rs` has the maths, tested).

## Run 92b: the Calibrate button (G6b; 2026-12-19, branch `run-92b`)
The procedure moved into the core as a state machine (`source_cal::Calibrator`, steps like the
sweep's), driven by `--calibrate-source` and by the Calibrate row of the generator card
(`src/app/source_calibration.rs`, a third user of a device, `User::Calibrate`). Age and stale
flag on the card and in the Bode window; a failed connection marks the calibration stale
(`mark_lost`); the sweep asks for the level that gives the size wanted. The trust order is gone.

## Run 92: calibrating the sources (G6; 2026-12-19, branch `run-92`)
Built, with the user's agreement to leave out the trust order and to apply the correction
automatically: `source_cal.rs` (frequency table asked/measured, size, delay, stale after 30 days,
kept per source in the data folder), `--calibrate-source` (`src/cal_source.rs`), and the Bode
sweep asking for the frequency that gives the one wanted and dropping the coarse tolerance
when a fresh calibration exists. The trust order of G6 was not built. No window button yet.
Open: sound output and SDG/JDS6600 untried; the ESP32's sine near 30 kHz cannot be counted.

## Run 91: arbitrary waves and patterns on the card (G5; 2026-12-19, branch `run-91`)
Discussed first and split: 91 is this, 91b (dropped later, user 2026-12-19) the new decoder-test patterns and the test
generator's arbitrary mode (both need the firmware and its toolchain, which this
computer did not have). Built: `Wave`, `Source::arbitrary` (SDG, JDS6600, sound output;
files: WAV, `.oszi`, capture CSV), `Source::pattern` and `generators/pattern.rs` (UART,
I2C, SPI, pulses as samples for the sound output; those and CAN, LIN, 1-Wire as the test
generator's existing commands), Mode **Pattern** and the **File** row on the card.
Manual: docs/features/generator.md. Not done: the replay of a capture or pattern outside
the card (the form was never settled: `--play` or a button), the ESP32's own arbitrary mode.

## Run 90b: one behaviour for the scope graph (2026-12-17, branch `graph-view`, merged)
Discussed first: the graph is a window on a signal and the mouse moves it the same way
whatever it shows (running, stopped, scrollback, recorded, opened file). Between separate
captures the view stops at a capture's end and pushing on goes to the next. Merged after
the user agreed; not tried on the VDS1022. The rule: docs/features/display.md, "Looking
along the signal".
- [x] A test of the mouse on a running, stopped, scrollback, recorded and opened capture
      (`src/app/graph_tests.rs`)
- [x] The timeline says what was recorded before and after (`Timeline::around`)
- [x] One way to move, on into the scrollback; a moved running scope stands still
- [x] Ctrl + wheel and the top marker move trigger point and signal together
- [x] A double click goes back to where the moving started
- [x] No bar while the screen is live; moving the view holds it and the bar comes
- [x] Manual, `docs/about.md`, TESTPLAN.md

## Run 90: the scope screen's view, Esc, the counter and channel colours (2026-12-17, branch `run-90`)
Discussed first: Shift + wheel pans and no longer changes volts/div (not moved elsewhere);
Esc closes only graphs and cards of the main window that were opened; readings follow the
panned view; the view goes back on Home, Run and a double-click; the scrollbar is the scope
screen's only; math is light grey; saved settings get the new colours, picked ones too.
- [x] Panning a capture that holds more than the screen: right-button drag, Shift + wheel
- [x] A scrollbar under the scope graph where there is something to pan
- [x] Esc closes the panel opened last; Home alone goes back to live
- [x] Counter window: all channels at once, each with a switch
- [x] CH1 yellow, CH2 cyan, CH3 magenta, CH4 green, math light grey (settings version 2)

## Channel cards folding to one line (2026-12-17, branch `channel-fold`)
Asked by the user, a run between the planned ones.
- [x] A `>` in each channel card's head, as on the Trigger card: the channel cards fold
      together to their number, name and switch. The half-fold arrow
      at the bottom stays
- [x] With four channels, the CH1/CH2 and CH3/CH4 rows fold on their own, either way

## Run 89: the port list, bursts, modulation and sequences (G4; 2026-12-17, branch `run-89`)
Discussed first: all four parts; the new controls for the test generator and the sound
output only (the Siglent SDG and JDS6600 have never met a device); the port list opens
nothing; sequences timed by the program or by the generator; one **Mode** row on the card,
the steps in a window; a step holds frequency, level and dwell.
- [x] **Where** typed or picked: serial ports with their USB names, CP210x first; the LAN
      searched for a Siglent only when asked
- [x] Burst (cycles), gate, one burst when fired, single edges
- [x] AM, FM, FSK, PSK, ASK
- [x] Sequences
- [x] The generator's firmware makes its samples in passes over each block: with everything
      in one loop it no longer kept up (bench cases "bursts", "modulations", "sequences")

## Run 88: waveforms and the sound output (G3; 2026-12-17, branch `run-88`)
Discussed first: all five items; the sound output through `cpal` on every system; DC
offset the only output setting (load, DC blocking and shutdown left out); no cable to the
Scarlett, so its measurements are under "Your tests".
- [x] The source is called "Test generator (ESP32)"
- [x] Square wave on the sound output, so the Bode sweep offers it too
- [x] Sound output: the device picked from a list or typed
- [x] Sound output: the sample rate, of those the device takes, and what the hardware
      really runs at (Linux)
- [x] G3: DMA output in `tools/siggen` (400,000 samples a second a channel, measured),
      then the shapes and output settings on every source (`Signal`), Siglent and JDS6600
      from their documents only

## Run 87: the signal generator (G1 and G2; 2026-12-17, branch `run-87`)
A card under the Trigger card, not a window as first planned (user, 2026-12-17), always
there and folded at first.
- [x] G1: the source thread and rows out of the Bode window (`src/app/outputs.rs`); one
      device, one user
- [x] G2: the Signal generator card (`src/app/generator_card.rs`): source and port and
      "Same on CH2" in its ⋯ menu, sine or square, frequency with 1 kHz and A440, level,
      presets, output switch; off when the panel is hidden, the source changed or the
      program ends
- [x] German and French, settings lists (`generator` is setup, `generator_presets` a
      preference), manual, bench case "generator card"

Chosen without asking (user: "use your own recommendations"): the tone buttons set the
frequency only; with a slope trigger unfolded the panel now scrolls a little at 1360×820
to reach the card. Not run on the scope (the user's program held it).

## Cleanup after the structure settles (code review of 2026-12-14; finished 2026-12-16)
No change in what the program does. Branches `cleanup/*`; the last part is
`cleanup/state-split`, a commit per step.
- [x] Poison-safe locks: `Mutex::locked()` (`crates/instruments/src/lock.rs`) in place of 260
      `lock().unwrap()`. Clippy finds only 24 other production `unwrap()`s (test servers,
      invariants): the `unwrap_used` lint was left off as noise
- [x] `main()` split: `run_command`, `window_options`, `print_help`, `run_window`
- [x] `spectrum_plot`: the axis maths in `Axes` (`src/app/spectrum_axes.rs`, with tests);
      `Core::send` takes a family's command as it is
- [x] `OscApp`: each feature's state in a struct in that feature's file, the windows' open
      flags in `Open`; two doc comments back on their fields. `Saved` stays flat (user,
      2026-12-16): nesting it changes the form of settings and setup files
- [x] The long `*_body` functions split by section (bode, charge, declog, eye, jitter,
      logger, mask, power, scrollback, search); the others were under 90 lines already
- [x] `engine.rs`: feeding the stores, frames, recording and tests in files under `engine/`
- [x] Number formatting and test signals: looked, no doubles
- [x] Archive: DONE.md keeps runs 72 on, the rest is in `docs/history/`

Checked by the tests and by comparing every text and shape that each window and popup
draws for one fixed capture, before and after: the same but for the log's timestamp. That
covers the windows as they open; with data in them (logger rows, a decoded log, search
matches, Bode points) the moved code was not compared. Tried on the scope and the ESP32 through an ignored test (not the buttons).

## Run 86, second part: CH3 and CH4 beyond the core (2026-12-16, branch `run-86`)
Agreed with the user before it: everything left on the list; math, XY and Bode each have a
pair of channels of their own; hold 3 or 4 with ↑↓ for volts/div. Tried with the tests,
and pictures of the decode and math popups with a four-channel demo. **CH3 and CH4 on no
real scope; the VDS1022 not tried after these changes.**
- [x] `Pair` (`settings.rs`), two different channels: both lines of each two-line decoder,
      UART and K-line's two lines or ends, math, XY, Bode
- [x] Software triggers, logger (`logger::MATH` after the channels), decoded log (also
      `--channel 1` to `4`), auto-identify (every pair, so two buses may be found), `.oszi`
      and WAV files (four signals). The mask test took four already
- [x] Math and formulas (`ch3`, `ch4`), cursors on CH3 and CH4: `MATH_CURSOR` was CH3's
      number
- [x] Keys: hold 1 to 4 with ↑↓; a number tapped alone switches on letting go
- [x] Found on the way: reference differences, the power window's ripple and a note of the
      Bode window kept to CH1 and CH2
- The settings' `VERSION` was not raised for the new forms: version 1 is in no release

## Run 86, first part: the groundwork for CH3 and CH4 (2026-12-16, branch `run-86`)
Agreed with the user before it: only the groundwork; a choice of a channel the scope has
not got stays; old settings need not be read; alternate trigger on any two channels to the
backlog (no scope with four channels has it). Tried with the tests and `--probe` on the
VDS1022; **CH3 and CH4 on no real scope.**
- [x] `Chan` (`settings.rs`) for every stored channel number; it indexes only lists of
      `MAX_CHANNELS`, so the two-channel clamps are gone. `Wires` for the UART and K-line
      choice. A decoder of a channel the scope has not got says so
- [x] Settings and setup files have a version (`VERSION`, `Saved::migrate` in
      `src/app/mod.rs`); files without one are not read. The old switches and the migration
      part of `Saved::tidy` are gone. Capture files are read as before
- [x] The software trigger's text and pattern, and the frame search, take four channels

## Run 84: one SCPI client, and 70K records (2026-12-16 and 17, branch `run-84`)
Scope agreed with the user on 2026-12-16: go further than "mark `scpi.rs` legacy" and move
everything to the thin client. The real scope was contacted only for the 70K records.
- [x] 70K records on the SDS1104X-E (from run 85), with 7K as a choice (Settings → Scope
      connection → Record length); held on the real scope in short series (FINDINGS.md,
      "70K records"), a long stretch of use untried
- [x] Identification (by address and in the LAN search), `--scpi-query`, the OWNO-to-OWNO
      driver, the mock SCPI scope's driver and the SDG generator on `client.rs`; `scpi.rs`
      deleted with its quirks (nothing set them), its `*IDN?` recovery and three-times
      identification; the transports' own `reconnect` and `recover`, then unused, too
- [x] `client.rs` got what two or more of them need, run only when asked: `again_if_lost`,
      `errors`, `ask_line`, openers, a device clear after reconnecting, the `#0` block
- [x] The command table of the code review, in a lighter form (user): the OWNO link's
      commands named once (`owno_scpi::command`), a test that the server knows them, and
      one that it knows every command the MCP tools build. The server's `match` stays
- [x] Release notes drafted (`packaging/notes-0.6.8.md`), CLAUDE.md and the manual brought
      in line, `SDS1104X-E-remote-test-plan.md` deleted (out of date; git has it)

## Run 83: the SDS1104X-E's driver on the real scope (2026-12-16, branch `run-83`)
Done with the owner's scope over the internet, shortened by the user: what was tried is in
[TESTPLAN.md](TESTPLAN.md), "Run 83", which also lists what stays untested (the screen, level 7,
endurance and pause measuring, 70K, knobs, the cable). The scope was reset once, after a hang.
- [x] `--capture --source <address>` (and the scope's own probe factors), so a network scope can be
      tried without the window
- [x] Probe, settings, Normal and Single, four channels, 5 and 2 us/div on the real scope
- [x] A late empty waveform answer no longer stops the driver
- [x] Not done, by the user's decision: the logs of run 80 cleaned and kept for the fake, the plan file
      brought in line, each session's log into the fake

## 0.6.7: the SDS1000X-E's other models (2026-12-15, asked by the user)
- [x] The driver takes SDS1104X-E, SDS1204X-E, SDS1102X-E and SDS1202X-E (`MODELS`), with
      the channels from the name; a two-channel one is asked nothing about C3 and C4; the depth
      by pairs of channels taken as on the SDS1104X-E (not seen). Fake of any model
      (`FakeScope::model`, `--mock-scpi-scope --sds1104xe --model`), tests in the driver and
      the window. Released as 0.6.7, "for testing only"

## Runs 81 and 82: the SDS1104X-E's driver, against a fake (2026-12-14, branch `run-81`)
Done in one run. Not tried on a real scope: that is run 83.
Agreed with the user on 2026-12-14, from run 80's [FINDINGS.md](tools/survey/FINDINGS.md), on the
assumption that level 7 shows CH2 to CH4 behaving as C1. Run 81 (the manual against the recording, a
second round) is folded in here: the manual is checked only where the driver relies on something.
Greenfield: the old scope drivers and their fake go first; `scpi.rs` is not used or touched.

What version 1 does (user, 2026-12-14):
- **Raw socket only** (`scpi:tcp:host:port`). VXI-11, HiSLIP and USBTMC come in later versions, each
  only once someone can try it on a real scope; the thin client is written so they can be added
  without touching the driver
- **One connection for everything**, a reconnect only after a timeout (the survey's new connection
  per fetch is suspected of the hangs; run 83 shows whether one socket holds)
- **A minimum gap between fetches** (start: 0.5 s), a setting to lower it; the limit is measured in
  run 83 with the owner standing by
- **The capture loop**: Auto or Normal, fetch when `INR?` bit 0 is set (nothing else reads `INR?`);
  Single is one cycle (clear `INR?`, `TRMD SINGLE`, wait for `Stop`, fetch)
- **Depth 70K at most**, for Single too; `Capabilities::record` stays one fixed number (letting it
  vary waits for run 85). Channels switched first, then the depth, then `MSIZ?` read back
- **Features**: per channel volts/div (continuous), offset, coupling, probe, bandwidth limit, invert;
  time bases 5 ns to 20 s/div (no 2 ns, 50 s, 100 s); edge trigger with level, slope, source and
  delay; Auto, Normal, Single; auto set; four channels. Pulse, interval, dropout, slope, runt and
  video triggers wait
- **The probe factor is the scope's** (`Cn:ATTN`): read from it and shown in the window, so the two
  cannot disagree. Trigger level sent divided by it (it is read back at the tip)
- **After a hang** the window says plainly that the scope stopped answering and may need switching
  off and on; the driver tries one reconnect and nothing more, and never sends a command twice
- The driver claims only the SDS1104X-E, with any firmware (user, 2026-12-14); the survey's was
  8.1.6.1.35R2, so another one is named in the log. Any other scope is told plainly that it is not
  supported yet: there is no old driver to fall back to

Items, in this order:
- [x] **The old scope drivers out** (user, 2026-12-14): delete `scpi_scope.rs` and `scpi_scope/`
      (Siglent old and new, Rigol, Hameg, the generic loop, the old fake) and their entry in
      `registry.rs`; what only they used goes too (`Family::quirks` of theirs in `scpi.rs` waits
      for run 84). The transports, `scpi.rs`, the traffic log and the logs in
      `tests/data/scopes/` stay. A scope of another make that answers `*IDN?` gets a clear "not
      supported yet" in the window and `--probe`. With it: CLAUDE.md's layout (its two sections
      on what the logs show stay), ARCHITECTURE.md, `docs/` (about, network instruments,
      acquisition, development), TESTPLAN.md
- [x] **The fake scope**, from run 80's recordings only: the answers, rounding and timing as
      recorded, the depth rules by channel, `INR?` and `SAST?` as they behave, the trigger edge at
      centre + `TRDL` × rate, the level at the tip; a square wave made from the settings (the logs
      cut waveforms to 300 bytes, so the samples are made, not replayed); and the faults: a fetch
      that hangs, a lost answer, a closed connection. In the instrument layer, feature `fake`
- [x] **The thin client** in a new file: the raw socket, line feeds, `#9` blocks, `*IDN?`, numbers
      with units; timeouts and one reconnect; nothing assumed of any instrument
- [x] **The driver**, straight on `Scope` (no trait of its own between: there is one such
      scope so far): settings with read-back, the capture loop, the fetch gap, the hang report.
      Each rule carries where it comes from (FINDINGS.md section)
- [x] **The manual where the driver relies on it**: for each command the driver sends, the guide's
      page beside the recording's evidence, in FINDINGS.md; a contradiction is decided by the
      recording
- [x] **Tests on the fake**: settings and their rounding, captures in Auto, Normal and Single,
      new-capture detection, the trigger's place, four channels, depth by channels, each fault
- [x] The window and `--probe` with the new driver against the fake (`--probe` on a fake address),
      a picture of the window; docs: the manual's page on LAN scopes, `docs/about.md`

What came of it, beyond the items:
- The record is 7K or 14K thinned to 7K, 5000 points across the screen; 70K waits for run 83 or 85
- The guide has the interleaved depths and the delay's sign the other way round than the
  recording, and does not say that `WFSU … NP,0` ignores the thinning
  ([FINDINGS.md](tools/survey/FINDINGS.md), "The guide beside the recording")
- `Capabilities` has `own_probe`, `bandwidth_limit` and `fetch_pause`; `Scope` has `probes` and
  `set_fetch_pause`
- Found on the way: with CH3 or CH4 as the trigger's channel the program panicked (`1 - source`, in
  the engine and the screen), and the zoom window drew CH1 and CH2 only. Both put right

## Run 80: the survey of the SDS1104X-E (2026-12-13 and 14, branch `run-80`)
Levels 0 to 6 done; what it found: [tools/survey/FINDINGS.md](tools/survey/FINDINGS.md). Level 7 and the
cleaning of the logs moved to run 83 (user, 2026-12-14).
Raw socket (`scpi:tcp:`): VXI-11 does not cross a plain port forward. No fake or mock scope
anywhere in the survey (the real scope is the only source of truth); no code of this
repository is used. Nothing is sent that the guide does not list for the SDS1000X-E; no
`*RST`, `CAL`, firmware, network, storage. One command in flight; a command without an answer
is never repeated. A first round (2026-12-13, levels 0 to 6 by a first script) found much,
but its table and script were incomplete: both are rewritten, the first round's logs removed,
and its findings kept in `tools/survey/README.md` as expectations the rerun must confirm.
The rerun starts only when the user says so (user, 2026-12-13: rewrite everything, remove the
old data, **then ask permission**; the run itself needs no approval of each step).
- [x] **The right manual.** "Digital Oscilloscopes Programming Guide EN02E" (336 pages),
      byte-identical to the "Oscilloscope Programming Guide" that Siglent NA lists for the
      SDS1000X-E; each command has a table of the models it holds for. Its examples are from
      firmware 7.6.1.15, the scope has 8.1.6.1.35R2: where they differ is a finding. Kept
      outside the repository (Siglent's copyright)
- [x] **The table and the script rewritten (2026-12-13)**, in `tools/survey/` (README.md says
      how): `table.py` (194 rows, each with the guide's page; `table.tsv` is made from it),
      `survey.py` (table-driven levels and named experiments, a report, results and raw
      waveforms in `runs/<time>/`, everything changed put back from a snapshot and checked;
      `survey.py plan` lists what a run sends). Tried against a stand-in server on this
      computer only (a throwaway, not in the repository); **not yet against the scope**
- [x] Stale data removed: the first round's logs, state file and old table
- [x] **Permission from the user, then the rerun** (2026-12-14): levels 0 to 6, resumed after each
      of seven hangs, with the changes the user agreed to (FINDINGS.md, README)
- [x] **Read the report** (2026-12-14): [tools/survey/FINDINGS.md](tools/survey/FINDINGS.md), with
      the README's expectations confirmed or not and what is still open
- [x] **Firmware** (user, 2026-12-13): the driver will accept only 8.1.6.1.35R2 (in the plan of runs
      81 and 82). Other firmware is added only after an owner has confirmed that everything works on it

What the levels cover (details in the README and `table.py`): 0 identity and framing, 1 every
query that only reads (with the four known silent ones, once more), 2 a waveform against the
scope's own `PAVA`, at several volts/div and offsets, 3 each setting sent back as it was,
4 each setting changed alone and put back, 5 acquisition: the state machine, `*OPC?`, **how a
new capture is told from an old one**, `WFSU`, every depth with one to four channels on (and
fetched whole against fetched in pieces), every time base, the acquisition modes, 6 trigger:
the delay's sign, the level against the edge, hold-off, **every trigger type** (edge, pulse,
interval and dropout also fired on the 1 kHz square; slope, runt and video only set and read
back: nothing here to trigger them), each channel's own settings, `SET50`, captures a second,
auto set.

**Telling a new capture from an old one** (the question for the driver's capture loop). The guide
has `INR?` bit 0 ("a new signal has been acquired", cleared by reading it), `SAST?`, and nothing
else: `WF?` has only `DAT2`, no descriptor, no timestamp. The first round read `INR?` as 8193
every time in auto mode, which says only that acquisitions come faster than the reads. The
rerun's `new_capture` tests, side by side and at four time bases and two depths: how often bit 0
is found set; the (bit before, bit after, samples changed) counts of back-to-back fetches; the
single-shot cycle (clear `INR?`, `TRMD SINGLE`, wait for `Stop`, fetch: exactly one new capture,
at what rate); Normal mode with a level the signal never reaches (does anything say "no new
capture"?). The answer decides whether the driver can use `INR?` in a running scope or must take
a single-shot cycle per capture.
**Answer (2026-12-14)**: bit 0 agreed with the samples every time, in Auto (also free-running) and
Normal; a driver can fetch when it is set, as long as nothing else reads `INR?` (FINDINGS.md).

## Runs 78 and 79: more than two channels (2026-12-12, branch `run-78`)
Asked by the user: do both, choose what is recommended, release 0.6.5 after.
`MAX_CHANNELS` (4, in `ownoscope-instruments`) gives room; the scope's `Capabilities`
say how many are in use (`Settings::channels()`, `Limits::channels()`).
- [x] Core: `Settings::ch`, `Frame`, timeline, live reading, persistence, averaging,
      filters (a thread for each long channel), analysis, auto set (crosstalk from the
      biggest other channel), auto range, self-test, search, export, files; saved settings,
      captures and setups of two channels still read (`settings::read_list`, `padded`);
      recorded commands and sessions unchanged
- [x] Instruments: the mock scope with four inputs (`MockDriver::four_channels`), channel
      count of Siglent, Rigol and Hameg from the model number; the OWNO server's block holds
      any number of channels, the old two-channel one still parses
- [x] Window: channel cards two to a row, four colours (light and dark), panes for each
      channel and the math beside any of them, readings, persistence and phosphor per
      channel, trigger source row, keys 3 and 4, spectrum and other views' source pickers,
      translations
- [x] SCPI server `:CHANnel3` and up, channel names checked against the scope's count; the
      command line and the report go by the channels there are
- [x] `OWNOSCOPE_DEMO_CHANNELS=4`: the demo with four inputs, for pictures and for trying

## Run 77: lists and controls from the scope (2026-12-12, branch `run-77`)
Agreed with the user before it: whole features a scope lacks are hidden, single choices
greyed with the reason; another scope gets the nearest it has; our own auto set
everywhere; auto range off where captures come too slowly; the VDS1022's lists while no
scope is there. The server telling its capabilities was taken out by the user (Backlog).
- [x] Volts and seconds per division are numbers in the settings, with the limits of the
      scope that is open (`crates/core/src/limits.rs`); files and saved settings of before
      are read; commands sent to the VDS1022 and recorded sessions unchanged
- [x] Lists of the Siglents, the Rigol and the Hameg from their guides, instead of the
      VDS1022's
- [x] Coupling, trigger kinds, alternate and external trigger, peak detect greyed;
      calibration, firmware, multi port hidden; recording and the decoded log say why not;
      SCPI commands for what is not there refused
- [x] Auto range goes off with a message under five captures a second (`autorange::Pace`)
- [x] An opened file's view stays as saved, whatever scope is there

## Run 76: the Rigol DS1000Z and Hameg HMO drivers (2026-12-12, branch `run-76`)
Asked by the user: use every source, ask nothing. Read for facts only: Rigol's and Hameg's
programming guides, the HMO3000 user manual, libsigrok, scopehal, `ds1054z`, necobit's
DS1054Z notes, three MCP servers for the DS1000Z, GPIB-MCP's issues 181 and 186, a QCoDeS
HMO3524 driver. **No real scope has been tried since.**
- [x] The owner's DS1104Z log, anonymized and cut down, as tests: volts, time, trigger level
      (with the probe factor) and the trigger's place were right in 0.6.4
- [x] Why it stalled over VXI-11: `SYST:ERR?` after a trigger level off the screen (4 of 4,
      against 0 of 9 within it). Levels and offsets are kept within range for every make,
      and the Rigol is not asked for errors. A fifth stall, after `:TFORce`, has no cause
- [x] After a timeout: a new VXI-11 link with a device clear, late answers dropped up to the
      instrument's own name, nothing sent again; a raw socket is closed with a reset
- [x] Port 5555 tried for an address alone, and a Rigol's raw socket before VXI-11
- [x] Rigol: trigger on a hidden channel, samples given twice, partly filled screens, rests
      after settings, `*OPC?` and `:TFORce`; what RAW reads need is noted at run 85
- [x] Hameg: `COMPlete` is finished, `STOP` is not yet; `BREak` before arming anew; options
      that change the samples off; offset limits; a recognised probe's trigger level; the
      signs of position and offset read from the first capture
- [x] `tools/lanscope` version 4: the same questions for the Rigol and the Hameg; both
      scripts tried against pretend scopes (PowerShell 7 on Linux)
- [x] The whole program against a pretend DS1104Z that leaves a question unanswered; manual,
      test plan, notes of 0.6.5

## Run 75: the Siglent SDS1000 and SDS2000 series, from the testers' logs (2026-12-11, branch `run-75`)
Asked by the user: use every source, decide alone. Read for facts only: Siglent's guides
EN02E (old commands), EN11D and EN11G (new ones), scopehal, libsigrok, the lab-mcp
driver, Toronto's muon script. **No real scope has been tried since.**
- [x] Two owners' logs (SDS1104X-E, SDS1204X-E), anonymized; a simulated X-E with their
      faults in the tests
- [x] Why they stalled: the trigger level was sent times the probe factor, which the scope
      multiplies again, so it was off the screen; then `FRTR` at every poll. The level is
      read back now; a force is `TRMD AUTO`, at most three times before arming anew; empty
      blocks and timeouts are tried again
- [x] Samples scaled as in the logs; one channel stays on; the way the trigger delay
      counts is told from the first triggered captures
- [x] The new set: arming, forcing, 16-bit samples on HD models, depth 10k or 20k, the X
      Plus from firmware 1.3.5R3; which models speak which set
- [x] `tools/lanscope` version 3: states around arming and forcing, level, channels (the
      PowerShell one tried with PowerShell 7 on Linux)
- [x] Manual, test plan, version 0.6.5 (not published yet)

## Run 74: the newer Siglents and the pre-alpha, release 0.6.4 (2026-12-11)
Agreed with the user before it: the SDS2000X Plus and SDS800X HD **and the other models
with the new commands**; memory depth set small; the window asks about the log the first
time an untried driver connects; merge and publish. The user was away for the rest.
**No real scope has been tried.**
- [x] Siglent's new command set (`scpi_scope/siglent_new.rs`), scaled by the waveform's
      description; 12 bits fetched as bytes; 50 ms between commands but on HD models
- [x] SDS2104X and other SDS2000X by the old set, a guess
- [x] `Scope::untried` and the question about the traffic log (`app/log_question.rs`)
- [x] Manual, `about.md`, development release

## Run 73: the shared SCPI scope driver, Rigol and Hameg (2026-12-11)
Agreed with the user before it: as listed; the log with the first few waveforms in full;
the Rigol's screen points rather than its deep memory; the owner's settings are
overwritten, with a warning. **No real scope has been tried.**
- [x] One driver for other makes (`crates/instruments/src/scpi_scope.rs`) with a command
      set per family; the Siglent experiment is its first. A setting a scope has not got
      is named in the status and the scope kept (before, it was opened again and again)
- [x] The traffic log (**Settings → Scope connection**, `--scpi-log`)
- [x] Rigol DS1000Z / MSO1000Z; the LAN search no longer offers a port 5025 from a bare
      address on an LXI page
- [x] Hameg / R&S HMO
- [x] A fake scope per command set, from the owners' reports

## Run 72 (2026-12-11, branch `feature/run72`; merged at the user's word)

Movable text on the graphs.

- [x] Boxes of text on the graphs can be dragged elsewhere (user, 2026-12-10), kept as
      parts of the graph's (on a split screen the pane's) size, a double click puts one
      back. Agreed 2026-12-11: **all boxes except the rows along the top of the scope
      screen** (scales, time/div, time, capture number, DEMO and warning tags) and axis
      labels
- [x] One piece for all of them (`src/app/text_boxes.rs`); "Put all text back" in each
      graph's popup; dragging a box moves nothing under it
- [x] Cursors of the scope graph also in the zoom window, movable there too (agreed
      2026-12-11)
- [x] **Parts of the window** is gone: settings panel and tool icons under Appearance →
      Look, measurements and scrollback strip in the Tools menu (user, 2026-12-11)
- [x] Tests, manual page

