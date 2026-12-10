# OWNO Scope — to-do list

Open work only: finished runs and items are in [DONE.md](DONE.md), what is still to be
tried on the bench is in [TESTPLAN.md](TESTPLAN.md). Each item is listed once, and says
in its text where it came from. A new wish or bug goes into the Backlog, in the place its
priority gives it.

No run waits for anyone (decided 2026-11-30). What needs hands or eyes (rewiring,
disconnected inputs, a meter, looking at a screen) is built and tried as far as it
goes with the wiring as it is, then written under "Your tests" in TESTPLAN.md, saying
what is still unverified. Such an item is ticked off, with that note.

## Next up
Runs 43 to 66 are done (the layered rebuild of [ARCHITECTURE.md](ARCHITECTURE.md) up to
phase 6, then auto ranging, long records, auto-identify, the jitter breakdown, the
decoded log and the trigger hunt). Phase 7 of the architecture (more channels, lists
from the device, wider samples) waits for a second scope. Before it (user, 2026-12-10):
a few runs with additional functionality and probably many with smaller bug fixes, taken
from the Backlog.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## Backlog
Not in a run; the user picks from here (2026-12-04). Highest priority first, as agreed
so far. Tags: **SW** = software only · **USB** = needs protocol work first.

- [ ] **Bug: check the AC / DC / GND coupling behaviour, "something weird is going on"**
      (reported by the user, 2026-12-10; no details yet). Ask the user what they saw
      before digging (which scope, range, signal, coupling, what was expected). Start
      from: the coupling bits in the channel word (`owon_vds.rs`: AC 0, DC 1, GND 2),
      the zero values and calibration per coupling, how the program shows GND (zero
      line, offset, readings), auto ranging and auto set with GND or AC, and the trigger
      on AC. On the scope with the generator: a `dc <ch> <volts>` level and a `wave`
      with an offset in each coupling, comparing readings and trace; add a bench case
      once the fault is found
- [ ] **Equivalent-time folding** (idea, not placed in a run; discuss first;
      **high priority**; from the review of dekajoule's OOS, 2026-12-07, read for ideas
      only: GPL, nothing copied; its `dsp/src/bandwidth.rs`). Reconstruct a repetitive
      signal at a far finer effective time step than the real sample rate, in software:
      find the signal's true period (FFT peak over a long stretch, refined by the phase
      drift between sine fits on two halves of the record), then sort every sample by its
      phase `t mod period` into many bins. Because the sample rate and the period are
      never exactly commensurate, successive cycles land at different phases and the
      bins fill in a picture finer than one sample; it also undoes aliasing of a
      periodic signal above Nyquist, given a rough frequency hint. Needs no hardware
      retrigger at a sub-sample delay, so it does not contradict the fact in CLAUDE.md
      that the scope's own trigger has no time finer than a sample: it would fold samples
      from many successive captures of the same periodic signal, the same "accumulate
      across captures" shape persistence uses. Marked high because it reopens a
      conclusion CLAUDE.md states as settled, and gives real headroom on rise time,
      overshoot and ringing of repetitive fast edges past what one 100 MS/s capture shows
- [ ] SW, **priority raised**: the persistence raster's fill. `Raster::count()` in
      `crates/core/src/persistence.rs` walks every row a span covers to add or remove a
      hit (`for row in s.low..=s.high`): up to 400 writes for one column of one capture
      with a steep edge. OOS's renderer (`dsp/src/columns/fold.rs`) uses a
      difference-array instead: write `+weight` at a span's top row and `-weight` just
      past its bottom, batch many captures, then one cumulative-sum sweep per column.
      Worth adopting for `count`/`expire` if persistence or colour grading shows a real
      cost at high capture rates or deep records; a clean, self-contained change. Run 63,
      without a scope: 0.5 ms at worst for one capture of one channel on made-up sines;
      **not tried with a real scope** (user, 2026-12-08: keep it)
