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

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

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

## Signal generator and test-signal applications — proposed runs (not discussed or numbered yet; from the "OWNOScope" claude.ai Project chat, 2026-12-17)

**Not started, not agreed as runs.** Written up here (rather than BACKLOG.md) because the
user asked for it to go in TODO.md directly, as a logical progression; it still needs
**discussing with the user before any of it starts** (CLAUDE.md), and real run numbers
once picked. Labelled G1, G2… (generator), A1… (audio test), E1… (electronics test) so as
not to clash with the numbered runs above. Left out on purpose: the broadband/single-capture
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
  run G3 below)
- Cable fault finding by reflection, TDR is already in BACKLOG.md (score 5); run E1 below is
  that same item, placed in this progression rather than duplicated

### G — Signal generator subsystem (do first; everything below builds on it)

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| G1 | Generic engine features: burst/gate output, a list/step-sequence mode (discrete frequency+level+dwell points, independent of a sweep's math), save/recall of a generator setup as a named preset | `stimulus.rs`, `sweep.rs`; a new `Step`-like mode alongside the existing stepped sweep |
| G2 | New `tools/siggen` capabilities: a standard PRBS7/15/23 pattern command (today's patterns are protocol frames, not a pseudo-random bit sequence), a pulse command with separate rise/fall settings where the hardware allows it, a standalone mode that replays a stored pattern without the host connected | `tools/siggen/lib/siggen`, `src/player.cpp`; `pio test -e native` and `--bench` need new cases |
| G3 | Self-calibration of each source against the open scope: measure actual frequency with the frequency counter and store a correction (replaces the hand-measured `EXACT`/`COARSE` constants with a per-unit, per-session measurement), a one-point or swept amplitude check, and — needed before G/A's impulse-response work — a measured playback-to-capture latency for the sound output. Flag a calibration as stale after some time or a reconnect | `sweep.rs`, `stimulus.rs`, `calibration.rs` (pattern already used for the scope's own zero/gain calibration) |
| G4 | Expose the chosen generator and a sweep/list run over the existing remote-control layer, the way acquisition settings already go through `Core::send(Command)` | `src/scpi.rs`, `src/mcp.rs` |
| G5 | Tracking-generator mode: sweep the chosen generator in step with the spectrum view instead of Bode's gain/phase view, so a device's response shows directly on the FFT/SA display | `sweep.rs` (reused state machine), `crates/core/src/spectrum.rs`, `src/app/spectrum_settings.rs` |

### A — Audio/acoustic test applications (need G1–G3 first)

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| A1 | A Thiele-Small / impedance viewport, sibling to the Bode window: sweep (or step) frequency through a reference-resistor jig, computing complex impedance magnitude and phase from the same two-channel capture math Bode already uses, then curve-fitting the result to Fs, Qms, Qes, Qts, Vas and Re. The Bode and this new window should both let the user pick which configured generator drives them (a dropdown), rather than each owning its own generator setup | new `crates/core/src/ts_params.rs` or similar, alongside `bode.rs`/`sweep.rs`; new window under `src/app/` |
| A2 | Exponential sine sweep (ESS / Farina method) stimulus and deconvolution: a logarithmically-swept tone played once, deconvolved against its own inverse filter to recover the impulse response with the harmonic-distortion orders separated out — a strictly more capable alternative to a plain swept-sine Bode run for this kind of measurement | reuses the FFT engine (`spectrum.rs`); a new sweep/analysis variant, likely alongside `bode.rs` |
| A3 | Multitone/IMD test signals (two or more simultaneous tones, e.g. the standard SMPTE/DIN pairs) and crest-factor-controlled noise (specify peak-to-RMS rather than just white/pink), as new wave types on the sound-output and ESP32 `wave` stimulus | `stimulus.rs` (sound output), `tools/siggen` `wave` command |

### E — General electronics test applications (also need G1–G3)

| Run | Adds | Builds on / touches |
| --- | --- | --- |
| E1 | Cable fault finding by reflection (TDR): a fast edge from the chosen generator, captured and read as a reflection — already in BACKLOG.md at score 5; flagged here as needing G1 (single-edge/burst output) first. Caveat worth keeping in the write-up: the ESP32's GPIO edge rate is far slower than real TDR gear, so this is a slow-cable/"grossly wrong or not" check, not a replacement for one |
| E2 | Curve tracer: a slow, precise DC ramp (the `ramp`/`dc` commands already exist) through a current-sense resistor, plotted as V against I in the scope's existing XY mode — a diode/transistor characteristic-curve tracer, with a new viewport only if XY mode alone isn't enough to read it comfortably | `tools/siggen` (`ramp`/`dc`), XY mode (`src/app/screen.rs` or wherever XY is drawn) |
| E3 | Tie G2's PRBS pattern into the jitter and eye-diagram work already flagged as buildable from repeated captures (CLAUDE.md/ARCHITECTURE notes on `jitter.rs`/`eye.rs`): a known, repeatable digital stimulus makes an eye diagram mean something, rather than whatever a real DUT happens to be doing | `crates/core/src/eye.rs`, `crates/core/src/jitter.rs`; depends on G2's PRBS command |

### Logical order
G1 → G2 → G3 (the generator subsystem itself, roughly in that order since G3's calibration
wants G1/G2's new modes to calibrate) → G4/G5 (remote control and tracking-generator are
independent of each other and of A/E) → A1–A3 and E1–E3 (independent of each other, each
only needing G1–G3). Not sequenced further than that; the user picks what moves into a real,
numbered run, same as everything in BACKLOG.md.
