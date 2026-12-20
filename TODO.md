# OWNO Scope — to-do list

Open work only: finished runs and items are in [DONE.md](DONE.md), what is still to be
tried on the bench is in [TESTPLAN.md](TESTPLAN.md). Each item is listed once, and says
in its text where it came from. A new wish or bug goes into [BACKLOG.md](BACKLOG.md), in the place its
priority gives it (the Backlog, low priority, not going to build and the parked work for other
scopes were split off from this file on 2026-12-13).

No run waits for anyone (decided 2026-11-30). What needs hands or eyes (rewiring,
disconnected inputs, a meter, looking at a screen) is built and tried as far as it
goes with the wiring as it is, then written under "Your tests" in TESTPLAN.md, saying
what is still unverified. Such an item is ticked off, with that note.

## Next up
Runs 43 to 67 are done (the layered rebuild of [ARCHITECTURE.md](ARCHITECTURE.md) up to
phase 6, then auto ranging, long records, auto-identify, the jitter breakdown, the
decoded log and the trigger hunt). The interface was tidied in runs 68 to 72. The
pre-alpha for other scopes over the LAN (runs 73 and 74) is out, runs 75 and 76 corrected
the drivers from the testers' logs, run 77 made lists and controls go by the scope, and
runs 78 and 79 (more than two channels) went out in 0.6.5, runs 80 to 84 (the SDS1104X-E's
driver, from a survey; one thin SCPI client) are done. Run 86 (CH3 and CH4 beyond
the core; its power analysis item went to BACKLOG.md) and the code cleanup after it are
merged. Then further makes (parked in BACKLOG.md).
The items of BACKLOG.md can go between them; the user picks.

### Where we are (2026-12-17, for a session that starts fresh)
- Runs 80 to 84 are done ([DONE.md](DONE.md)). What the SDS1104X-E does:
  [tools/survey/FINDINGS.md](tools/survey/FINDINGS.md). The scope's address is not written in
  any committed file. The survey's run folders (`tools/survey/runs/`) are not committed.
- **How the user wants to work**: make a plan and show it before starting any action; never
  contact the scope, run a survey, delete data or start a new step on an assumed go-ahead:
  ask first. Each hang of the scope costs its owner a trip: keep fetch series short and spaced.
- Small things open: `--capture --autoset` on the SDS1104X-E stops at 100 ns/div (run 83); the
  late empty waveform answer has no test on the fake; the Windows bug hunt below is untouched.
- 0.6.8 released as the latest release, not a pre-release (user, 2026-12-16).
- Run 87 (generator parts and the Signal generator card, G1 and G2) is merged into `main`,
  still to be tried by the user ([DONE.md](DONE.md), TESTPLAN.md).
- Run 88 (G3: waveforms, the sound output through `cpal`) is done and merged; its "Your
  tests" are in TESTPLAN.md. Run 89 (G4: the port list, burst, modulation, sequences) is done and merged
  ([DONE.md](DONE.md)); its "Your tests" are in TESTPLAN.md. Run 90 (the
  scope screen's view, Esc, the counter, channel colours) is done and merged ([DONE.md](DONE.md)).
  Run 90b (one
  behaviour for the scope graph) is done and merged ([DONE.md](DONE.md)). Run 91 (G5, arbitrary
  waveforms and the patterns in the window) is done and merged ([DONE.md](DONE.md),
  TESTPLAN.md). 91b was dropped (user, 2026-12-19: too little value).

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## Manual: pictures, diagrams and a way in — run 101 (started 2026-12-19 on `run-101`, half done; **continue without asking**: firmware commands for the decoders the board lacks may be uploaded, the scope and generator are connected) (from a review of `docs/`, 2026-12-19; the user has more items to add)

A review of the manual found 52 PNGs and one SVG (`impedance-wiring.svg`), none orphaned or
broken, but many newer features without a picture, most pictures dated 2026-12-10/11 while the
window changed on 12-19, and long pages written feature by feature with no task-first way in.
Items, in the order suggested:

- [x] **The repository's `README.md`**: bring it up to date (audio tests, the generator, the
  SDS1104X-E and network instruments, four channels, the newest decoders and analysis windows)
  and make it more inviting, as the shop window of the project: a short pitch, a few
  screenshots (the main window, a decoder, the spectrogram, the audio tests, the light theme),
  a feature gallery rather than one long bullet list, and the install line high up. Keep the
  facts honest ("not yet proven on hardware" stays) and `docs/` as the place for detail.
