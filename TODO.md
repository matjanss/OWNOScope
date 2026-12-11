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
decoded log and the trigger hunt). The interface was tidied in runs 68 to 72. Next:
**other scopes over the LAN** (the
pre-alpha of runs 73 and 74 is out: **run 75, the Siglent drivers made right from the
testers' logs, comes first** (user, 2026-12-11), then further makes, then the rest of phase 7 of the architecture,
runs 76 to 79).
The Backlog's other items can go between them; the user picks.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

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
**Next up, ahead of everything else** (user, 2026-12-11). Covers **the whole SDS1000 and
SDS2000 series** (user, 2026-12-11: "the 1000 and 2000 series", not only the models in
the reports), whichever command set each speaks. **The tested ones come first** (user,
2026-12-11: "at least the scopes we had people test"): SDS1104X-E (two reports and
`scpi-log-1.txt`), SDS1204X-E (`scpi-log-2.txt`), SDS2504X Plus (a report, old and new
set answered, no log), and with it the SDS814X HD (800 series, but the same new set; a
partial report). The rest of the two series after them: the old set (`siglent_old.rs`; today
`Family::of` takes only SDS1…X-E and SDS2…X) and the new one (`siglent_new.rs`). First
make the list of the models, their firmware generations and which set, divisions
across, converter bits and channel counts each has. The ones known so far: SDS1000X,
SDS1000X+, SDS1000X-S, SDS1000X-E, SDS1000X-U, SDS1000CML/CML+/CNL/CNL+/DL/DL+ (libsigrok: 18
divisions across, a different "non-SPO" protocol), SDS1000X HD (12-bit, check), SDS2000,
SDS2000X, SDS2000X-E, SDS2000X Plus, SDS2000X HD. Some have 2 channels, some 4, and some
16 digital (MSO): only CH1 and CH2 for now. Where a model has no report and no log, it
is claimed only when the guide and other projects agree on its command set, and it is
called untried. The user's words: "Do a deep study and try
really hard to make the siglent 1000 and 2000 drivers as good as you can. Use any and
all sources of information. **Make your own decisions, don't ask me.**" So this run is
not discussed item by item first: study, decide, build, and write down why.

Sources, all for facts only (nothing copied; CLAUDE.md "Other projects' code"):
- **The testers' logs** (traffic logs of 0.6.4, `--scpi-log`), in `~/Downloads/scpi logs/`
  (not in the repository yet: item 1 anonymizes them into `tests/data/scopes/`):
  `scpi-log-1.txt` SDS1104X-E fw 8.1.6.1.35R2 over VXI-11 from Linux (13,543 lines,
  514 s); `scpi-log-2.txt` SDS1204X-E fw 8.1.6.1.26 over VXI-11 from Windows (2,433
  lines). (`scpi-log-0.txt` is a Rigol DS1104Z, for the Rigol run in the Backlog.)
- **Programming guides**, downloaded with their text (`pdftotext -layout`) to
  `~/.cache/ownoscope-manuals/` (outside the repository: Siglent's and Rigol's copyright):
  Siglent's "Digital Oscilloscopes Series Programming Guide" RC01020-E01C (old set,
  names SDS1000X-E and SDS2000X). Still to fetch: Siglent's newer "SDS Series
  Programming Guide" (EN11, the new set, about 757 pages), and the SDS1000X-E/SDS2000X-E
  specific guide if one exists in English
