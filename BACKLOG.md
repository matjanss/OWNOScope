# OWNO Scope — backlog

What is not in a run yet. [TODO.md](TODO.md) holds the runs to do now; finished work is in
[DONE.md](DONE.md). A new wish or bug goes here, under the heading that fits it; the user
picks what moves into a run. Items are ordered by priority inside each section (highest
first). Tags: **SW** = software only · **HW** = needs a scope or protocol survey first.
"Brainstorm, score n" = usefulness 0 to 10 in the artifact "OWNOScope — feature brainstorm
backlog" (https://claude.ai/artifact/9DdFti44SAWuu2jjBNN6Dk, imported 2026-12-04).

1. [Measurement and analysis](#1-measurement-and-analysis)
2. [Decoders and logs](#2-decoders-and-logs)
3. [Performance and deep records](#3-performance-and-deep-records)
4. [More than two channels](#4-more-than-two-channels)
5. [Other scopes and instruments](#5-other-scopes-and-instruments)
6. [Platforms, packaging and release](#6-platforms-packaging-and-release)
7. [Known problems and loose ends](#7-known-problems-and-loose-ends)
8. [Not going to build](#8-not-going-to-build)

## 1. Measurement and analysis

- [ ] **SW, high priority: equivalent-time folding.** Idea; discuss first. From the review
      of dekajoule's OOS (2026-12-07; read for ideas only, GPL, nothing copied; see its
      `dsp/src/bandwidth.rs`). Reconstruct a repetitive signal at a far finer effective
      time step than the sample rate: find the true period (FFT peak over a long stretch,
      refined by the phase drift between sine fits on two halves of the record), then sort
      every sample by phase `t mod period` into many bins. Sample rate and period are never
      exactly commensurate, so successive cycles land at different phases and the bins
      fill in a picture finer than one sample. It also undoes aliasing of a periodic
      signal above Nyquist, given a rough frequency hint.
      - Needs no sub-sample hardware retrigger, so it does not contradict the fact in
        CLAUDE.md that the scope's trigger has no time finer than a sample: it folds
        samples from many captures of the same signal, the same "accumulate across
        captures" shape persistence uses.
      - High because it reopens a conclusion CLAUDE.md states as settled, and gives real
        headroom on rise time, overshoot and ringing of fast repetitive edges.
- [ ] Score a capture against saved reference traces: rise time, overshoot, ringing,
      spectrum (brainstorm, score 6)
- [ ] Timing limits from a small spec file (rise, fall, setup, hold), pass or fail on the
      readings (brainstorm, score 7)
  - [ ] Setup and hold check between clock and data (brainstorm, score 6): 10 ns a sample
        at best; builds on Delay A→B; needed for the limits above
- [ ] Mains brownout logging: gapless log and a capture on a sag, to compare with outside
      events (brainstorm, score 6)
- [ ] Stitch captures of a repeating event into a timeline of more than two rails
      (brainstorm, score 6): one channel has to stay on the trigger signal, so one new
      rail a pass
- [ ] Cable fault finding by reflection, TDR (brainstorm, score 5): 10 ns a sample is
      about 1 m of cable
- [ ] A short written account of a capture in the report (brainstorm, score 5)
- [ ] Power analysis: volts and amps are looked for on CH1 and CH2 only
      (`src/app/power_window.rs`); with four channels the two need choosing, ask the user
      how (user, 2026-12-16: unimportant now)
- [ ] Power-measurement limits and operating points (idea, discuss first; **low
      priority**; from the review of OOS, 2026-12-07). `crates/core/src/power.rs` has
      ripple, mains harmonics, real and apparent power. OOS's `dsp/src/power.rs` also
      checks current harmonics against IEC 61000-3-2 class A, and adds switching loss,
      inrush detection, efficiency, safe operating area and a PWM duty trend. Aimed at
      power electronics and motor drives, which has not been this project's focus: only
      if that becomes a real use

## 2. Decoders and logs

- [ ] Device and register-map profiles: an editable file gives I2C/SPI registers names
      and scaling ("humidity: 47.2 %") (brainstorm, score 8)
- [ ] Show a timestamped firmware or serial log along the capture timeline, using
      `crates/core/src/timeline.rs` (brainstorm, score 8). To discuss: how the two clocks
      are matched
- [ ] SWD decoder (SWDIO and SWCLK; brainstorm, score 6; parked by the user 2026-12-04):
      the largest of the 2-wire decoders; fast clocks leave little of the 5K record

## 3. Performance and deep records

- [ ] **SW, priority raised: persistence raster fill.** `Raster::count()` in
      `crates/core/src/persistence.rs` walks every row a span covers to add or remove a hit
      (`for row in s.low..=s.high`): up to 400 writes for one column of one capture with a
      steep edge. OOS's renderer (`dsp/src/columns/fold.rs`) uses a difference array:
      write `+weight` at a span's top row and `-weight` just past its bottom, batch many
      captures, then one cumulative-sum sweep per column. Worth adopting for
      `count`/`expire` if persistence or colour grading shows a real cost at high capture
      rates or deep records; a clean, self-contained change. Run 63, no scope: 0.5 ms at
      worst for one capture of one channel on made-up sines; **not tried with a real
      scope** (user, 2026-12-08: keep it)
- [ ] **SW, priority raised: trigger refinement window** (deep memory, run 63). Check
      whether the refinement searches a narrow window around the hardware trigger point
      first, before the whole record (as OOS's `codes::refine_lane` does); a full-record
      edge search scales with record length and capture rate. `make_frame` without filters
      is 52 ms at 10M samples, most of it the timing test's copy. Not tried with a real
      scope
- [ ] **Deep records on the SDS1104X-E**, beyond 70K (was run 85; user, 2026-12-16: not
      needed for what the program does; 70K is in run 84; the survey called 700K and
      deeper "experimental, issues likely", and nothing draws more than about 5000
      points):
  - Keep the codes on `Frame` and convert to volts where needed, **for memory**, not
    speed (the conversion is 48 ms of a 10M capture; run 63). Today `values()`
    (`crates/core/src/acquisition/engine.rs`) turns the whole record into
    `Frame.ch: [Option<Vec<f32>>; 2]`: 80 MB for two channels of 10M against 40 MB of
    codes, for every capture kept. `Samples { raw: Vec<i16>, volts_per_step,
    volts_at_zero }` (`crates/instruments/src/scope.rs`) is already generic: keep it and
    the scale on `Frame`, with a `Frame::volts_in(c, range)` for those that need volts.
    Touches every consumer: a run of its own. With it, if records reach several million
    points: reuse buffers from a small pool (a fresh 10M conversion is 48 ms, 9 ms into a
    reused buffer). Ideas read in scopehal's `AcceleratorBuffer` and `WaveformPool` and in
    OOS's `codes.rs`/`columns.rs`
  - Move `analyze` out of the window's thread (`OscApp::analyze`, `src/app/mod.rs`) once
    records are long enough to matter: after run 64 it takes 0.2 ms at 5,000 samples,
    40 ms at 1M and 0.4 s at 10M
- [ ] Rigol DS1000Z deep records: only after `:STOP`, in `:WAVeform:MODE RAW`; up to
      1,000,000 bytes a transfer. `:WAVeform:STARt` out of range hangs firmware SP3 until
      it is switched off: send `STARt 1` first, then `STOP`, then the new `STARt`

## 4. More than two channels

CH3 and CH4 on real scopes: nothing tried (see CLAUDE.md).

- [ ] Alternate trigger on any two channels (`Settings::alternating`): only the VDS1022
      has alternate trigger, with its two channels, so this waits for a scope with four
      that has it (from run 86, user, 2026-12-16)
- [ ] Power analysis channel choice: see section 1

## 5. Other scopes and instruments

Parked (user, 2026-12-13): nothing here is started before runs 80 to 84 are done. The
facts that matter from earlier work are in docs/hardware-facts.md ("What the Siglent logs
showed", "What the Rigol log shows") and the testers' reports in
[tests/data/scopes](tests/data/scopes/README.md) (Siglent SDS1104X-E, SDS2504X Plus,
SDS814X HD, Rigol DS1104Z, Hameg HMO3054); the rest is in git's history.

- [ ] Further makes: each needs a survey of its own, like run 80, with an owner. Rigol
      DS1000Z and Hameg HMO first (no support since run 81); Keysight / Agilent,
      Tektronix, Rohde & Schwarz, LeCroy only with a report from an owner. Each with
      recorded answers as tests, its auto set quirks, a development release for its owner
      and a line in `docs/about.md` saying who tried what
- [ ] Ask the owners to try the new driver's release with its log on (the Hameg's owner
      especially: no capture of one is known)
- [ ] Samples of more than 8 bits (SDS HD and X Plus, Rigol DHO): the core takes 16 bits
      since runs 106 to 108; what is left is the drivers. The SDS1104X-E `WIDTH WORD`
      needs a survey on the real scope (FINDINGS.md has nothing on it; the fake is no
      evidence). 24 bits dropped (user, 2026-12-20)
- [ ] Finding and opening instruments: the raw ports other than 5025 (5555, 4000, 3000),
      and what to do when a scope announces nothing (an address typed in, as now)
- [ ] A `visa` transport that loads an installed VISA library, for instruments that keep
      their vendor's USBTMC driver on Windows (run 55); needs a licence check and a
      machine with VISA
- [ ] The OWNO Scope server reports its capabilities, so that another scope can sit behind
      it (`crates/instruments/src/owno_scpi.rs` assumes the VDS1022's)
- [ ] `--scpi-survey` / "Survey my scope" button (idea, discuss first; from a discussion
      2026-12-13). Not a general dialect discovery tool: existence of a command is not its
      meaning, and a wrong guess at a waveform's binary layout is a silently wrong
      voltage, worse than no support (scope-control-ecosystem-survey.md found no
      maintained project that solves this the other way; every one hand-writes a dialect
      adapter per family). Scoped down to filling in `Capabilities`
      (`crates/instruments/src/scope/capabilities.rs`) for a model whose family driver
      already exists:
  - `channels` (which channel queries answer), `record`/`on_screen` (run 80's level 1,
    `MSIZ?`/`SANU?`), `volts_per_div`/`offset_limit`/`time_per_div`/`sample_rates` (set,
    read back, see where it clamps), and the boolean flags (`peak_detect`, `roll`,
    `streaming`, `counter`, `calibration`, `multi_port`) by sending the family's own query
    and reading the error queue rather than guessing
  - Only sends the family's query-only, idempotent commands (a flag on each row of
    `table.py`'s pattern would say so), reusing `survey.py`'s stall and never-repeat rules
  - An unrecognized `*IDN?` still needs a human and the manual; an ambiguous probe falls
    back to the family default rather than blocking the save
  - Produces a small per-model profile file a user can save and share
  - Depends on at least one real family driver existing: not before runs 80 to 84 land

## 6. Platforms, packaging and release

- [ ] Verify USB access on Windows with WinUSB (builds in CI, never run)
- [ ] Signing and notarizing for macOS
- [ ] Try the ARM Linux package on a Raspberry Pi 4 or 5 with 64-bit Raspberry Pi OS
      (Bookworm or newer); the user is to try it (what to try: "Your tests" in
      TESTPLAN.md). If it has to be built there, 2 GB or less may need swap
- [ ] FreeBSD on a real desktop: nobody is known to use it (asked 2026-12-01, not
      answered); claim only what was tried. Keeping the computer awake works only under
      GNOME (the screen also through `xset`); the generator's port is not searched for
      there (`--port /dev/cuaU0`)
- [ ] eframe's `glow` renderer as a fallback where `wgpu` finds nothing: a Pi 3 without
      Mesa's Vulkan drivers does not start (`docs/development.md`, "Graphics
      acceleration"). Only once someone has such a Pi
- [ ] A window smaller than 900×560, for an 800×480 touch screen on a Pi (separate item if
      wanted)

## 7. Known problems and loose ends

- [ ] **Auto mode with the trigger level beyond the signal** showed no trace on a live
      VDS1022 (level 4 V on a 3.3 V signal); with nothing on the input it free-runs as
      documented. Not looked into
- [ ] `--capture --autoset` on the SDS1104X-E stops at 100 ns/div (run 83)
- [ ] The late empty waveform answer has no test on the fake
- [ ] Reverse-direction triggering: the scope's trigger fires the generator (left from
      run 93)
- [ ] The generator's Multitone tab through a whole run on the scope (left from run 97)

## 8. Not going to build

- Writing calibration data to the scope (blocked 2026-11-30, §14 of the spec; reading it
  from flash works): calibration is applied on the fly from the files in the user folder,
  so nothing needs writing, and it would be the only thing that writes the scope's flash,
  where a mistake could spoil the factory values. Only if the user says there is a valid
  reason
- Writing CAP or OWON's other formats (decided 2026-12-02): their files are read, but
  there is no backward compatibility with OWON's software
- AppImage and Flatpak packages (decided 2026-12-03): an AppImage installs no menu entry
  or USB rule, a Flatpak cannot install the rule and its sandbox makes USB access awkward
- Because the hardware cannot: segmented memory without dead time (the history is the
  software stand-in), delayed or dual timebase, digital (logic analyzer) channels, a
  frequency counter on the trigger comparator, LAN or web control on the device itself,
  true power analysis without a current probe, eye diagrams or analysis beyond the 25 MHz
  analog bandwidth