- [x] **Retake the pictures** (done 2026-12-19 on `run-101`, on a Mac: `tools/docshots.py` now finds the port, writes versioned setups, works in a copy of the data folder and waits longer) with `tools/docshots.py` (needs the scope, the generator wired up
  and an unblanked screen; `BACKLOG.md` already has this) and diff them against the old ones
  before trusting any.
- [ ] **Pictures for what has none** (done: cards, Settings sections, Identify, references, decoded log, trigger hunt, software trigger, scrollback settings, Bode settings; **left:** PN532, the split-wire view (needs two UART ends), Tools menu (docshots cannot click yet; the timeline bar is done, with little history in it: `moves` did not show), source picker with the LAN search, pages with no image; the decoders, shortcuts and before-and-after pairs of 2026-12-20 are done, see DONE.md): the timeline bar and scrollback (`history-testing.md`
  is built on it), trigger hunt, decoded log, Identify, the Settings window (beyond the Icon
  rail tab), the Bode source and sweep settings, the source picker with the LAN search, the
  Trigger card (Regular, Alternate, Software), the channel and Timebase cards, auto set and
  auto range, cursors with delay measurement, reference traces, pointer readout and zoom,
  movable text boxes, the Tools menu and shortcuts table. Decoders: K-line, smartcard, USB,
  infrared, magnetic stripe, quadrature, PS/2, Wiegand, PN532, the stacked messages (Modbus,
  NMEA, AT, MIDI) and the split-wire view (only UART, I2C, SPI, CAN, LIN, 1-Wire have one).
  Pages with no image at all: `files.md`, `about.md`, `advanced/remote-control.md`,
  `network-instruments.md`, `command-line.md`, `mcp.md`. Each new shot is a `shot(…)` in
  `tools/docshots.py`; a window needs an `OWNOSCOPE_POPUP` name or a `views=` entry.
- [x] **Schematic drawings** (done: generator wiring, Bode, shunt, trigger anatomy, network, scope's trigger vs the program's, roll mode, eye folding, multi port, crosstalk, jitter parts) as plain SVG in the style of `impedance-wiring.svg` (760 wide,
  CH1 orange, CH2 blue, ground dashed; no scope needed): the generator's wiring
  (`advanced/test-generator.md`, now a table), Bode connections and the sweep's sources
  (`bode.md`), shunt or current probe and the joined grounds (`recording.md` Charge counting,
  `signal-analysis.md` Power), trigger anatomy (level, holdoff, pre-trigger, the pulse-width
  and slope conditions; `triggers.md`), Alternate and the scope's trigger versus the
  program's (which captures are kept), sample versus peak detect versus high resolution on a
  narrow pulse (`acquisition.md`), roll mode and what recording and scrollback keep, the
  jitter's parts and how an eye is folded from a trace (`signal-analysis.md`), the multi port's
  pinout (`triggers.md`), the program, SCPI, VXI-11, HiSLIP and the instrument
  (`network-instruments.md`), and the crosstalk test setup (`acquisition.md`).
- [x] **An "I want to…" page** (`docs/tasks.md`) linked from `docs/README.md`: find a glitch, read a serial
  bus, check a power supply, measure a speaker, record slowly for a day; each a few lines and
  links into the right sections.
- [ ] **Shorter, clearer pages** (done: `following-the-signal.md` split off `acquisition.md`; `development.md` is marked as for contributors in the index; the trigger Level row is a table of its own): `acquisition.md` (342 lines) could be split; move
  `development.md` (735 lines, for contributors) out of the user index; split the Level row
  of the trigger Basics table into short rules and a separate shortcuts table.
