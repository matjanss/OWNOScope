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
Runs 43 to 67 are done (the layered rebuild of [ARCHITECTURE.md](ARCHITECTURE.md) up to
phase 6, then auto ranging, long records, auto-identify, the jitter breakdown, the
decoded log and the trigger hunt). The interface was tidied in runs 68 to 72. The
pre-alpha for other scopes over the LAN (runs 73 and 74) is out, runs 75 and 76 corrected
the drivers from the testers' logs, run 77 made lists and controls go by the scope, and
runs 78 and 79 (more than two channels) went out in 0.6.5. **Next are runs 80 to 84, the first in the list** (user, 2026-12-12):
a new SCPI scope driver, written from a survey of a friend's Siglent SDS1104X-E over the
internet and without the old code; then run 85, deep records and finer converters. All
right below. Then further makes.
The Backlog's other items can go between them; the user picks.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## The first runs: 80 to 84, then 85 (user, 2026-12-12)
The interface and the core adapting to what a scope has.

### Left over from runs 78 and 79: more than two channels
Done (2026-12-12, [DONE.md](DONE.md)), version 0.6.5. What stays on CH1 and CH2 is open
below.
- [ ] Decoders, logic and pattern triggers (`Decoding::channels`, `Condition::pattern`,
      `logic: [Threshold; 2]`), the math trace (`MathOp`, `Formula` sources), XY, Bode, the
      logger (`units: [String; 3]`) and the mask test on CH3 and CH4
- [ ] Alternate trigger on any two channels (`Settings::alternating`), volts/div keys for
      CH3 and CH4
- [ ] CH3 and CH4 on a real scope (Siglent, Rigol, Hameg): nothing of them tried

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

#### Run 80: the survey, from the programming manual (rewritten 2026-12-12)
Raw socket (`scpi:tcp:`): VXI-11 does not cross a plain port forward. No fake or mock scope
anywhere in this run (user: greenfield; the real scope is the only source of truth). No code
of this repository is used. No `CAL`, `*RST`, firmware, network, storage or deliberately
wrong values. **Nothing is sent that the manual does not list for the SDS1000X-E**: a
lesson from the first minutes (`*OPT?`, sent from memory, is not in the manual and got no
answer; it did no harm, the scope answered `*IDN?` afterwards). Never two commands in
flight: the next goes out only after the last one's answer is in, or its silence is
logged. A command without an answer is not repeated.
- [x] **The right manual.** "Digital Oscilloscopes Programming Guide EN02E" (336 pages),
      byte-identical to the "Oscilloscope Programming Guide" that Siglent NA lists for the
      SDS1000X-E (download 17013; Siglent EU has the same file). A guide for a whole family
      (SDS1000, SDS2000X, SDS2000X-E, SDS1000X-E, X-U): each command has a table of the
      models it holds for, so only commands marked *yes* for the SDS1000X-E count. Its
      examples are from firmware 7.6.1.15, the scope has 8.1.6.1.35R2: where they differ is
      a finding. Kept in the scratchpad, not in the repository (Siglent's copyright)
- [ ] **The command table**, written by reading the manual chapter by chapter (not
      extracted by a script alone, whose result I check page by page): every command and
      query with page, long and short form, parameters and ranges, whether the manual says
      *yes* for the SDS1000X-E, what the answer should look like, whether it changes state.
      `tools/survey/guide-queries.txt` is only a first sweep (164 queries). In the survey:
      common, COMM_HEADER, ACQUIRE, AUTOSET, CHANNEL, TIMEBASE, TRIGGER, WAVEFORM, STATUS,
      SYSTEM, and MEASURE as the scope's own reference for the signal. Left out for now, each
      with its reason in the table: serial trigger and decode, WGEN, pass/fail, save/recall,
      print, reference, history, cursor, math, digital, display, and the "Obsolete commands
      for old models" chapter (documented for other models; sent later, one by one, only
      if the user agrees). The user does not need to read the table (user, 2026-12-13)