- [ ] SW, **priority raised** (deep memory, run 63): check whether the trigger
      refinement searches a narrow window around the hardware trigger point first before
      the whole record (as OOS's `codes::refine_lane` does); a full-record edge search
      scales with record length and capture rate. `make_frame` without filters is 52 ms
      at 10M samples, most of it the timing test's copy. Not tried with a real scope
- [ ] Deep memory, for the second scope (run 63, 2026-12-07; the second scope will
      show how deep records really are): keep the codes on `Frame` and convert to volts
      where needed, **for memory**, not speed (the conversion is 48 ms of a 10M capture).
      Today `values()` (`crates/core/src/acquisition/engine.rs`) turns the whole record
      into `Frame.ch: [Option<Vec<f32>>; 2]`: 80 MB for two channels of 10M against 40 MB
      of codes, for every capture kept. `Samples { raw: Vec<i16>, volts_per_step,
      volts_at_zero }` (`crates/instruments/src/scope.rs`) is already generic: keep it and
      the scale on `Frame`, with a `Frame::volts_in(c, range)` for those that need volts.
      Touches every consumer: a run of its own. With it, if records reach several million
      points: buffers used again from a small pool (a fresh 10M conversion is 48 ms, 9 ms
      into a reused buffer). Ideas read in scopehal's `AcceleratorBuffer` and
      `WaveformPool` and in OOS's `codes.rs`/`columns.rs`
- [ ] Deep memory, for the second scope (user, 2026-12-08: wait for it): move `analyze`
      out of the window's thread (`OscApp::analyze`, `src/app/mod.rs`) if records are
      long enough to matter: after run 64 it takes 0.2 ms at 5,000 samples, 40 ms at 1M
      and 0.4 s at 10M
- [ ] **The second scope: Siglent SDS1204X-E** (named by the user, 2026-12-07; reversed
      the earlier decision of 2026-12-01 not to support other makes; waits until it is
      plugged in). 4 channels, 200 MHz, 8 bits, LAN and USB (USBTMC). Needs its exact
      `*IDN?` answer and Siglent's programming guide for its firmware (the driver is
      written from that guide and recorded answers, nothing from other projects). Steps:
      1. First contact: `--list-devices --network`, `--scpi-query <ip> "*IDN?"`, or
         USBTMC (the kernel's `usbtmc` driver detached): the first real test of the SCPI
         client, VXI-11/HiSLIP, the LAN search and USBTMC; expect fixes
      2. Driver (`crates/instruments`, like `mock_scpi.rs`): claims it by `*IDN?`; its
         capabilities; settings to its commands (`C1:VDIV`, `TDIV`, trigger); Run, Stop,
         Single, Force; reading a screen's worth of points (not the whole deep memory) as
         a binary block, scaled from V/div and offset; tests on recorded answers
      3. A first working version within today's limits: CH1 and CH2, the fixed lists
         mapped to the nearest of its 1-2-5 steps
      4. Phase 7 as this scope needs it: four channels (settings, frames, core,
         inspector, readings, colours, math, decoders, exports, SCPI server, MCP);
         controls greyed by capability (no gapless streaming, multi port, calibration or
         firmware); a capture rate of a few a second over LAN; its own auto set or ours
         with its lists
      5. Bench cases with the test generator on its inputs; facts in CLAUDE.md, the
         manual; a small table of channels × memory depth → waveforms a second measured
         on the real instrument (a habit from scopehal's driver docs)
- [ ] USB (well, LAN): **a SCPI client against our own server with a real VDS1022i**
      (idea, not placed in a run; discuss first; from a chat with the user, 2026-12-10).
      The SCPI client has only been tried against our own server with the mock scope
      behind it (runs 56 and 57), never a real instrument. Write a small driver, the same
      shape as `mock_scpi.rs`, that claims an OWNOScope SCPI server by its `*IDN?`
      (replies starting `"OWNO,Scope VDS1022,..."`, `src/scpi.rs`) and maps its dialect
      (`:CHANnel:SCALe`/`COUPling`, `:TRIGger:LEVel`/`SLOPe`/`MODE`/`TYPE`,
      `:ACQuire:MODE`/`AVERage`, `:WAVeform:PREamble?`/`DATA?`, `RUN`/`STOP`) onto `Setup`
      and the `Scope` trait. Then machine A runs OWNOScope with a real VDS1022i in SCPI
      server mode (`--scpi`), machine B runs OWNOScope with the new driver pointed at it
      over the LAN: the first two-machine, real-data test of server and client, ahead of
      the Siglent. First settle whether the dialect already gives everything the `Scope`
      trait needs (both channels' live samples, trigger state, capabilities) or whether
      driving ourselves shows a gap in the server's coverage. Tested against the mock
      server first, then across two machines (needs a second machine on the network)
- [ ] SW: **FFT on a Math trace** (idea, not placed in a run; discuss first; from a chat
      with the user, 2026-12-10). `fft_source` (`src/app/mod.rs`) is a `usize` clamped to
      0/1, so the spectrum and spectrogram views only look at raw CH1 or CH2
      (`f.ch[self.s.fft_source.min(1)]` in `src/app/views.rs` and
      `src/app/spectrogram_window.rs`). A Math trace (`analysis::math_trace`) is already
      a plain sample array at the capture's `dt`. FFT of CH1−CH2 (differential and
      common-mode spectrum) and of CH1×CH2 (ties into `power.rs`) are standard vendor
      features that FFT-ing a channel cannot give. Turn `fft_source` into an enum (CH1,
      CH2, Math); the unit lookups (`settings.ch[idx].unit()`) switch to Math's own
      `unit()`. Call sites as of 2026-12-09: `src/app/mod.rs`, `src/app/views.rs`,
      `src/app/spectrogram_window.rs`, `src/app/spectrum_settings.rs`. Add a hover tip:
      products, quotients and logic ops give real mixing products or edge harmonics that
      are easy to misread as noise
- [ ] Probe compensation another way, as an option (asked for by the user, 2026-12-07):
      from the phase relations of the odd harmonics of the 1 kHz square (the user's note:
      "Ik denk dat de probe afregel software naar de fase verhoudingen kijkt van de
      oneven harmonischen van de aangeboden 1KHz blokgolf"). Today
      `crates/core/src/probecomp.rs` looks at the corners in time. Would let faster
      scopes and probes be compensated once other scopes are supported
- [ ] Updating itself from the update check? (asked for by the user, 2026-12-07)
      **Think it through with the user first**: today the program never downloads
      anything (`src/updates.rs`, the first-start question), and this would break that
      rule
- [ ] Device and register-map profiles: a file the user can edit gives I2C/SPI registers
      names and scaling ("humidity: 47.2 %") (brainstorm, score 8; the artifact "OWNOScope
      — feature brainstorm backlog", https://claude.ai/artifact/9DdFti44SAWuu2jjBNN6Dk,
      imported 2026-12-04; scores are its usefulness, 0 to 10)
- [ ] Show a timestamped firmware or serial log along the capture timeline, using
      `crates/core/src/timeline.rs` (brainstorm, score 8). The matching of the two
      clocks is the thing to discuss
- [ ] Bus statistics: frames, errors, frames a second, bus load, over time in the Trend
      window (brainstorm, score 7)
- [ ] Timing limits from a small spec file (rise, fall, setup, hold), pass or fail on
      the readings (brainstorm, score 7)
- [ ] Setup and hold check between clock and data (brainstorm, score 6): 10 ns a sample
      at best; builds on Delay A→B; needed for the setup and hold limits above
- [ ] Mains brownout logging: gapless log and a capture on a sag, to compare with
      outside events (brainstorm, score 6)
- [ ] Score a capture against saved reference traces: rise time, overshoot, ringing,
      spectrum (brainstorm, score 6)
- [ ] Stitch captures of a repeating event into a timeline of more than two rails
      (brainstorm, score 6): one channel has to stay on the trigger signal, so one new
      rail a pass
- [ ] A short written account of a capture in the report (brainstorm, score 5)
- [ ] Cable fault finding by reflection, TDR (brainstorm, score 5): 10 ns a sample is
      about 1 m of cable
- [ ] A `visa` transport that loads an installed VISA library (NI-VISA, Keysight IO
      Libraries) at run time: on Windows the only way to instruments that keep their
      vendor's USBTMC driver instead of WinUSB (run 55, 2026-12-07). Needs a licence
      check of whatever binding is used, and a machine with VISA to try it
- [ ] Verify USB access on Windows with WinUSB (builds in CI, never run)
- [ ] Signing and notarizing for macOS
- [ ] Try the ARM Linux package on a Raspberry Pi 4 or 5 with 64-bit Raspberry Pi OS
      (Bookworm or newer); the user is to try it (what to try: "Your tests" in
      TESTPLAN.md). If it has to be built there, 2 GB or less may need swap
- [ ] FreeBSD on a real desktop: nobody is known to use it (asked 2026-12-01, not
      answered); claim only what was tried. Keeping the computer awake works only under
      GNOME (the screen also through `xset`); the generator's port is not searched for
      there (`--port /dev/cuaU0`)

## Low priority
- [ ] Power-measurement limits and operating points (idea, not placed in a run; discuss
      first; from the review of dekajoule's OOS, 2026-12-07; **low priority among its
      ideas**). `crates/core/src/power.rs` has ripple, mains harmonics and real and
      apparent power. OOS's `dsp/src/power.rs` also checks current harmonics against the
      IEC 61000-3-2 class A limits (a pass or fail against a standard) and adds switching
      loss, inrush detection, efficiency, safe operating area and a PWM duty trend. Aimed
      at power electronics and motor drives, which has not been this project's focus:
      worth it only if that becomes a real use
- [ ] eframe's `glow` renderer as a fallback where `wgpu` finds nothing: a Pi 3 without
      Mesa's Vulkan drivers does not start (`docs/development.md`, "Graphics
      acceleration"). Only once someone has such a Pi
- [ ] A window smaller than 900×560, for an 800×480 touch screen on a Pi (separate item
      if wanted)
- [ ] SWD decoder (SWDIO and SWCLK; brainstorm score 6, parked by the user on
      2026-12-04): the largest of the 2-wire decoders; fast clocks leave little of the
      5K record

## Not going to build
- Writing calibration data to the scope (blocked 2026-11-30, §14 of the spec; reading it
  from flash works): calibration is applied on the fly from the files in the user
  folder, so nothing needs writing, and it would be the only thing that writes the
  scope's flash, where a mistake could spoil the factory values. Only if the user says
  there is a valid reason
- Writing CAP or OWON's other formats (decided 2026-12-02): their files are read, but
  there is no backward compatibility with OWON's software
- AppImage and Flatpak packages (decided 2026-12-03): an AppImage installs no menu
  entry or USB rule, a Flatpak cannot install the rule and its sandbox makes USB access
  awkward
- Because the hardware cannot: segmented memory without dead time (the history is the
  software stand-in), delayed or dual timebase, digital (logic analyzer) channels, a
  frequency counter on the trigger comparator, LAN or web control on the device itself,
  true power analysis without a current probe, eye diagrams or analysis beyond the 25 MHz
  analog bandwidth