- [x] **Before and after pictures** (done: Auto/Normal, Sample/High resolution; trigger level and holdoff left: tried 2026-12-20, a holdoff pair on a 0x55 burst looked the same, since the scope triggers on the first edge in both; needs a signal where a mid-burst edge would be caught) where behaviour surprises (trigger level and holdoff,
  high resolution against sample, Auto against Normal); peak detect already has one.
- [x] **A glossary** (`docs/glossary.md`; linking it from the pages that use the words is left) (holdoff, coherence, crest factor, IMD, Vas, coupling, …) linked from
  the pages that use the words.
- [x] **Mark what is unverified** (done for network instruments, USBTMC, the sound output and input; CH3 and CH4 already carried one) on the feature pages (USBTMC, CH3 and CH4, network
  scopes, the sound output), one line each linking to the table in `about.md`.

## Generator choice in the tool windows, and more audio tests — proposed run 102 (user, 2026-12-19)

- [ ] **Generator selection is slightly inconsistent between the tool windows.** First look,
  then suggest options to the user, and implement only after they pick. Where it shows up: the
  Signal generator card (`src/app/generator_card.rs`, `generator_source`), the Bode window
  (`bode_window.rs`, `bode_source`, its own `generator: Kind`), the audio window's Sweep, Impedance and
  Multitone tabs (`ess_tab.rs` keeps `ess_port` and a `Device`; `tones_tab.rs`), the tracking
  generator (`tracking.rs`) and `outputs.rs` (one device, one user). Things to compare: where the
  source and port are chosen, which kinds each window offers, what happens when two windows want
  the same device, whether the level field and its unit hints match, and how a failed
  connection is shown. Likely options: one shared source picker widget (`ui_kit`), or all
  windows following the card's source with an override; the report should say which.
- [ ] **More audio tests** (to be chosen with the user; candidates, none decided): THD+N
  against level and against frequency, a frequency-response check with a pass/fail mask,
  channel separation and crosstalk, noise floor and signal-to-noise (A-weighted too), a
  loudspeaker polarity check, a microphone or room measurement (RT60 from the sweep's impulse
  response), a wow-and-flutter reading from a 3 kHz tone, and a headphone or earphone
  matching check from the impedance sweep. Each builds on the audio window's tabs
  (`audio_window.rs`) and the runs 96 and 97 code; `BACKLOG.md` section A lists what is
  parked.

## Probe compensation for probes with several trimmers — proposed run 103 (from BACKLOG.md; user, 2026-12-07 and 2026-12-19)

Today `crates/core/src/probecomp.rs` and `src/app/probe_window.rs` judge the corners of the
1 kHz square in time and say "under", "over" or "compensated": right for the one screw of a
×10 probe on the VDS1022. Faster probes (100 MHz and up, on the scopes of the later runs) have
several set screws: a low-frequency trimmer at the plug and further ones at the probe's head
or box for the high end, each acting on a different part of the edge. The window must guide
the user through all of them.

