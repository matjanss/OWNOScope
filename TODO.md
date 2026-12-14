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

### Where we are (2026-12-14, for a session that starts fresh)
- **Run 80's survey of levels 0 to 6 is done** (2026-12-14) and summed up in
  [tools/survey/FINDINGS.md](tools/survey/FINDINGS.md): what a driver can rely on, the seven hangs
  of the scope (each needed the owner to switch it off and on), what was left out because of them,
  and what is still open. Read it before planning runs 81 to 84.
- What was changed in the survey on the way (the user agreed to each): 700K and deeper are not
  fetched ("experimental, issues likely"; `depth` sets them and reads back), `TDIV 2NS` is never
  sent, 50 and 100 s/div are not fetched, `new_capture` and `timebases` at 7K, the scope's own
  averaging and HIGH_RES left out, a guard around every snapshot and restore, `auto_no_trigger` added.
- The run folders (`tools/survey/runs/`, not committed: serial number) are
  `20261214-140855` (levels 0 to 6, resumed after each hang) and `20261214-202544`
  (`auto_no_trigger`); `20261213-153924` is the first start of 2026-12-13, superseded.
- Run 80 is merged (2026-12-14); its level 7 and the cleaning of its logs moved to run 83. **Next: runs
  81 and 82, the first driver against a fake** (below). The scope's address: ask the user, it is not
  written in any committed file.
- **How the user wants to work**: make a plan and show it before starting any action; never contact
  the scope, run a survey, delete data or start a new step on an assumed go-ahead: ask first. Each
  hang costs the owner a trip to the scope: keep fetch series short and spaced.
- Small things open: `SDS1104X-E-remote-test-plan.md` is out of date; the Windows bug hunt below
  is untouched.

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
drivers, the generic loop (`scpi_scope.rs`) and their fake are deleted at the start of run
81, not archived: git has them, and 0.6.5 stays to download (user, 2026-12-14; before, they
were to stay until the new driver's live check). Rigol and Hameg have no support until they
are surveyed (the release notes say so).

#### Runs 81 and 82: the first driver, against a fake (re-planned 2026-12-14)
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
- [ ] The window and `--probe` with the new driver against the fake (`--probe` on a fake address),
      a picture of the window; docs: the manual's page on LAN scopes, `docs/about.md`

#### Run 83: the loop on the real scope
**Redefine this run's exact scope from the outcome of run 80 before starting it** (user, 2026-12-13).
Short remote sessions with the owner: test, read the log, change, test.
- [ ] **Run 80's level 7, the other channels** (moved here from run 80, user 2026-12-14; the driver assumes they behave as C1) (the owner moves the probe to C2, C3, C4):
      `survey.py HOST level7 --probe-on C2`, and so on
- [ ] Run 80's logs (moved here, 2026-12-14): clean them (address, serial number), show the owner, keep what the fake scope and the
      document need in `tests/data/scopes/` with a line in the README there; bring
      [SDS1104X-E-remote-test-plan.md](SDS1104X-E-remote-test-plan.md) in line (the survey
      needs the owner only for level 7 and the screen's confirmation of the delay's sign)
- [ ] Settings, triggered captures (delay sign), the window, `--autoset`, four channels (the
      SDS1104X-E has four; this includes "CH3 and CH4 on a real scope", moved here from run 86,
      user 2026-12-13), a stretch of continuous captures over the internet's delay (timeouts)
- [ ] Each session's log into the fake's data; the driver and its tests follow what the
      scope does, never the manual
- [ ] Done when it passes a live check of everything the window does on a Siglent

#### Run 84: `scpi.rs` and the command table
**Redefine this run's exact scope from the outcome of run 80 before starting it** (user, 2026-12-13).
Only when run 83 is done.
- [ ] `scpi.rs` marked legacy; its scope-facing recovery and quirks deleted (the drivers went in
      run 81); what the generators, the OWNO-to-OWNO driver and the mock
      scope need of it goes into the instrument layer where it belongs, not bundled with
      SCPI (can be a run of its own)
- [ ] From the code review of 2026-12-14: one command table for the text protocol of
      `src/scpi.rs` (its 381-line `command` match) and `owno_scpi.rs`, so that the server,
      the client and the MCP tools come from one list and no command is edited in two
      places; do it with the item above, not apart from it
- [ ] Release notes (of the first release after run 81, whenever it comes): Siglents other than
      the SDS1104X-E, Rigol and Hameg unsupported until surveyed (BACKLOG.md, "Further makes"),
      0.6.5 is the last with the old drivers; CLAUDE.md ("What the Siglent logs show", "What the
      Rigol log shows": what the new driver has replaced); whether the plan file stays in the repository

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
