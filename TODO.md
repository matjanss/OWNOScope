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

## Automatic install of updates — proposed run 104b (user, 2026-12-20; follows run 104)

Run 104 fetches and checks a package on a click, but on macOS and Windows the user still has to unpack and
replace the program by hand, and on Linux the install asks for a terminal where there is no `pkexec`. The user
does not want to install anything by hand: after the fetch the program must do it, on every platform.
Decisions (user, 2026-12-20): **ask each time** (fetch in the background, then ask "Restart and update now?" once
per release; never restart on its own); **keep plain checksums** (`SHA256SUMS` from the release page, no
signature: a hacked release page could push a bad update to everyone who chose automatic updates, the manual says so;
a signed `SHA256SUMS` stays a possible later run); **package installs** (`.deb`, `.rpm`, `.pkg`, `/usr/local`
tarball) **ask for the password once per update in the dialog** (`pkexec`; FreeBSD has none: say what is needed
instead of leaving it half done); **three levels** in the first-start question and in Settings, replacing the two
questions: *Do not check* / *Tell me only* (today's card, with Update now) / *Install updates automatically*.
Stable releases only unless "Include pre-releases" is on.

- [ ] **Settings:** `check_updates: Option<bool>` plus `update_fetch` become one choice with three levels
  (migrate: check on + fetch on = automatic, check on = tell me only, as saved; a setup file still never turns
  automatic on). One first-start dialog with the three choices; Settings → About OWNO Scope one row with the
  choice, and pre-releases beside it. Update `update_notice.rs`, `files.rs`, translations, the pictures.
- [ ] **Fetch in the background** at the start when the level is *automatic*: no click; progress in a small corner
  line, not a card in the way; a package already fetched and checked is kept (`updates/` in the data folder), so a
  program closed halfway starts again from the `.part` file's end or from nothing, never from a bad file. Then one
  card: "OWNO Scope X is ready: restart and update now?" with *Restart and update* and *Later* (asked again at the
  next start, not each frame). Never while a recording, a sweep or a decoded log is running: wait until it ends.
- [ ] **Apply, per platform**, one function `apply(package, platform) -> Result<Restart, Error>` in `updates/apply.rs`
  (pure parts tested; the replacing tested in a temporary folder), the old version kept as `.old` until the new one
  has started once (the new program removes it; if it never reports "started", the old one is put back):
  - **macOS:** replace the `.app` bundle the running program is in (unpack the `.zip` to a folder beside it, check
    that `Contents/MacOS/ownoscope` is there and `codesign --verify` passes, rename old out, rename new in), relaunch
    with `open`. A bundle in a folder the user cannot write to (installed by another administrator) falls back to
    run 104's reveal, and says why. **To verify on the Mac first:** a file fetched by the program carries no
    quarantine mark, so Gatekeeper should not ask again for the ad-hoc-signed bundle; if it does, say so and stop
    here before building the rest of macOS.
  - **Windows:** a running `.exe` can be renamed but not overwritten: rename it to `ownoscope.exe.old`, write the
    new files into the folder, start the new one, and the new one deletes `.old` at its start. No helper program.
    Cannot be tried here: the logic is tested against a temporary folder, the first real try is the user's.
  - **Linux and FreeBSD, unpacked folder or any user-writable install:** replace the binary and the files beside it
    (rename over; the running binary stays valid), relaunch. **Package installs and the `/usr/local` tarball:** the
    release's `install.sh` under `pkexec`, as run 104 does; after it the program relaunches itself (run 104's
    `restart_program`, which waits for this one to close so that the scope is free). No `pkexec` (FreeBSD, no
    desktop): the command is shown, as now.
- [ ] **Failure keeps the old version**, always: a half-applied update rolls back (the `.old` rule above), and the
  card says what failed. A start counter in the data folder ("updated to X, not yet started once") makes the
  new version delete `.old` only after it has run; a version that crashes at start three times is rolled back by
  the next start of the old one (only where the old copy is still there).
- [ ] **Tests:** `apply` for each platform's layout in a temporary folder (success, a missing file in the package,
  a read-only folder, a rename that fails halfway); the three levels and their migration; the card in every state
  (picture, `OWNOSCOPE_DIALOG`); nothing is applied while a recording runs. TESTPLAN.md "Your tests": a real update on
  macOS (set the version back one in `Cargo.toml` as run 104's test did), on Linux with `pkexec` for a `.deb` and a
  `.rpm`, and on Windows, which cannot be tried here.
- [ ] **Manual and notes:** `docs/installation.md` "New versions" (what each level does, what is replaced where, that
  the checksums do not protect against a hacked release page), README, `docs/about.md`, CLAUDE.md's `updates.rs` line.

## More audio tests — proposed run 102c (user, 2026-12-19)

The generator choice (one generator) and the sound card as input are done, run 102a and 102b ([DONE.md](DONE.md)); the tests below can use both.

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
