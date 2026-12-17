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
  Next: **run 90b** (one
  behaviour for the scope graph, below; discussed and agreed), then run 91 (G5), to be discussed.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## Run 90b: one behaviour for the scope graph (user, 2026-12-17) — the next run
Discussed and agreed, plan included: "do the next run" means this one, and it needs no new
discussion. The user, after trying run 90: panning does not work on a scrollback capture, and
"the scope graph is the scope graph": running capture, single captures and scrollback captures
must behave identically, the mouse and the wheel too.

**The rule:** the graph is a window on a signal; the mouse moves that window the same way
whatever it shows, as far as there is signal on either side.

| On the scope graph | Always does |
| --- | --- |
| Wheel | Changes time/div |
| Shift + wheel, or right drag | Moves along the signal, as far as there is signal |
| Ctrl + wheel, or dragging the top marker | Moves the trigger point on the screen, with the signal |
| Left drag over an area | Zooms into it |
| Drag a level or channel marker, or a cursor | Moves it |
| Double-click | Puts a moved view back, otherwise zooms out one step |

A setting still only affects what it can: the trigger level changes what is captured next, not
a capture already taken.

**Found** (reproduced on the demo signal):
- A scrollback capture pans only after switching to a faster time/div: at slow timebases it
  holds about one screen (5100 samples) at its own.
- A place between captures (a "stretch", `Timeline::view`) is cut to exactly one screen
  (`show_scrolled`, `src/app/timeline_bar.rs`), so it never pans, zoomed in or not. The
  timeline holds more on both sides.
- Suspected from the code, not tried: on a stretch, Ctrl + wheel moves the trigger marker but
  not the signal (`frame_of` puts `t0` by the screen's own `hpos`).

**Choices** (the user, both as recommended):
- Between separate captures: the view stops at a capture's end, and dragging further jumps to
  the next one. No blank gap at true time.
- The scrollbar under the graph covers the unbroken signal around the view: one capture, or a
  whole continuous recording. The strip still covers everything kept.

Branch `graph-view`, a commit per step. **Do not merge into `main` until the user has tried it.**
- [ ] A test that runs every row of the table on a running capture, a single or stopped one, a
      scrollback capture, a recorded stretch and an opened file: its failures show what differs
- [ ] The timeline says what was recorded before and after what is on screen: the continuous
      recording, or the neighbouring capture
- [ ] One way to move (`src/app/pan.rs`) for right drag, Shift + wheel and the scrollbar: within
      what is on screen, then on into the scrollback. From a running scope the display stops
      updating, and the strip's marker follows. With the scrollback switched off, or an opened
      file, only within that capture
- [ ] Ctrl + wheel and the top marker move trigger point and signal together everywhere
- [ ] Double-click goes back to the capture or place the dragging started from, live again if
      that is where it was; Home and Run go to live, as now
- [ ] Manual, `docs/about.md`, TESTPLAN.md; try on the VDS1022 if it is plugged in

## Windows crash in Intel's Vulkan driver (`igvk64.dll`) — bug hunting run (reported 2026-12-11)
Two users report OWNOScope not starting on Windows: an access violation (`0xc0000005`) inside
`igvk64.dll` (Intel's own Vulkan driver), on 0.6.0 and 0.6.4, with Intel graphics driver
versions 31.0.101.2140 and .2141 — adjacent releases, pointing at Intel's driver rather than
something of ours. **Both have a workaround: forcing the DX12 backend**
(`WGPU_BACKEND=dx12` before starting `ownoscope.exe`); not yet fixed so it works without that.

Nothing in the code picks a backend today (`src/main.rs:326`, `eframe::NativeOptions::default()`):
whichever adapter eframe/wgpu tries first is what runs, and "Graphics acceleration" in
development.md says that is Vulkan, then OpenGL — DX12 is only used if asked for.

- [ ] Add the workaround to troubleshooting.md and the Windows install page now, so affected
      users aren't stuck meanwhile (troubleshooting.md has it; the install page does not)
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
| 91 (G5) | Arbitrary waveforms and digital patterns: WAV or an OWNO Scope capture played back, the test generator's protocol patterns in the window and on the sound output, its standalone replay | the backend, `tools/siggen`, the window |
| 92 (G6) | Self-calibration of each source against the open scope: measure actual frequency with the frequency counter and store a correction (replaces the hand-measured `EXACT`/`COARSE` constants with a per-unit, per-session measurement), a one-point or swept amplitude check, and — needed before A2 — a measured playback-to-capture latency for the sound output. Flag a calibration as stale after some time or a reconnect. A trust order when more than one source is connected: an external generator outranks the sound output and the ESP32 | `sweep.rs`, `stimulus.rs`, `calibration.rs` (pattern already used for the scope's own zero/gain calibration) |
| 93 (G7) | The generator and a sweep run over the existing remote-control layer, the way acquisition settings already go through `Core::send(Command)`; reverse-direction triggering (the scope's trigger fires the generator) | `src/scpi.rs`, `src/mcp.rs` |
| 94 (G8) | Tracking-generator mode: sweep a source in step with the spectrum view instead of Bode's gain/phase view, so a device's response shows directly on the FFT/SA display; click a peak there to tune the generator to it; a fine sweep around one frequency (the generator's side of zoom FFT) | `sweep.rs` (reused state machine), `crates/core/src/spectrum.rs`, `src/app/spectrum_settings.rs` |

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
| Quadrature, PS/2, Wiegand, infrared, magnetic stripe (for the decoders) | 91 (G5) | to add | through arbitrary | through arbitrary | to add, decoder testing only |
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

Two windows, each with its own source and signal settings: impedance (A1, needs a resistor
jig) and audio measurements (A2, A3).

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| 95 (A1) | Thiele-Small / impedance window: sweep (or step) frequency through a reference-resistor jig, computing complex impedance magnitude and phase from the same two-channel capture math Bode already uses, then curve-fitting the result to Fs, Qms, Qes, Qts, Vas and Re | new `crates/core/src/ts_params.rs` or similar, alongside `bode.rs`/`sweep.rs`; new window under `src/app/` |
| 96 (A2) | Audio window with exponential sine sweep (ESS / Farina method): a logarithmically swept tone played once, deconvolved against its own inverse filter to recover the impulse response with the harmonic-distortion orders separated out. Needs waveform playback on the sound output (brought by G5) | new window under `src/app/`; `stimulus.rs`; reuses the FFT engine (`spectrum.rs`), analysis likely alongside `bode.rs` |
| 97 (A3) | In the audio window, multitone/IMD test signals (e.g. the standard SMPTE/DIN pairs) and noise with a chosen crest factor (peak-to-RMS, rather than just white/pink), on the sound output and the ESP32 `wave` | A2's window and playback, `tools/siggen` `wave` command |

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