- [ ] **Read the square wave by its odd harmonics** (the user's idea: "the phase relations of
  the odd harmonics of the 1 kHz square"): amplitude and phase of the 1st, 3rd, 5th … against
  the ideal 1/n of a square, which says which part of the frequency response is off, and so
  which screw. Pure and tested in `probecomp.rs`, next to the corner reading, which stays
  for the one-screw probe.
- [ ] **A probe type in the window:** one trimmer (today's), or several, each with a name the
  user can match to the screw ("low frequency", "mid", "high frequency / head"; the
  manufacturers' names differ, so say what each does on the wave: the flat top, the knee, the
  first edge and its ringing). Steps in order, one screw at a time, as manufacturers
  describe it, each with its own verdict, "better or worse" and a small picture of the
  wave with the ideal drawn over it.
- [ ] **Say when the scope cannot judge it:** the VDS1022 (25 MHz, 100 MS/s) cannot see what the
  high-frequency screws change; the window then offers the low-frequency step only and
  says why, from `Capabilities` (bandwidth and sample rate), not from the scope's name.
- [ ] **The manual's page** (`docs/features/maintenance.md`, "Probe compensation") and its
  picture follow, with a drawing of what each screw does to the edge. A bench test where the
  generator can feed it; the multi-screw part cannot be tried without a fast scope and
  probe, so say so under "Your tests" in TESTPLAN.md.

## The program updating itself — proposed run 104 (from BACKLOG.md; asked for by the user, 2026-12-07)

**Think it through with the user first** (a design to agree, then build). Today
`src/updates.rs` only asks GitHub for the number of the latest release, after the user agreed
at the first start (`app/update_notice.rs`); nothing is downloaded, and CLAUDE.md and the
manual say so. This would change that rule, so it is opt-in.

- [ ] **Design, with options for the user to choose from:** what is fetched (the release
  package for this platform, from the repository's releases only), how it is checked
  (a checksum list, or a signature: the checksums alone only protect against a bad
  download, not against a hacked release), how it is replaced (the binary in place on
  Linux and FreeBSD; macOS app bundle and Windows, where a running program cannot be
  overwritten, need a helper or a restart step; `.deb`, `.rpm` and `.pkg` installs belong to
  the package manager and must not be touched), what happens when it fails halfway (the old
  version stays), whether it only prepares and asks before restarting, and pre-releases
  (0.6.1-style releases only for those who ask).
- [ ] **Off by default, asked at the first start** (the question of `update_notice.rs`
  gets a second step: tell me only, or fetch it too, after each release's notes are shown);
  a setting in Settings, and a command-line way to see what it would do.
- [ ] **Build it and test it** against a local server standing in for GitHub (no real
  release needed); the update check's tests run offline already. The one-line install script
  (`packaging/install.sh`) is the other way of updating: say in the manual when to use which.
- [ ] Update CLAUDE.md's "the program never downloads anything" wherever it says so, the
  manual's installation and settings pages and README.

## Bus statistics — proposed run 105 (from BACKLOG.md; brainstorm score 7)

- [ ] **Frames, errors, frames a second and bus load, over time in the Trend window**, for
  the decoders that have frames (CAN and CAN FD first: bus load from the bits on the wire
  against the rate; then LIN, I2C, SPI, UART, 1-Wire where "frame" and "error" mean
  something). Pure counting in the core from the decoded log (`declog.rs` already reads one
  channel without gaps), a window or a part of the decoding card for the figures, and the
  Trend's own plot (`src/app/trend.rs`) for the history; the figures also by remote control
  and in the report. Decide with the user which decoders, and what counts as an error per
  protocol. A bench case with the generator's CAN, LIN and UART frames, one with a bad CRC.

## Windows crash in Intel's Vulkan driver (`igvk64.dll`) — bug hunting run (reported 2026-12-11)
Two users report OWNOScope not starting on Windows: an access violation (`0xc0000005`) inside
`igvk64.dll` (Intel's own Vulkan driver), on 0.6.0 and 0.6.4, with Intel graphics driver
versions 31.0.101.2140 and .2141 — adjacent releases, pointing at Intel's driver rather than
something of ours. **Both have a workaround: forcing the DX12 backend**
(`WGPU_BACKEND=dx12` before starting `ownoscope.exe`); not yet fixed so it works without that.

Nothing in the code picks a backend today (`src/main.rs:326`, `eframe::NativeOptions::default()`):
whichever adapter eframe/wgpu tries first is what runs, and "Graphics acceleration" in
development.md says that is Vulkan, then OpenGL — DX12 is only used if asked for.

- [x] Add the workaround to troubleshooting.md and the Windows install page now, so affected
      users aren't stuck meanwhile (both have it since 2026-12-19)
- [ ] Ask the two reporters: their GPU model, whether it crashes every single time, and whether
      `WGPU_BACKEND=gl` also avoids it (tells us whether this is Vulkan-specific or any
      non-DX12 backend would do)
- [ ] An access violation is not a Rust panic: our own code cannot catch it and fall back, so
      the backend has to be chosen before the adapter is touched. Find out whether eframe/wgpu
      lets us set that in code (`NativeOptions`'s `wgpu_options.supported_backends`, or similar)
      instead of relying on the user's environment
- [ ] Check Intel's driver release notes / known issues for `igvk64.dll` and this fault at this
      offset, and whether another driver version avoids it
- [ ] Decide the default once the above is known: prefer DX12 on Windows outright, or skip
      Vulkan only for this Intel driver and keep it the default elsewhere

## Signal generator and test-signal applications — proposed runs 91 to 100 (numbered, not discussed yet; from the "OWNOScope" claude.ai Project chat, 2026-12-17)

**Not started, not agreed as runs.** Written up here (rather than BACKLOG.md) because the
user asked for it to go in TODO.md directly, as a logical progression; it still needs
**discussing with the user before any of it starts** (CLAUDE.md). Each has a run number
and, in brackets, its group: G (generator), A (audio test), E (electronics test). Left out on purpose: the broadband/single-capture
transfer function ("clap and capture") — Bode's **From captures** way already does this
(cross-spectrum over input spectrum, with coherence; see docs/features/bode.md), so there
is nothing new to build there.

### What already exists (context for the runs below, not new work)
- Four stimulus sources behind one `Stimulus`/`Source` trait (`crates/core/src/stimulus.rs`,
  `crates/instruments/src/generators.rs`): the test generator (`tools/siggen`, an
  ESP32-WROVER), a Siglent SDG, a JDS6600, and the computer's sound output. Each has its own
  frequency range, level range and unit, and settle time (`Kind::range/level/settle`)
- `crates/core/src/sweep.rs`: a stepped frequency sweep (state machine), `crates/core/src/bode.rs`:
  frequency response from a sweep, from captures (broadband, with coherence) or by hand
- `tools/siggen` already plays far more than plain tones: steady levels, DC (8-bit DAC),
  square/pair/sine, shaped `wave`s (square/sine/flat with noise, mains hum and spikes) with
  `ramp` to glide the size and `float` to let a pin go high-Z, and **patterns**: UART, I2C,
  SPI, classic CAN, LIN, 1-Wire and plain pulses, all with fault-injection options
  (bad parity/stop/checksum/CRC, forced NACK)
- `crates/core/src/sweep.rs` already has a `sync` flag (captures started on the generator's
  own sync, on the multi port) and coarse/exact frequency-accuracy constants per source
  (`EXACT`, `COARSE` in `sweep.rs`; `Kind::range` in `stimulus.rs`) — today these are
  hand-measured numbers in the code, not something the program measures itself (that gap is
  run G6 below)
- Cable fault finding by reflection, TDR is already in BACKLOG.md (score 5); run E1 below is
  that same item, placed in this progression rather than duplicated

### How it fits together (user, 2026-12-17)
- A test or window that needs a signal **chooses its own source and signal settings**: the
  Bode window (always a stepped sweep), the impedance window, the audio window. All use the
  same drivers. Its choice is its own setting, so nothing is set in two places
- The **Signal generator card** (run 87; G3 to G5 add to it, not to a window: user,
  2026-12-17) is the generic one, for setting a source by hand
- **One device, one user:** starting an output in one window stops the one another window
  runs on the same device, with a note saying why

### G — Signal generator (do first; everything below builds on it)

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| 91 (G5, agreed 2026-12-19) | Arbitrary waveforms and patterns in the window: WAV or an OWNO Scope capture played back (SDG, JDS6600, sound output; ESP32: a few hundred samples in RAM, played by the DMA path of run 88), the ESP32's protocol patterns on the Signal generator card and on the sound output (decoder testing only), a replay of a capture or pattern (form still to settle: `--play` or a button) | the backend, `tools/siggen`, the window |
| 92 (G6, done 2026-12-19 on `run-92`, see DONE.md; left: a button and stale flag in the window, amplitude used by the sweep, the trust order if wanted) | Self-calibration of each source against the open scope: measure actual frequency with the frequency counter and store a correction (replaces the hand-measured `EXACT`/`COARSE` constants with a per-unit, per-session measurement), a one-point or swept amplitude check, and — needed before A2 — a measured playback-to-capture latency for the sound output. Flag a calibration as stale after some time or a reconnect. A trust order when more than one source is connected: an external generator outranks the sound output and the ESP32 | `sweep.rs`, `stimulus.rs`, `calibration.rs` (pattern already used for the scope's own zero/gain calibration) |
| 92b (G6b, done 2026-12-19 on `run-92b`, see DONE.md) | What run 92 left: a Calibrate button on the Signal generator card (runs the same procedure as `--calibrate-source`, shows the result line, progress and errors there, one device one user), the calibration's age and stale flag shown on the card and in the Bode window, a reconnect marking it stale, and the measured size used by the sweep. The trust order was dropped (user, 2026-12-19) | `src/app/generator_card.rs`, `src/app/outputs.rs`, `src/cal_source.rs` (move the procedure into the core so that both use it), `bode_window.rs` |
| 93 (G7, remote control done 2026-12-19 on `run-93`, see DONE.md; reverse triggering left) | The generator and a sweep run over the existing remote-control layer, the way acquisition settings already go through `Core::send(Command)`; reverse-direction triggering (the scope's trigger fires the generator) | `src/scpi.rs`, `src/mcp.rs` |
| 94 (G8, done 2026-12-19 on `run-94`, see DONE.md; cut down with the user to tune, span to Bode and a swept peak hold, no gain trace) | Tracking-generator mode: sweep a source in step with the spectrum view instead of Bode's gain/phase view, so a device's response shows directly on the FFT/SA display; click a peak there to tune the generator to it; a fine sweep around one frequency (the generator's side of zoom FFT) | `sweep.rs` (reused state machine), `crates/core/src/spectrum.rs`, `src/app/spectrum_settings.rs` |

#### Waveforms, and the run that brings each

Runs 88 and 89 built the rows marked 88 and 89: what each source has now is in
docs/features/generator.md; the table is kept for the later runs.

| Waveform | Run | ESP32 | Siglent SDG | JDS6600 | Sound output |
| --- | --- | --- | --- | --- | --- |
| Sine | 87 (G2) | has it | yes | yes | yes |
| Square | 87 (G2) | has it | yes | yes | to add |
| Square with duty cycle | 88 (G3) | has it | yes | yes | to add |
| Pulse (width; rise and fall where it has them) | 88 (G3) | width only; edges fixed | yes | width | to add (edges rounded) |
| Triangle | 88 (G3) | `wave` to add | yes | yes | to add |
| Sawtooth / ramp up and down | 88 (G3) | `wave` to add | yes | to check | to add |
| DC / steady level | 88 (G3) | has it | yes | yes | no (AC-coupled) |
| White and pink noise | 88 (G3) | noise on `flat`; pink to add | white | to check | to add |
| Sine or square with added noise, mains hum, spikes | 88 (G3) | has it | to check | no | to add |
| Two outputs: phase or delay between them | 88 (G3) | has it (`pair`, sine 0/180) | yes | yes | to add |
| Floating output (as a probe pulled off) | 88 (G3) | has it | no | no | no |
| Gliding level (`ramp` command) | 88 (G3) | has it | no | no | to add |
| AM, FM, FSK, PSK, ASK | 89 (G4) | to add | yes | to check | to add |
| Burst / gate, single edge | 89 (G4) | pattern `pulse` | yes | yes | to add |
| Arbitrary (WAV, capture) | 91 (G5) | to add, small and slow | yes | yes | yes |
| UART, I2C, SPI, CAN, LIN, 1-Wire, pulse trains, with faults | 91 (G5) | has it | no | no | to add, decoder testing only |
| PRBS7/15/23 | 100 (E3) | to add | yes | no | to add |
| Exponential sine sweep | 95 (A2) | no | no | no | to add |
| Multitone / IMD pairs, noise of a chosen crest factor | 96 (A3) | to add (`wave`) | through arbitrary | through arbitrary | to add |

**Sound output** (user, 2026-12-17: everything it can possibly do; built in run 88). It gets every row
but DC (it is AC-coupled) and a floating output (it cannot let go of the line). It swings
around 0 V by a volt or so and passes about 20 Hz to 20 kHz at 48,000 samples a second, so
digital patterns are for testing the decoders, not for talking to a device: the idle
level drifts back to 0 V (threshold below 0 V), a real receiver needs a comparator, and some
outputs invert. Two channels: I2C, SPI (clock and data, no chip select) and quadrature fit;
UART at 9600 baud is 5 samples a bit, about the top. None of this is tried.

### A — Audio/acoustic test applications (A2 and A3 need G6)

One window, "Audio tests" (user, 2026-12-19), with a tab per test: Impedance (A1, needs a resistor
jig), then Sweep (A2) and Multitone (A3) as tabs of the same window, each tab with its own signal
settings; source, channel pair and status are shared.

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| 95 (A1, done 2026-12-19 on `run-95`, see DONE.md; remote control included, nothing measured yet) | The "Audio tests" window (tabs; runs 96 and 97 add tabs) and its Impedance tab, Thiele-Small / impedance: sweep (or step) frequency through a reference-resistor jig, computing complex impedance magnitude and phase from the same two-channel capture math Bode already uses, then curve-fitting the result to Fs, Qms, Qes, Qts, Vas and Re | new `crates/core/src/ts_params.rs` or similar, alongside `bode.rs`/`sweep.rs`; new window under `src/app/` |
| 96 (A2, done 2026-12-19 on `run-96`, see DONE.md) | Audio window with exponential sine sweep (ESS / Farina method): a logarithmically swept tone played once, deconvolved against its own inverse filter to recover the impulse response with the harmonic-distortion orders separated out. Needs waveform playback on the sound output (brought by G5) | new window under `src/app/`; `stimulus.rs`; reuses the FFT engine (`spectrum.rs`), analysis likely alongside `bode.rs` |
| 97 (A3, done 2026-12-19 on `run-97`, see DONE.md; left: the generator in the Multitone tab through a whole run on the scope) | In the audio window, multitone/IMD test signals (e.g. the standard SMPTE/DIN pairs) and noise with a chosen crest factor (peak-to-RMS, rather than just white/pink), on the sound output and the ESP32 `wave` | A2's window and playback, `tools/siggen` `wave` command |

### E — General electronics test applications

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| 98 (E1) | Cable fault finding by reflection (TDR): a fast edge, captured and read as a reflection — already in BACKLOG.md at score 5. Needs G4's single edge. Caveat worth keeping in the write-up: the ESP32's GPIO edge rate is far slower than real TDR gear, so this is a slow-cable/"grossly wrong or not" check, not a replacement for one | the backend, `tools/siggen` |
| 99 (E2) | Curve tracer: a slow, precise DC ramp (the `ramp`/`dc` commands already exist) through a current-sense resistor, plotted as V against I in the scope's existing XY mode — a diode/transistor characteristic-curve tracer, with a new viewport only if XY mode alone isn't enough to read it comfortably | `tools/siggen` (`ramp`/`dc`), XY mode |
| 100 (E3) | Needs G5. A PRBS7/15/23 command in `tools/siggen` (today's patterns are protocol frames, not a pseudo-random bit sequence), used with the jitter and eye-diagram windows: a known, repeatable digital stimulus makes an eye diagram mean something | `tools/siggen/lib/siggen`, `src/player.cpp` (`pio test -e native` and `--bench` need new cases); `crates/core/src/eye.rs`, `jitter.rs` |

### Logical order
G5 → G6, then G7, G8, A and E independently of each other (A2 before
A3). A1 and E2 need no more than G3, which is done. Not sequenced further than that; the user picks what moves into a real, numbered run, same as
everything in BACKLOG.md.
