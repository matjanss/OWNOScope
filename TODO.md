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
driver, from a survey; one thin SCPI client) are done. **Next is run 86** (CH3 and CH4 beyond
the core). Then further makes (parked in BACKLOG.md).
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
- The next release's notes are drafted in `packaging/notes-0.6.8.md`.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## The first run: 86 (user, 2026-12-12; runs 80 to 84 are in DONE.md, run 85, deep records, went to BACKLOG.md 2026-12-16)
The interface and the core adapting to what a scope has.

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
Order: the small items now (below), runs 80 to 84 (done), run 86 (its first items are the
`Chan` type and the file version), then this run, then new drivers. `OscApp`, `Saved` and
`Frame` are what run 86 reshapes, so their split waits for those.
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
      declog in one 1300-line file): look again after run 86, when `Frame` changes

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