- [ ] **The survey script** (`tools/survey/survey.py`, Python standard library, one file),
      driven by that table, not by commands typed into the script:
      - every byte sent and received logged with its time, every command with its page
        in the manual and its risk level; raw waveforms kept as files; logs in
        `tools/survey/logs/` (not committed: address and serial number)
      - one connection, one command in flight; a pause between commands (starts at 200 ms,
        is itself a thing to measure); after each answer a short listen for stray bytes, so
        that a late answer is never taken for the next command's
      - a timeout per command (5 s for queries, more for a waveform by its size); at the
        first silence the script stops, never repeats, and asks nothing more for 60 s;
        then one `*IDN?` on a new connection says whether the scope lives; if not it
        waits for the owner's power-cycle; the state file lets it go on from there
      - a setting is sent only after the same setting has been read; the value read is
        kept so that it can be put back; a `--restore` mode puts back everything
        from the log
      - a level, not the whole table, runs at a time
- [~] **Session 0 started 2026-12-13** (`tools/survey/survey.py HOST:PORT ask '…'`, logs in
      `tools/survey/logs/`, not committed). Scope answers: `*IDN?` = `Siglent Technologies,SDS1104X-E,<serial>,8.1.6.1.35R2`
      in 8 ms (raw socket, line feed ends the answer, no stray bytes); `*OPC?` = `1`;
      `CHDR?` = `CHDR SHORT`; **`COMM_HEADER?` (the manual's long form) got no answer in 5 s**,
      and the scope answered `*IDN?` normally afterwards on a new connection. Still to do:
      the simplest settings, then the command table and the script's table-driven levels
- [ ] **Session 0 (run by me, through `survey.py ask`, from the manual's list only):** the
      framing, line ends and headers as they are (`COMM_HEADER?` and what it changes
      only after reading it), the answers of `*IDN?`, `*OPC?` (the manual says it holds the
      interface until done: tried once, at rest, nothing pending), one read of each of the
      simplest settings
- [x] **Command table first version** (`tools/survey/table.tsv`, 93 rows: level, command,
      page of the guide, chapter, risk, the manual's answer, note), written from pages 20 to
      50, 108 to 121, 163 to 195 and 246 to 256 (common, comm_header, acquire, autoset,
      channel, measure PAVA/CYMT, status, system, timebase, trigger, waveform). Only
      level 0 to 2 (reads) are filled; settings (levels 3 to 6) still to be written
- [~] **Findings of levels 0 to 2 (2026-12-13, read-only, all in 8 to 20 ms)**
      - Short-form queries all answered. Long forms `TIME_DIV?`, `C1:VOLT_DIV?`,
        `ACQUIRE_WAY?`, `TRIG_MODE?`, `SAMPLE_RATE?`, `MEMORY_SIZE?` also answered, with
        the short header in the answer (`TDIV 5.00E-04S`)
      - **Silent (no answer in 5 s, scope fine afterwards): `COMM_HEADER?`, `FORMat:DATA?`,
        `:TIMebase:DELay?`, `SANU?` without a channel** (`SANU? C1` answers `SANU 7.00E+05pts`).
        All four are the guide's colon or long forms; the scope lost nothing by them
      - Answers match the guide's formats (E-notation with unit, `C1:ATTN 10`); `EMOD?`
        answers `EMOD: AutoSetup,ON;…` (a colon after the header, the guide has none);
        `TRIG_SELECT?` answers `TRSE EDGE,SR,C1,HT,OFF` (no `HV`); `WFSU?` `WFSU SP,1,NP,0,FP,0`
        (the guide says SP 0 after power on); trigger level and level 2 read 0.478 V on all
        four channels and `EX:TRLV?` too; `TRPA?` takes 143 ms, `AVGA?` once 332 ms
      - State seen: CH1 and CH2 on, CH3 and CH4 off, 700K, 100 MSa/s, 500 µs/div, TRDL 1 ms,
        auto trigger. **`ACQW?` was `SAMPLING` in the first run and `AVERAGE,16` ten minutes
        later: someone (the owner) uses the scope meanwhile, so settings are read again
        before they are compared**
      - Waveform `C1:WF? DAT2`: `C1:WF DAT2,#9000700000` + 700000 bytes + `\n\n` (700024
        in all, 0.27 s over the internet). Signed bytes, V = code*vdiv/25 − ofst fits the
        scope's own `PAVA?` (code −7 → 0.00 V, 71 → 3.12 V), 100000 samples per period at
        100 MSa/s = 1 kHz: the probe is on the calibration output
- [x] **Level 3 (2026-12-13): each setting read, sent back as the same value, read again**
      (59 rows in `table.tsv`; every readback 8 to 12 ms, the same line answers as a command).
      All 58 identical except one: **`TRLV` is multiplied by the probe factor in the answer**:
      CH1 (ATTN 10) read 0.480 V, sending `C1:TRLV 4.80E-01V` read back `4.78E+00V`; sending
      `C1:TRLV 4.80E-02V` (the level without the factor) reads `4.80E-01V`. So the level goes in
      at the input and is answered at the probe tip. Slower readbacks after a set: `TRA`
      44 to 98 ms, `CPL` on CH3/CH4 245 and 553 ms (the channel switching on). Someone else
      changes the scope while the survey runs (CH3 and CH4 went from off to on, the trigger
      levels of CH2 to CH4 from 0.478 V to 0): comparisons of one run against another mean
      nothing, only read, set, read again
- [x] **Level 4 (2026-12-13): 21 settings changed, read at once, read after 1 s, put back**
      (rows of `table.tsv`; the user says nobody works the scope: it stayed unchanged for
      90 s of watching). Every change was in the answer at once (7 to 9 ms for most; `MSIZ`
      115 ms, `CPL` 99, `TRA` 173, `VDIV` 80 to 169, `INVS` 60, `TDIV` 71, `TRCP` 38 ms) and
      the same a second later: nothing needs a wait to settle, but the first read can take
      that long. Rounding: `OFST` on CH3 at 10 V/div: 0.5 V → 0.6 V, 0.1234 V → 0.2 V
      (a step of vdiv/50 = 0.2 V); `VDIV` 1.5 V and 2 V taken as sent (CH2 sits at 0.97 V:
      the volts/div is continuous, not 1-2-5); `TRDL` −1 ms and 0 taken; `TRLV` of CH3 at
      10 V/div: 0.048 V (×10 for the probe) → 0.40 V (a step of vdiv/25 at the tip)
      - **A trigger setting of a channel makes that channel the trigger source**:
        `C3:TRLV 4.80E-02V` turned `TRSE?` into `…SR,C3…`, and `C2:TRCP DC` did the same in
        level 3. **`Cn:TRLV?` answers the level of the present source whatever `n` is** (all
        four read 0.40 together), each channel keeps its own level. That explains the odd
        readings of levels 1 and 3. Put back with `TRSE EDGE,SR,C1,HT,OFF`
      - A channel's other settings (`ATTN`, `CPL`, `OFST`, `SKEW`, `VDIV`) seem to switch
        a channel on: CH3 and CH4 were off at level 1 and on at level 3 after the sets
        (`TRA` readbacks 44 to 98 ms): to be tried alone. Put back with `C3:TRA OFF`
      - Averaging mode ACQW → SAMPLING and back taken at once; `AVGA` 4 and 16 taken
      - Put back: everything except CH3's trigger level (was 0.48 V at the tip, now 0.40,
        one step of that range; CH3 is unused)
- [x] **Level 5 (2026-12-13): acquisition** (`survey.py HOST level5`, a script of its own, not table
      rows; everything put back and read back equal at the end)
      - `SAST?` answers `Trig'd` (running, triggered), `Stop`, `Arm` (waiting; seen with
        NORM, and at 100 ms/div and slower while the screen fills). `INR?` read 8193 every
        time, also straight after being read: **it cannot tell a new capture from an old
        one** (bit 0 is set again at once while running)
      - `STOP` → `SAST Stop`, and `TRMD?` then answers `TRMD STOP`. `ARM` after `STOP` did
        nothing (still `Stop` after 1 s). `TRMD SINGLE` with a triggering signal went to `Stop`
        within 0.6 s (two waveforms after it identical) and `TRMD?` then says `TRMD STOP`, not
        `SINGLE`. `TRMD NORM` `Arm` → `Trig'd` in 1 s; `TRMD AUTO` `Trig'd`
      - Two waveforms of a stopped scope in average mode (16) were not identical; after a
        single in `SAMPLING` they were: a stopped average capture is not fixed
      - Waveforms while running: two fetches differ (0.2 and 0.28 s each, 700000 points
        = 700024 bytes). `WFSU NP,1000` gives 1000 points as 1024 bytes (head 22 + 1000 + 2),
        in 0.08 s; `FP,5000` and `SP,10` set but the number stays 1000 (`SP,10` keeps
        NP 1000: points = NP, not NP/SP); `WFSU SP,1,NP,0,FP,0` is all points again
      - **Memory depth with CH1 and CH2 on: only 7K, 70K, 700K are taken.** `MSIZ 7M`, `14K`,
        `140K`, `1.4M`, `14M` were not applied (`MSIZ?` stayed 700K), no error, no
        silence. The sample rate follows depth and time base: 7K at 500 µs/div = 1 MSa/s,
        70K = 10 MSa/s, 700K = 100 MSa/s; `SANU?` is depth, in the cases seen
      - Time bases at 700K: 1 to 100 µs/div 500 MSa/s (`SANU` 7000, 70000, 700000 points);
        1 ms 50 MSa/s, 10 ms 5, 50 ms 1 MSa/s, 100 ms 500 kSa/s, 500 ms 100 kSa/s, 1 s
        50 kSa/s; `WF?` at all of them 700000 points in 0.2 to 0.5 s even while `SAST` says
        `Arm` (is the end of the record real data? not shown yet)
      - Not yet: CH2 to CH4 and the roll question (level 7), the delay's sign and the trigger
        level against the edge's place (level 6, needs the owner at the screen)
- [x] **Level 6 (2026-12-13): trigger, without anyone at the screen** (`survey.py HOST level6`;
      all put back). The 1 kHz square is 100000 samples a period at 100 MSa/s, the record
      700000 samples = 14 divisions, so the edge's place is known modulo 100000
      - **Delay's sign**: with the level at 1.5 V the first rising edge stood at sample
        350000 (mod: 50000) for `TRDL 0`, 75000 mod for `TRDL 250US`, 25000 for `-250US`,
        60000 for `100US`: only a slope of +1 fits all four, **the trigger edge is at sample
        350000 + TRDL × sample rate**, to the right of the centre for a positive `TRDL`.
        The guide says the opposite ("the time from the trigger event to the horizontal
        centre"); with a periodic signal it cannot be told from the left by whole periods,
        so the owner's look at a non-periodic edge on the screen is still welcome but only
        to confirm. `:TIMebase:DELay?` stays silent (tried once, level 1)
      - **Level against the edge**: with the trigger level at the tip 0.5 to 3.0 V (sent
        divided by the probe factor) the fixed 50 % crossing of the record moved from sample
        +25 to −130 against the centre: the trigger sample is the sample where the level is
        crossed, within a few samples (the three captures of a level differ by up to 10)
      - **Hold-off**: `TRSE EDGE,SR,C1,HT,TI,HV,<t>` is accepted and answered as
        `…HV,1.50E-03s` (a lower-case `s`, other answers have `S`); 1 µs, 1.5 ms, 50 ms and
        1.5 s as sent; 3 s is clamped to 1.5 s (the manual's range 80 ns to 1.5 s); with 1.5 ms
        or 1.5 s `SAST?` said **`Ready`** (a fourth state besides `Trig'd`, `Stop`, `Arm`)
      - **Captures a second** by fetching as fast as possible, auto trigger: 15.3/s at 7K
        (65 ms per fetch, a 7 KB block alone took 30 ms), 13.6/s at 70K; every fetch differed
        from the one before (noise), so each is a new capture
      - No force command in the table; `TRMD AUTO` is the way
- [ ] **Levels** (each ends with the scope still answering and the state as it was):
      0. identity, `*OPC?`, the communication header
      1. every query of the table that only reads, in the manual's order: the whole present
         state (channels, timebase, trigger, acquisition, status, system), each timed
      2. one raw CH1 waveform with the queries that describe it, checked against the signal
         (probe on the calibration output: 1 kHz square, 3 V)
      3. each setting sent with the value it already has, read back
      4. each setting changed alone and put back: what is accepted, rounded, how long it
         takes to settle, what the status queries say afterwards (is there an error queue
         at all: the manual shows none, found out, not assumed)
      5. acquisition: run, stop, single, auto, normal; state polled and timed; how a new
         capture is told from an old one; raw waveforms at several timebases and depths;
         never a second single request while one waits
      6. trigger: level against the edge's place in the samples, the delay's sign
         (`TRDL` and `:TIMebase:DELay`: needs a look at the screen from the owner),
         holdoff, force; round-trip times and captures a second
      7. CH2 to CH4 (the probe moved: the owner), the settings put back
      Without the owner levels 0 to 5 can run, and 6 up to what needs the screen: a stall
      then stops everything until the scope is power-cycled, which is why the order is
      from the least risky
- [ ] Clean the logs (address, serial number), show the owner, keep them in
      `tests/data/scopes/` with a line in the README there; bring
      [SDS1104X-E-remote-test-plan.md](SDS1104X-E-remote-test-plan.md) in line with this
      (session 0 no longer needs the owner; commands only from the manual)

#### Run 81: the manual against the recording, and a second round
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
- [ ] **First a new fake scope**, built from the cleaned recordings of runs 80 and 81 only
      (answers, timing, stalls that happened); the old fake and mock scope are not used.
      It is the thing the driver is tested on, so it comes first
- [ ] A new, thin client for scopes in a new file: the transports and IEEE 488.2 only,
      nothing assumed of any instrument; the old `scpi.rs` is not touched
- [ ] The SDS1104X-E driver beside the old code (the program keeps working in between),
      with every command and rule from the recording in the driver; it claims only the
      surveyed model. On a trait of its own, written for the recording, not fitted to the
      old `CommandSet`
- [ ] Tests of the driver on the new fake: settings, captures, triggers, four channels

#### Run 83: the loop on the real scope
Short remote sessions with the owner: test, read the log, change, test.
- [ ] Settings, triggered captures (delay sign), the window, `--autoset`, four channels, a
      stretch of continuous captures over the internet's delay (timeouts)
- [ ] Each session's log into the fake's data; the driver and its tests follow what the
      scope does, never the manual
- [ ] Done when it passes a live check of everything the window does on a Siglent

#### Run 84: the old ones out
Only when run 83 is done.
- [ ] Old Siglent, Rigol and Hameg drivers, `scpi_scope.rs`, its fake and the scope-facing
      recovery and quirks to `archive/`, with a README: "partly working but generally
      useless", and why; their logs in `tests/data/scopes/` stay
- [ ] `scpi.rs` marked legacy; what the generators, the OWNO-to-OWNO driver and the mock
      scope need of it goes into the instrument layer where it belongs, not bundled with
      SCPI (can be a run of its own)
- [ ] Release notes: Rigol and Hameg unsupported until surveyed (items under "Further
      makes"); CLAUDE.md ("What the Siglent logs show", "What the Rigol log shows", the
      layout), `docs/about.md`, TESTPLAN.md; whether the plan file stays in the repository

### Run 85: deep records and finer converters
- [ ] Fetching more than a screen's worth, where wanted, and how long it may take
      Rigol DS1000Z (run 76; none of it tried by us): only after `:STOP`, in
      `:WAVeform:MODE RAW`, whose preamble may still say 0 points just after the stop;
      250,000 bytes a transfer by the guide, up to 1,000,000 by necobit's notes (more
      comes back empty). `:WAVeform:STARt` out of range hangs firmware SP3 until it is
      switched off: send `STARt 1` first, then `STOP`, then the new `STARt`, never with
      the start beyond the stop, and 1 to 1200 again before `MODE NORMal`
      (`read_the_screen` in `rigol.rs`). The y reference differs from the screen's
- [ ] Samples of more than 8 bits (SDS HD and X Plus, Rigol DHO) through timeline,
      persistence and files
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
      users aren't stuck meanwhile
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

## Tidying the interface: runs 68 to 72
Runs 68 (every setting in one place), 69 (the right panel), 70 (panels that look
alike), 71 (an icon rail of your own) and 72 (movable text on the graphs) are done and
merged ([DONE.md](DONE.md)). The interface was getting messy and was restructured
(user, 2026-12-10) by these rules, which are also in "UI standard" in CLAUDE.md:

- **An option or setting is changed in one place only.** Shortcuts to it (rail icons,
  keys, a menu item that opens or shows something) are not a second place
- General behaviour of the program goes in Settings; what changes how a graph or view
  looks, or steers that feature, goes in the popup of its corner icon

Left over from run 70:
- [ ] Retake the manual's pictures that need the scope, with `tools/docshots.py` (scope
      and generator): only the overview, zoom, spectrum and icon-rail ones show the new
      panels and the gear of run 71

## Other scopes over the LAN (proposed 2026-12-10)
Users run [the scripts in tools/lanscope](tools/lanscope/README.md) and send their
reports. **LAN only** at first: raw socket, VXI-11 and HiSLIP, no USBTMC. The order of
the makes follows the reports that come in; the first one wanted is a Siglent SDS2104X.
We have none of these scopes: a driver is written from the maker's programming guide
and the recorded answers, and tried by its owner. Other projects may be read for facts,
checked against the guide and the reports; nothing is copied from them (user,
2026-12-11). None can
be tried here: the Siglent SDS1204X-E named earlier (user, 2026-12-07) is not at hand
(user, 2026-12-10); the user is looking for a LAN scope to try.

Proposed shape (idea from chat, 2026-12-10): one SCPI scope driver, built like
`mock_scpi.rs`, with a part per command set (Siglent's old, Siglent's new, Rigol, …); a
bespoke `Scope` only for an instrument that speaks no SCPI.

**The first connectivity and functionality test uses the app's interface as it is**
(user, 2026-12-10): CH1 and CH2, today's lists, no new controls. What a scope does not
have is refused with a message. Adapting the interface is the rest of phase 7.

### Runs 73 and 74: a pre-alpha for the testers
Done (2026-12-11, [DONE.md](DONE.md)), released as 0.6.4.
**Changed by the user (2026-12-11):** do not wait for the second round. Split the shared
SCPI part out, write drivers for the scopes the reports allow, and give the owners a
first pre-alpha, to show progress and keep them involved. It need not be perfect. No
driver has seen a waveform sample: what cannot be checked is said to be untried.

Six reports came in (2026-12-10), anonymized in [tests/data/scopes](tests/data/scopes/README.md):
Siglent SDS1104X-E (two), SDS2504X Plus, SDS814X HD, Rigol DS1104Z, Hameg HMO3054.
**Decided with the user (2026-12-11):** Siglent first, its **old** command set (the only
one the X-E answers); a second round from all the owners, to see what comes back; the
traffic log is wanted.

Found in them: the LAN search offers a false port 5025 for the Rigol (its LXI page lists
a bare address under a maker's own interface); the X-E has no LXI page and Siglent's
newer ones list `inst0::SOCKET`; the X Plus answers `TDIV?` without the `TDIV` in front;
the X-E logs an error for `*OPT?`. None holds waveform samples.

Looked up in other projects (2026-12-11, facts only; libsigrok is GPL-3, scopehal
BSD-3). Being listed does not say it works with today's firmware:
- libsigrok lists the SDS1104X-E, SDS2104X (its `siglent-sds` driver, old command set),
  DS1104Z (`rigol-ds`) and HMO3054 (`hameg-hmo`); not the SDS2504X Plus or SDS814X HD
- scopehal's Siglent driver has families for the SDS2000X+ and SDS800X HD and names the
  SDS1104X-E; read it for the newer Siglents. Its Rigol and R&S drivers were not checked
- libsigrok's Siglent driver sends `CHDR OFF` on connecting (answers without the command
  name in front): probably why the X Plus answers `TDIV?` differently. Our driver should
  set it, not rely on how the owner left it
- Siglent, in scopehal: the X-E is on the old set; the X Plus and HD models are driven
  with the new set (`:WAVEFORM:…`, `:TRIGGER:STATUS?`). Commands are spaced 50 ms apart on
  the X-E and X Plus, 5 ms on the HD ones. X Plus firmware up to 1.3.9R6 reports block
  sizes wrongly (a workaround in the driver). The old set asks `SAMPLE_STATUS?` for the
  trigger's state
- Rigol DS1000Z (scopehal; the `ds1054z` Python package, GPL): raw socket on port 5555.
  `:WAV:MODE NORM` gives the screen, 1200 points; `:WAV:PRE?` gives ten values with the
  scaling. A screen that is only partly filled gives fewer points, and which side is
  missing has to be found by moving `:WAV:STAR`
- Also looked at: lxi-tools (BSD-3; screenshots only, knows Siglent, Rigol and
  HMO/RTB by `*IDN?`) and python-ivi (MIT, old; Agilent, Tektronix, Rigol supplies, no
  Siglent), perhaps of use for Keysight and Tektronix

### Run 75: the Siglent SDS1000 and SDS2000 series, from the testers' logs
Done (2026-12-11, [DONE.md](DONE.md)), version 0.6.5. Facts for later runs are in
CLAUDE.md, "What the Siglent logs show". The guides used (Siglent EN02E, EN11D, EN11G,
Rigol's) are in `~/.cache/ownoscope-manuals/`, the testers' logs in
`~/Downloads/scpi logs/` (`scpi-log-0.txt` is the Rigol's).
- [x] Publish 0.6.5 as a pre-release (the user's word, 2026-12-12: after runs 78 and 79): tag `v0.6.5`, then the notes in
      [packaging/notes-0.6.5.md](packaging/notes-0.6.5.md), which each run until then
      adds to; remove that file afterwards
- [x] `scope-info.ps1` version 3 run against a pretend SDS1104X-E and SDS2504X Plus
      (PowerShell 7 on Linux, not Windows' 5.1)

### Run 76: the Rigol DS1000Z and Hameg HMO drivers
Done (2026-12-12, [DONE.md](DONE.md)), still version 0.6.5. Facts for later runs are in
CLAUDE.md, "What the Rigol log shows". The Hameg manuals are in
`~/.cache/ownoscope-manuals/` too.

### After the pre-alpha, as reports and logs come in
Superseded for the Siglent, Rigol and Hameg drivers by runs 80 to 84 (user, 2026-12-12):
nothing is fixed in the old drivers; the items below that say "fix" wait for a new one.
- [x] Second round in the scripts (`--signal`, `-Signal`), tried against a pretend scope
      only (PowerShell 7 on Linux, not Windows' 5.1)
- [ ] Ask the owners to try 0.6.5 with its log on, and to run the second round again
      (script version 4). From the Hameg's owner anything helps: no capture of one is
      known yet
- [ ] Fix what they show up: sample scaling and trigger timing first, then the SCPI
      client, VXI-11, HiSLIP and the LAN search, none of which has met a real scope
- [ ] Finding and opening them: the raw ports other than 5025 (5555, 4000, 3000), and
      what to do when a scope announces nothing (an address typed in, as now)

### Further makes
After run 84 each make needs a survey of its own, like run 80, with an owner (user,
2026-12-12): Rigol DS1000Z and Hameg HMO first, which have no support after run 84.
Only with a report from an owner:
- [ ] Keysight / Agilent
- [ ] Tektronix
- [ ] Rohde & Schwarz (others than the HMO3054), LeCroy, others

Each with: recorded answers as tests, its auto set quirks, a development release for its
owner, and a line in `docs/about.md` saying who tried what.

## Backlog
- [ ] `--scpi-survey`: the survey of run 80 as a tool any owner of a LAN scope can run, if
      that survey delivered something useful (user, 2026-12-12: a run of its own, not part
      of run 80). Read-only queries first, risky ones last, a log to send back
Not in a run; the user picks from here (2026-12-04). Highest priority first, as agreed
so far. Tags: **SW** = software only · **USB** = needs protocol work first.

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
- [ ] SW: scroll to zoom the FFT's bandwidth (asked for by the user, 2026-12-10). The
      scroll wheel over the scope graph changes the timebase, zooming in and out of the
      signal in time; the wheel over the FFT panel should do the same for its frequency
      span, widening and narrowing the band shown. Builds on the spectrum's span setting
      and [zoom FFT](docs/features/spectrum.md#zoom-fft). With it (user, 2026-12-10):
      drag the FFT view left and right when the bandwidth allows it, to move through the
      band and pick out peaks in a busy view: zoomed in to say 1 MHz where the timebase
      allows 10 MHz, the 1 MHz shown can be dragged anywhere within the 10 MHz. Priority
      not yet given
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
- [ ] SW: the OWNO Scope server reports its capabilities (asked for by the user,
      2026-12-10, from a review of run 67; taken out of run 77 by the user, 2026-12-12:
      a scope on the LAN is reached directly). Today `crates/instruments/src/owno_scpi.rs`
      assumes the VDS1022's (a fixed copy, and claims only `OWNO,Scope VDS1022,…`), so
      another scope behind an OWNO Scope's server would not work. With a query for them
      the driver becomes "whatever scope is behind that server", and a second scope
      driver needs nothing new there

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