- scopehal `SiglentSCPIOscilloscope.cpp` (BSD-3), libsigrok `siglent-sds` (GPL-3),
  pyvisa-py `tcpip.py` (MIT), the lab-mcp SDS1104X-E driver (risqyy/lab-mcp PR 22, tried
  on real hardware), dannas' SDS1104X-E gist, Toronto's `siglent_muon_read_times.py`;
  search further (EEVblog threads, Siglent's application notes, other Python drivers)

What the logs show (2026-12-11):
- Both ran the Auto sweep: `INR?`, `ARM`, then `INR?` every ~60 ms; once the Auto wait
  passed, `FRTR` **before every poll** (every ~110 ms). After `ARM` the first `INR?`
  gives 8192 (bit 13, trigger ready); a real trigger then gives 8193 at once. With no
  trigger (the level was off the signal), `FRTR` sent 95 to 260 times gave nothing
  for 12 to 30 s; then 8192 came again and 8193 just after. Not understood: whether
  `FRTR` is ignored in that state, or each one restarts the acquisition so it never
  gets ready. log-1 ended stuck for 470 s on 0s, then "send: no answer in time"
- After a stale 8193 (read straight after `ARM`), `C1:WF? DAT2` answered
  `DAT2,#9000000000` and a line feed: an empty block, which our driver takes as fatal
- log-2 sent `C1:TRA OFF` and `C2:TRA OFF` (both off) and read both back ON: the scope
  seems to keep one channel on, or refuses both off
- Waveforms themselves came: `WFSU SP,500,NP,5000,FP,500000` then 5,017-byte blocks
  (`DAT2,#9000005000`, samples, two line feeds); `SANU? C1` 3.5E6 at 500 µs/div and 1.4E6
  at 200 µs/div; `SARA?` 5.00E+08. These are the first real samples: check the scaling
  (25 codes a division) and the trigger position against them
- Each command or question took ~50 ms (our 50 ms pause plus VXI-11): an apply is ~1 s

What the other sources say:
- The guide: `ARM` changes the acquisition state from "stopped" to "single"; `FRTR`
  "causes the instrument to make one acquisition", examples `TRMD SINGLE;ARM;FRTR` and
  `TRMD STOP;ARM;FRTR`; `INR?` reads and clears, only bits 0 (new signal acquired) and
  13 (trigger is ready) supported; `SAST?` answers e.g. `SAST Trig'd`; `WAIT` waits for
  the trigger after `ARM`; `MSIZ` 7K…14M ("suitable for SPO models"); `TRA`
- scopehal (old set): `STOP` then `TRIG_MODE SINGLE` to arm, `SAMPLE_STATUS?` to poll
  ("Arm"/"Ready" running; "Stop"/"FStop" after arming = triggered), forces with
  `TRIG_MODE SINGLE` again, never `ARM`/`INR?`/`FRTR`; reads `C<n>:WF? DAT2` and then
  the two trailing line feeds; memory set to 14K ("less data on the network"), and
  "we can not change memory size in Run/Stop mode" (`TRIG_MODE AUTO` first); spaces
  commands 50 ms on the X-E and X Plus. New set: `:TRIGGER:STOP`, `:TRIGGER:MODE SINGLE`,
  `:TRIGGER:STATUS?`, paging with `:WAV:MAXP?`/`:WAVEFORM:START`; X Plus firmware up to
  1.3.9R6 gives the block length in samples, not bytes; "`:ACQUIRE:MDEPTH` can
  sometimes return incorrect values"
- lab-mcp (SDS1104X-E fw 8.3.6.1.37R17, USB, on hardware): `ARM` starts a single
  acquisition; after `STOP`, `TRMD?` says STOP; **a second `TRMD SINGLE` stops the
  acquisition and `SAST?` then gets no answer**: send SINGLE once, read `TRMD?` before
  `SAST?`. Waveforms beyond the screen give codes of about ±120. Trigger delays within
  one sample. Closes the connection after a timeout or a broken block
- libsigrok: `CHDR OFF`, `WFSU SP,0,TYPE,1`, `ACQW SAMPLING`; 14 divisions across
- So scopehal's way of forcing contradicts lab-mcp's finding: do not depend on either
  firmware's behaviour; find a cycle that works whichever is true, and log enough
  (`TRMD?`, `SAST?` at each step) that the next log settles it

Items (commit each; the run's branch `run-75`):
- [ ] The two Siglent logs, anonymized like the reports (address, serial), into
      `tests/data/scopes/`; a fake that replays them, and tests that show today's
      faults (the force storm, the stall, the empty block, both channels off)
- [ ] The capture cycle of the old set rewritten from the study: arming, the trigger
      state, forcing (once, and only when ready), a deadline that re-arms rather than
      waits for ever, an empty or broken block retried, stale state cleared; the same
      care in the shared loop (`scpi_scope.rs` `poll`) for every family
- [ ] Channels, scaling and timing checked against the real samples in the logs (codes,
      offset, the screen's 14 divisions, `TRDL`, `WFSU`); at least one channel kept on,
      and the window shown what the scope took
- [ ] The SDS2000X Plus (new set) reviewed and corrected the same way, from the guide, the
      report `siglent-sds2504x-plus.txt` and scopehal's facts (status strings, paging,
      the block length quirk)
- [ ] Questions for the owners: a third round in `tools/lanscope` (or `--scpi-query`
      lines) asking `TRMD?`, `SAST?`, `INR?` around `ARM` and `FRTR`, so that what this
      run decided is checked on their firmware
- [ ] Manual, `docs/about.md`, TESTPLAN.md; release 0.6.5 as a pre-release for the
      owners

### After the pre-alpha, as reports and logs come in
- [x] Second round in the scripts (`--signal`, `-Signal`), tried against a pretend scope
      only (PowerShell 7 on Linux, not Windows' 5.1)
- [ ] Ask the owners to try the pre-alpha with its log on, and to run the second round
- [ ] Fix what they show up: sample scaling and trigger timing first, then the SCPI
      client, VXI-11, HiSLIP and the LAN search, none of which has met a real scope
- [ ] Finding and opening them: the raw ports other than 5025 (5555, 4000, 3000), and
      what to do when a scope announces nothing (an address typed in, as now)

### Further makes
Behind the same shared driver, only with a report from an owner:
- [ ] Keysight / Agilent
- [ ] Tektronix
- [ ] Rohde & Schwarz (others than the HMO3054), LeCroy, others

Each with: recorded answers as tests, its auto set quirks, a development release for its
owner, and a line in `docs/about.md` saying who tried what.

### The rest of phase 7: runs 76 to 79
The interface and the core adapting to what a scope has.

#### Run 76: lists and controls from the scope
- [ ] Volts per division, timebases, record length and offset limits from
      `Capabilities` instead of the fixed lists (`VDIV`, `TDIV` in
      `crates/core/src/settings.rs`); saved settings of one scope taken sensibly to another
- [ ] Controls greyed or hidden by capability (gapless streaming, roll, peak detect,
      multi port, calibration, firmware, trigger kinds); auto set and auto ranging with
      the scope's own lists, switched off where the capture rate cannot carry them
- [ ] SW: the OWNO Scope server reports its capabilities (asked for by the user,
      2026-12-10, from a review of run 67). Today `crates/instruments/src/owno_scpi.rs`
      assumes the VDS1022's (a fixed copy, and claims only `OWNO,Scope VDS1022,…`), so
      another scope behind an OWNO Scope's server would not work. With a query for them
      the driver becomes "whatever scope is behind that server", and a second scope
      driver needs nothing new there

#### Run 77: more than two channels, core and instruments
- [ ] As many channels as `Capabilities` says (four first) in settings, setups, frames,
      the engine, stores, analysis, trigger, math, decoders and files; saved settings and
      captures of two channels still read; the recorded command lists and sessions
      unchanged

#### Run 78: more than two channels, window and other front ends
- [ ] Inspector, screen, split panes, readings, colours, views, SCPI server, MCP,
      command line, exports and report; translations; pictures of the window

#### Run 79: deep records and finer converters
- [ ] Fetching more than a screen's worth, where wanted, and how long it may take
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

## Backlog
Not in a run; the user picks from here (2026-12-04). Highest priority first, as agreed
so far. Tags: **SW** = software only · **USB** = needs protocol work first.

- [ ] **The Rigol DS1000Z driver from its tester's log** (planned 2026-12-11, after run
      75; sources as listed there, plus `scpi-log-0.txt`, DS1104Z fw 00.04.04.SP3, raw
      socket 5555 and VXI-11). The log: the capture cycle (`:SINGle`, `:TRIGger:STATus?`
      RUN then WAIT, `:TFORce`, 1,200 screen points a channel) worked over the raw socket
      without a fault; over VXI-11 five 5 s timeouts, each on the question right after
      `*OPC?` (`SYST:ERR?`) or `:TFORce` (`:TRIGger:STATus?`), then a reconnect.
      GPIB-MCP issue 186 (DS1104Z fw SP2, VXI-11): a read that times out can leave the
      link dead; a new link then answers one question late (a stale reply) until a
      device clear; do not resend the command. Users: VXI-11 is far slower than the raw
      socket. Rigol's guide: RAW reads only after `:STOP`, at most 250,000 bytes a
      transfer; the necobit project: an out-of-range `:WAV:STAR` hangs SP3 until a power
      cycle. To do: prefer the raw port 5555 when it answers; on VXI-11 a new link and a
      device clear after a timeout, late replies dropped, nothing resent (with a fake
      link that gives a stale reply); pace after `*OPC?` and `:TFORce`; a partly filled
      screen; RAW reads prepared for run 79
- [ ] **Review of the other SCPI drivers** (planned 2026-12-11): `hameg.rs`, `scpi.rs`
      and `vxi11.rs` against the guides and reports, for what run 75 finds (forcing once,
      deadlines, empty blocks, stale replies after a reconnect). No logs of these yet:
      what is changed stays untried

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
