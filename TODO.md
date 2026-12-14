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
runs 78 and 79 (more than two channels) went out in 0.6.5. **Next are runs 80 to 84, the first in the list** (user, 2026-12-12):
a new SCPI scope driver, written from a survey of a friend's Siglent SDS1104X-E over the
internet and without the old code; then run 85 (deep records) and run 86 (CH3 and CH4 beyond the core). All
right below. Then further makes (parked in BACKLOG.md).
The items of BACKLOG.md can go between them; the user picks.

### Where we are (2026-12-13, for a session that starts fresh)
- **Run 80 is rewritten and waits for the user's permission to start the rerun.** The survey
  (`tools/survey/`: README.md, `table.py` and its `table.tsv`, `survey.py`) is finished and
  was tried only against a throwaway stand-in server (levels 0 to 6 ran to the end, no
  script errors; the stand-in is gone with the session's scratch folder). It has **not** been
  run against the scope: the only contact this session was eight read-only queries
  (`*IDN?`, `SAST?`, `TRMD?`, `MSIZ?`, `C1:TRA?` to `C4:TRA?`; answered, nothing changed).
- **First start of the rerun (2026-12-13, user gave the address)**: stopped after 267 s in level 1: `SANU? C2`,
  `SANU? C4` and `SXSA?` got no answer and then the scope did not answer `*IDN?` for 60 s (the owner power-cycles it
  on 2026-12-14). Those and the first round's four silent ones are taken out of the table and never sent
  (README, "Never sent"). `survey.py` now opens a new connection for every waveform, sends `MSIZ` only on a
  running scope, runs `depth`, `acq_modes`, `capture_rate` and `autoset` last, and `--resume runs/<folder>` goes on
  after a stall. Next: after the reset, `survey.py HOST:5025 run --levels 0-6 --resume runs/20261213-153924`
  (or a fresh run). The user wants everything in the table kept: not several runs.
- **To start the rerun** (only when the user says so): `python3 tools/survey/survey.py
  HOST:5025 run --levels 0-6` (about one to two hours, unattended). The scope's address is
  the friend's public one: ask the user, it is not written in any committed file. The guide
  EN02E is `~/.cache/ownoscope-manuals/siglent-sds1000-2000x-e-EN02E.txt` (`SURVEY_MANUAL`
  names another path; only `table.py` reads it, for the page numbers). Read `report.md` of
  the run folder afterwards (run 80's items say what to look for).
- **Not committed yet**: `TODO.md`, the new `BACKLOG.md`, `CLAUDE.md` (one word), `.gitignore`,
  `tools/survey/` (`README.md` and `table.py` new, `survey.py` and `table.tsv` rewritten).
  Ask before committing.
- **How the user wants to work** (this session): make a plan and show it before starting any
  action; never contact the scope, run a survey, delete data or start a new step on an
  assumed go-ahead: ask first. Runs 81 to 84 are re-planned from run 80's outcome.
- Small things open: `SDS1104X-E-remote-test-plan.md` is out of date (after the rerun); the
  Windows bug hunt below is untouched.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## The first runs: 80 to 84, then 85 and 86 (user, 2026-12-12)
The interface and the core adapting to what a scope has.

### Runs 80 to 84: a new SCPI scope driver, from a survey (user, 2026-12-12)
The Siglent code (runs 75 and 76: `siglent_old.rs`, from manuals and two stalled logs) is
"partly working but generally useless" (user): 0.6.4 is the last version that worked, for
one scope. So: **record first, by hand and without our code, then write everything anew**
(greenfield; nothing is patched). The first scope is a friend's SDS1104X-E, its port 5025
forwarded over the internet; the owner is away for now, so the sessions wait for them. The
plan for the owner is [SDS1104X-E-remote-test-plan.md](SDS1104X-E-remote-test-plan.md).
Nothing is started before the user says so.

**What is kept and what is assumed scope-specific** (user, 2026-12-12): of `scpi.rs` only
the transports and IEEE 488.2 stay (raw socket, VXI-11, HiSLIP, USBTMC, serial; the
`#<n><length>` / `#0` block parser, the `*IDN?` split, numbers with units). Everything
else is assumed to belong to the scope until a survey shows it is generic: recovery from
late answers, the three-times `*IDN?`, pauses, `*OPC?` waits, the error queue, the
per-make values of `Family::quirks`. The old client stays as it is, **legacy** (not for
scopes), for what uses it and is no scope of another make: the Siglent SDG generator, the
OWNO-to-OWNO driver, the mock SCPI scope and the registry's identify; later runs move what
those need into the instrument layer, apart from SCPI. The old Siglent, Rigol and Hameg
drivers, the generic loop (`scpi_scope.rs`) and their fake go to `archive/` only when the
new driver passes its live check; Rigol and Hameg then have no support until they are
surveyed (the release notes say so).

#### Run 80: the survey, from the programming manual (rewritten 2026-12-13)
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
- [ ] **Permission from the user, then the rerun**: `survey.py HOST run --levels 0-6`, one go,
      unattended (about 1 to 2 hours; a stall stops it until the owner power-cycles the scope)
- [ ] **Read the report**: each expectation of the README confirmed or not; every
      `PROBLEM`, `SILENCE` and `ERROR` line looked at; what did not go back; whether anything
      the window or a driver needs is still missing (then a second, shorter run of that part)
- [ ] **Level 7, the other channels** (the owner moves the probe to C2, C3, C4):
      `survey.py HOST level7 --probe-on C2`, and so on
- [ ] Clean the logs (address, serial number), show the owner, keep what the fake scope and the
      document need in `tests/data/scopes/` with a line in the README there; bring
      [SDS1104X-E-remote-test-plan.md](SDS1104X-E-remote-test-plan.md) in line (the survey
      needs the owner only for level 7 and the screen's confirmation of the delay's sign)
- [ ] **Firmware** (user, 2026-12-13): the driver will accept only 8.1.6.1.35R2. Other
      firmware is added only after an owner has confirmed that everything works on it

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

#### Run 81: the manual against the recording, and a second round
**Redefine this run's exact scope from the outcome of run 80 before starting it** (user, 2026-12-13).
- [ ] Write what the scope does as a plain document (framing, line ends, every setting's
      values and rounding, how a capture goes and how a new one is told from an old one, the
      delay's sign, times, what stalls and why). Each statement has two sources: the page in
      the manual and the place in the log. Three kinds of entry: manual and scope agree;
      the scope does something the manual does not say; the scope contradicts the manual
      (firmware 8.1.6.1.35R2 against the guide's 7.6.1.15). The recording decides, the
      manual says where to look
- [ ] Gaps and doubts → a second round of the survey (a short session), and again until
      nothing is missing for a driver; commands of the manual left out in run 80 are
      added here if the driver needs them (measurements, the obsolete chapter). The old code
      and the old logs are not looked at (user, 2026-12-13: greenfield)

#### Run 82: the thin client and the new driver, against a fake
**Redefine this run's exact scope from the outcome of run 80 before starting it** (user, 2026-12-13).
- [ ] **First a new fake scope**, built from the cleaned recordings of runs 80 and 81 only
      (answers, timing, stalls that happened); the old fake and mock scope are not used.
      It is the thing the driver is tested on, so it comes first
- [ ] A new, thin client for scopes in a new file: the transports and IEEE 488.2 only,
      nothing assumed of any instrument; the old `scpi.rs` is not touched
- [ ] The SDS1104X-E driver beside the old code (the program keeps working in between),
      with every command and rule from the recording in the driver; it claims only the
      surveyed model. On a trait of its own, written for the recording, not fitted to the
      old `CommandSet`
- [ ] **Memory depth by sweep, not a separate fast mode** (discussed 2026-12-14, before
      the driver is written): `Setup::trigger.sweep` already tells `Single` apart from
      `Auto`/`Normal`, so the driver needs no new field to decide. `Sweep::Single` → the
      deepest depth the family offers, for the one capture. `Sweep::Auto`/`Normal` while
      running → the shallowest depth that still covers `Capabilities::on_screen` samples
      at the chosen rate, since depth is the lever on captures/sec (bears out run 80's
      `capture_rate` probe: depth and the real sample rate are the same number on a
      fixed-memory scope, `rate = depth / time window`). What picks the shallow-enough
      value and the acquire mode (plain sampling vs peak detect) for the running case
      comes from run 80's `depth` and `acq_modes` findings, not from the manual alone.
      Also decide then: `Capabilities::record` is one fixed `usize` today (true for the
      VDS1022 and the old Siglent/Rigol drivers, `RECORD`/`SCREEN` constants, never
      varied); a driver that changes depth per capture needs `record` to mean a ceiling,
      with the actual samples of a capture reported on its `Frame`, the way roll-mode
      chunks already vary
- [ ] Tests of the driver on the new fake: settings, captures, triggers, four channels

#### Run 83: the loop on the real scope
**Redefine this run's exact scope from the outcome of run 80 before starting it** (user, 2026-12-13).
Short remote sessions with the owner: test, read the log, change, test.
- [ ] Settings, triggered captures (delay sign), the window, `--autoset`, four channels (the
      SDS1104X-E has four; this includes "CH3 and CH4 on a real scope", moved here from run 86,
      user 2026-12-13), a stretch of continuous captures over the internet's delay (timeouts)
- [ ] Each session's log into the fake's data; the driver and its tests follow what the
      scope does, never the manual
- [ ] Done when it passes a live check of everything the window does on a Siglent

#### Run 84: the old ones out
**Redefine this run's exact scope from the outcome of run 80 before starting it** (user, 2026-12-13).
Only when run 83 is done.
- [ ] Old Siglent, Rigol and Hameg drivers, `scpi_scope.rs`, its fake and the scope-facing
      recovery and quirks to `archive/`, with a README: "partly working but generally
      useless", and why; their logs in `tests/data/scopes/` stay
- [ ] `scpi.rs` marked legacy; what the generators, the OWNO-to-OWNO driver and the mock
      scope need of it goes into the instrument layer where it belongs, not bundled with
      SCPI (can be a run of its own)
- [ ] From the code review of 2026-12-14: one command table for the text protocol of
      `src/scpi.rs` (its 381-line `command` match) and `owno_scpi.rs`, so that the server,
      the client and the MCP tools come from one list and no command is edited in two
      places; do it with the item above, not apart from it
- [ ] Release notes: Rigol and Hameg unsupported until surveyed (items under "Further
      makes"); CLAUDE.md ("What the Siglent logs show", "What the Rigol log shows", the
      layout), `docs/about.md`, TESTPLAN.md; whether the plan file stays in the repository

### Run 85: deep records
- [ ] Deep memory, for the SDS1104X-E (run 63, 2026-12-07; run 80's depth survey says how deep
      records really are, with how many channels on): keep the codes on `Frame` and convert to volts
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
- [ ] Deep memory, for the SDS1104X-E (user, 2026-12-08: wait for the real record lengths of run 80): move `analyze`
      out of the window's thread (`OscApp::analyze`, `src/app/mod.rs`) if records are
      long enough to matter: after run 64 it takes 0.2 ms at 5,000 samples, 40 ms at 1M
      and 0.4 s at 10M

### Run 86: more than two channels, what is left of runs 78 and 79
Done as far as the core and window go (2026-12-12, [DONE.md](DONE.md)), version 0.6.5. What
stays on CH1 and CH2 is open below.
- [ ] **First, from the code review of 2026-12-14** (user: clean up before the new drivers): a
      `Chan` newtype (`Chan::new(n, count)` clamps once) for every stored channel number, so
      the `.min(1)` clamps (12 in `Saved::tidy`, the decoders, `softtrig`, `declog`,
      `convert`) stop compiling instead of hiding two-channel limits; and a file version
      for settings and setups, with a `migrate(from)` step apart from the range clamps, so
      that the `old_*` serde fields (`old_persistence`, `old_dots`, `old_zoom_idx`,
      `fft_quality_at`) and the migration part of `Saved::tidy` go. The `[T; 2]` arrays in
      the core (about 120) go through the same pass
- [ ] Decoders, logic and pattern triggers (`Decoding::channels`, `Condition::pattern`,
      `logic: [Threshold; 2]`), the math trace (`MathOp`, `Formula` sources), XY, Bode, the
      logger (`units: [String; 3]`) and the mask test on CH3 and CH4
- [ ] Alternate trigger on any two channels (`Settings::alternating`), volts/div keys for
      CH3 and CH4

## Cleanup after the structure settles (code review of 2026-12-14; user: clean up before new drivers)
Order: the small items now (below), runs 80 to 84, run 85, run 86 (its first items are the
`Chan` type and the file version), then this run, then new drivers. `OscApp`, `Saved` and
`Frame` are what runs 85 and 86 reshape, so their split waits for those.
- [x] Poison-safe locks: `Mutex::locked()` (`crates/instruments/src/lock.rs`) in place of 260
      `lock().unwrap()`. Merged into `main` 2026-12-14 (branch `cleanup/locks`).
      Clippy finds only 24 other production `unwrap()`s (test servers, invariants): the
      `unwrap_used` lint was left off as noise
- [x] `main()` split: `run_command` (headless commands, one `finish` per result), `window_options`, `print_help`, `run_window` (branch `cleanup/main-modes`; was: a `Mode` per command with one
      `run_*` function each)
- [ ] `OscApp` (about 180 flat fields, 34 of them `show_*` and other flags) and `Saved` (about
      100) split by feature: each `*_window.rs` owns its state struct, windows' open flags
      one set; drifted doc comments there (`inspector_id`, `confirm_reset_setup`) on the way.
      One window per commit, so a step can be undone
- [x] `spectrum_plot` (`src/app/views.rs`): the axis maths in `Axes` (`src/app/spectrum_axes.rs`, with
      unit tests) and `trace_points`; the picture of the spectrum is unchanged. `Core::send` takes
      a family's command as it is (`From` for Mask, Charge, Logger, DecodedLog: 43 call sites
      shorter). Branch `cleanup/spectrum-axes`
- [ ] The tool windows' `*_body` functions (22, 130 to 220 lines): looked at, they differ too much
      for one skeleton; split each by section when it is next touched, not now
- [x] Number formatting and test signals: looked, no doubles. The "14 `fn fmt`" are `Display`
      impls; the formatters are the four `fmt_*` in `settings.rs` plus `Unit::format_in`; the 7
      `fn signal` take different arguments for different things
- [x] Archive: DONE.md keeps runs 72 to 79 (124 lines), the rest is in
      `docs/history/done-to-run71.md`; TESTPLAN.md keeps "Your tests" (1370 lines: ticked items
      there could go too), the automated checks, pictures and real-scope results are in
      `docs/history/testplan-results.md` (branch `cleanup/archive`)
- [ ] `engine.rs` (the capture thread and the feed of timeline, mask, logger, charge and
      declog in one 1300-line file): look again after run 85, when `Frame` changes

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
