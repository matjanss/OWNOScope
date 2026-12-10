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
decoded log and the trigger hunt). Next: **tidying the interface** (runs 68 to 71, asked
for by the user, 2026-12-10), which goes before **other scopes over the LAN** (runs 72
and 73 for a first test, further makes, then the rest of phase 7 of the architecture,
runs 74 to 77).
The Backlog's other items can go between them; the user picks.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Release numbering (user, 2026-12-09): a last-digit release (0.6.1) is an unstable
development release; a minor release (0.6.0) is the "sort of stable and usable" one.

## Tidying the interface: runs 68 to 71
The interface is getting messy and is to be restructured (user, 2026-12-10). The rules,
which also go into "UI standard" in CLAUDE.md:

- **An option or setting is changed in one place only.** Shortcuts to it (rail icons,
  keys, a menu item that opens or shows something) are not a second place
- General behaviour of the program goes in Preferences; what changes how a graph or view
  looks, or steers that feature, goes in the popup of its corner icon

### Run 68: every setting in one place
- [x] The two rules above into CLAUDE.md ("UI standard")
- [x] Parts of the window (inspector, rail, measurements, scrollback strip, readout at
      the pointer) are switched in Preferences only; Tools > Show goes (user's choice,
      2026-12-10). The rail icons stay, as shortcuts
- [x] The XY view gets its own traces, grid, colours and persistence, in its own popup,
      starting from the screen's values for saved settings (user's choice, 2026-12-10).
      "Keep the scope screen dark when light" is in Preferences > Appearance only
- [x] The scrollback panel gets a corner icon at its top left, like the screen, zoom and
      spectrum, and the Preferences section "Scrollback" (keep, memory, clear) moves
      into its popup (user, 2026-12-10)
- [ ] Delay (user, 2026-12-10): the switch in the measurements popup is the only one.
      Off, the delay section of the panel below the screen is gone altogether; the switch
      before "Delay" there goes, and the lone "Delay" switch shown while it is off
      (`bottom_panel` and `delay_line`, `src/app/readouts.rs`)
- [ ] A **Reset UI** button in Preferences that puts every setting of the interface back
      to its default, the places of dragged readout boxes among them (user, 2026-12-10). Only the
      interface: how the program looks and where things are, not the scope's settings,
      calibration, firmware or the source (confirmed by the user).
      It takes the place of "Reset the window preferences" in About. Run 71's boxes and
      run 70's rail join it as they are built
- [ ] **Layout files apart from setup files** (user, 2026-12-10). **Save layout…** (Save
      menu) and **Load layout…** (Open menu): everything about how the interface looks and
      where things are, the same set Reset UI puts back (theme and open tool windows too,
      which a setup does not carry today). **Save setup… / Load setup…** keep only the
      measurement settings and leave the layout alone, also when reading older setup files
      that hold one. Run 70's rail and run 71's box places join the layout as built
- [ ] **Reset setup** (user, 2026-12-10), the counterpart of Reset UI: everything a setup
      file holds back to its default (channels, timebase, trigger, cursors, math,
      decoders, measurements, the analysis tools' settings); the layout, calibration,
      firmware, source and saved files stay. In the menus next to Save setup… and Load
      setup…, not in Preferences; asks to confirm first. An entry for run 70's rail
- [ ] Go through every control for other settings that can be changed in two places or
      sit on the wrong side of the second rule (seen: source and window are shared by
      the spectrum's popup and the spectrogram; "Calibration…" is in Tools and in
      Preferences > Scope connection); show the user the list before changing those
- [ ] Settings inside view windows (user, 2026-12-10): in the Spectrogram only Flat/3D
      and the channel stay above the picture, the rest moves into its corner popup. The
      other view windows get the same check: show the user what would stay in each
- [ ] A test that holds the rule where it can; manual pages and pictures

Settled with the user at the start (2026-12-10), on branch `feature/run68`:
- Scrollback settings while there is no strip: **Scrollback settings** in Tools shows
  the strip and opens its popup; with Keep = Nothing the strip is a thin line with the
  icon and "Scrollback off"
- The Spectrogram gets its own channel and window function (saved settings start from
  the spectrum's)
- The decoder protocol is picked in the Decode settings only; the software trigger and
  Search show its name and a button that opens them
- Of the other view windows only Bode changes: source, Sweep/Stop/Clear stay above the
  graph, the rest goes to a corner popup
- The roll mode notice's "Keep everything" becomes **Scrollback settings**, opening the
  popup
- Layout (Save layout, Reset UI): the graphs' look (traces, grid, colours, persistence,
  split, spectrogram colours and 3D view) and what is open (FFT, XY, zoom, tool
  windows). Analysis settings are setup. Behaviour (Run starts in Auto, identify,
  crosstalk, keep awake, scrollback keep and memory), language and folder are in
  neither file, and Reset UI leaves them

### Run 69: the right panel
Four cards, with four channels and a signal generator to come, do not fit (user,
2026-12-10; agreed the same day).

- [ ] One **Channels** card, a row per channel (switch, number, V/div, coupling, "…"),
      only the selected one opened (probe, filter, position). Built for four rows, two
      shown now
- [ ] The Timebase and Trigger cards fold to one line that still says how they stand
      ("200 µs · 2.5 MS/s", "CH1 ↑ 1.60 V · Auto"); the generator's card will too, when
      it comes
- [ ] Cursors and math move out of the panel into a corner icon of the scope graph (a
      function sign), decoding into another; each lit while its feature is on. Their
      popups can be dragged aside and stay open until closed, as thresholds are set
      while watching the trace. The decoded **List** stays a window of its own, opened
      from the decode popup. The tabs "Cursors & Math" and "Decode" go
- [ ] Tests (nothing widens the panel; it fits a 1360×820 window), manual and pictures

To settle at the start: a collapse arrow on the panel's edge to hide and bring back the
whole panel (proposed).

### Run 70: an icon rail of your own
- [ ] Preferences > Appearance gets two tabs, **Look** and **Icon rail** (user's choice,
      2026-12-10). In the second: add and remove shortcuts, put them in order, back to
      the standard rail; saved with the settings
- [ ] Everything that can have a shortcut in one table (icon, name, hint, action), used
      by the rail, the tab and the Tools menu: today's views and tool windows, every
      part of the window that can be hidden (the readout at the pointer too), the
      Preferences window, every item of the Open (File) menu and of the Save menu (the
      user's list, 2026-12-10), Self-test and Calibration; a fitting icon for each
- [ ] The Tools menu in logical groups (user, 2026-12-10: Claude chooses them), and no
      "…" after the name of a view, window or feature there (translations too)
- [ ] Icons (user, 2026-12-10): a gear for the program's settings (today the same sliders
      as the graphs' corner icons); an own icon for each tool (Mask test and Trigger hunt
      share the target, Decoded log and Measurements the table)
- [ ] One name, "Settings", for the window called "Preferences" and its button
      "Settings…" (user, 2026-12-10): window, manual and translations
- [ ] Manual page and pictures

To settle at the start: separators on the rail as entries that can be added and moved
(today's groups have lines between them); whether the Help menu's items and the top
bar's actions (Run, Single, Auto set, Identify) get entries too.

### Run 71: movable text on the graphs
- [ ] Every box of text on a graph that can be switched on and off, of any colour, can be
      dragged elsewhere: scope screen, zoom, XY, spectrum, scrollback strip and the
      views in their own windows (user, 2026-12-10; coloured boxes and the DEMO and
      warning tags included). Not graph markers, axis numbers or grid labels. Like
      today's spectrum quality box: the place is kept as parts of the graph's size, a
      double click puts it back, and a box stays inside its graph
- [ ] One piece in `ui_kit` or beside `overlay_box` (`src/app/screen.rs`) for all of
      them; "put all text back" in each graph's popup; dragging a box must not move a
      cursor, trigger or trace under it
- [ ] Cursors set on the scope graph show in the zoom window too, at the same times and
      levels, to its scale (user, 2026-12-10)
- [ ] Tests, manual page

## Other scopes over the LAN (proposed 2026-12-10, not yet agreed in detail)
Users run [the scripts in tools/lanscope](tools/lanscope/README.md) and send their
reports. **LAN only** at first: raw socket, VXI-11 and HiSLIP, no USBTMC. The order of
the makes follows the reports that come in; the first one wanted is a Siglent SDS2104X.
We have none of these scopes: a driver is written from the maker's programming guide
and the recorded answers (nothing from other projects), and tried by its owner. None can
be tried here: the Siglent SDS1204X-E named earlier (user, 2026-12-07) is not at hand
(user, 2026-12-10); the user is looking for a LAN scope to try.

Proposed shape (idea from chat, 2026-12-10): one SCPI scope driver, built like
`mock_scpi.rs`, with a part per command set (Siglent's old, Siglent's new, Rigol, …); a
bespoke `Scope` only for an instrument that speaks no SCPI.

**The first connectivity and functionality test uses the app's interface as it is**
(user, 2026-12-10): CH1 and CH2, today's lists, no new controls. What a scope does not
have is refused with a message. Adapting the interface is the rest of phase 7.

### Run 72: first contact and working at a distance
- [ ] Read the reports: a table of make, model, firmware, open ports, transports that
      answered and command set; fetch each maker's programming guide; fix what the
      scripts got wrong (the PowerShell one has never been run)
- [ ] Fix what real instruments show up in the SCPI client, VXI-11, HiSLIP and the LAN
      search: none has met a real one
- [ ] Finding and opening them: the raw ports other than 5025 (5555, 4000, 3000), and
      what to do when a scope announces nothing (an address typed in, as now)
- [ ] A log of the SCPI traffic to a file (a switch in the window and on the command
      line), so that a tester can send what happened
- [ ] A fake scope that answers from a report or log, for tests without the instrument
- [ ] A second round for the testers, once the guides are read: what the reports cannot
      show. A known signal (the probe compensation output) on CH1, then the settings and
      a whole waveform, to check scaling, offset and trigger place. It sets things, so it
      says so and puts them back

### Run 73: the SCPI scope driver and the first make
- [ ] The shared driver: claims by `*IDN?`, a table of capabilities per model, settings
      to commands, read back as the scope rounded them, changes made on the scope itself,
      the error queue where it has one
- [ ] Capture: Run, Stop, Single, Force; a screen's worth of points (not the whole deep
      memory) as a binary block, scaled to volts; edge trigger
- [ ] The first command set (SDS2104X) behind the standard interface: CH1 and CH2, its
      steps mapped to the nearest of the program's lists; tests on its recorded answers
- [ ] A development release for the testers, with the manual's page on LAN scopes saying
      what is untried

### Further makes, as reports come in
After run 73, behind the same standard interface. One command set a run, or two small
ones, in the order the reports ask for:
- [ ] Siglent's other command set (old or new, whichever run 73 did not do)
- [ ] Rigol
- [ ] Keysight / Agilent
- [ ] Tektronix
- [ ] Rohde & Schwarz / Hameg, LeCroy, others: only with a report from an owner

Each with: recorded answers as tests, its auto set quirks, a development release for its
owner, and a line in `docs/about.md` saying who tried what.

### The rest of phase 7: runs 74 to 77
The interface and the core adapting to what a scope has.

#### Run 74: lists and controls from the scope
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

#### Run 75: more than two channels, core and instruments
- [ ] As many channels as `Capabilities` says (four first) in settings, setups, frames,
      the engine, stores, analysis, trigger, math, decoders and files; saved settings and
      captures of two channels still read; the recorded command lists and sessions
      unchanged

#### Run 76: more than two channels, window and other front ends
- [ ] Inspector, screen, split panes, readings, colours, views, SCPI server, MCP,
      command line, exports and report; translations; pictures of the window

#### Run 77: deep records and finer converters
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
