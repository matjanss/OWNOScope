# OWNO Scope — done

Finished runs and items, moved here from [TODO.md](TODO.md), which explains the tags.
What is still to be tried is under "Your tests" in [TESTPLAN.md](TESTPLAN.md).

## Runs 78 and 79: more than two channels (2026-12-12, branch `run-78`)
Asked by the user: do both, choose what is recommended, release 0.6.5 after.
`MAX_CHANNELS` (4, in `ownoscope-instruments`) gives room; the scope's `Capabilities`
say how many are in use (`Settings::channels()`, `Limits::channels()`).
- [x] Core: `Settings::ch`, `Frame`, timeline, live reading, persistence, averaging,
      filters (a thread for each long channel), analysis, auto set (crosstalk from the
      biggest other channel), auto range, self-test, search, export, files; saved settings,
      captures and setups of two channels still read (`settings::read_list`, `padded`);
      recorded commands and sessions unchanged
- [x] Instruments: the mock scope with four inputs (`MockDriver::four_channels`), channel
      count of Siglent, Rigol and Hameg from the model number; the OWNO server's block holds
      any number of channels, the old two-channel one still parses
- [x] Window: channel cards two to a row, four colours (light and dark), panes for each
      channel and the math beside any of them, readings, persistence and phosphor per
      channel, trigger source row, keys 3 and 4, spectrum and other views' source pickers,
      translations
- [x] SCPI server `:CHANnel3` and up, channel names checked against the scope's count; the
      command line and the report go by the channels there are
- [x] `OWNOSCOPE_DEMO_CHANNELS=4`: the demo with four inputs, for pictures and for trying

## Run 77: lists and controls from the scope (2026-12-12, branch `run-77`)
Agreed with the user before it: whole features a scope lacks are hidden, single choices
greyed with the reason; another scope gets the nearest it has; our own auto set
everywhere; auto range off where captures come too slowly; the VDS1022's lists while no
scope is there. The server telling its capabilities was taken out by the user (Backlog).
- [x] Volts and seconds per division are numbers in the settings, with the limits of the
      scope that is open (`crates/core/src/limits.rs`); files and saved settings of before
      are read; commands sent to the VDS1022 and recorded sessions unchanged
- [x] Lists of the Siglents, the Rigol and the Hameg from their guides, instead of the
      VDS1022's
- [x] Coupling, trigger kinds, alternate and external trigger, peak detect greyed;
      calibration, firmware, multi port hidden; recording and the decoded log say why not;
      SCPI commands for what is not there refused
- [x] Auto range goes off with a message under five captures a second (`autorange::Pace`)
- [x] An opened file's view stays as saved, whatever scope is there

## Run 76: the Rigol DS1000Z and Hameg HMO drivers (2026-12-12, branch `run-76`)
Asked by the user: use every source, ask nothing. Read for facts only: Rigol's and Hameg's
programming guides, the HMO3000 user manual, libsigrok, scopehal, `ds1054z`, necobit's
DS1054Z notes, three MCP servers for the DS1000Z, GPIB-MCP's issues 181 and 186, a QCoDeS
HMO3524 driver. **No real scope has been tried since.**
- [x] The owner's DS1104Z log, anonymized and cut down, as tests: volts, time, trigger level
      (with the probe factor) and the trigger's place were right in 0.6.4
- [x] Why it stalled over VXI-11: `SYST:ERR?` after a trigger level off the screen (4 of 4,
      against 0 of 9 within it). Levels and offsets are kept within range for every make,
      and the Rigol is not asked for errors. A fifth stall, after `:TFORce`, has no cause
- [x] After a timeout: a new VXI-11 link with a device clear, late answers dropped up to the
      instrument's own name, nothing sent again; a raw socket is closed with a reset
- [x] Port 5555 tried for an address alone, and a Rigol's raw socket before VXI-11
- [x] Rigol: trigger on a hidden channel, samples given twice, partly filled screens, rests
      after settings, `*OPC?` and `:TFORce`; what RAW reads need is noted at run 80
- [x] Hameg: `COMPlete` is finished, `STOP` is not yet; `BREak` before arming anew; options
      that change the samples off; offset limits; a recognised probe's trigger level; the
      signs of position and offset read from the first capture
- [x] `tools/lanscope` version 4: the same questions for the Rigol and the Hameg; both
      scripts tried against pretend scopes (PowerShell 7 on Linux)
- [x] The whole program against a pretend DS1104Z that leaves a question unanswered; manual,
      test plan, notes of 0.6.5

## Run 75: the Siglent SDS1000 and SDS2000 series, from the testers' logs (2026-12-11, branch `run-75`)
Asked by the user: use every source, decide alone. Read for facts only: Siglent's guides
EN02E (old commands), EN11D and EN11G (new ones), scopehal, libsigrok, the lab-mcp
driver, Toronto's muon script. **No real scope has been tried since.**
- [x] Two owners' logs (SDS1104X-E, SDS1204X-E), anonymized; a simulated X-E with their
      faults in the tests
- [x] Why they stalled: the trigger level was sent times the probe factor, which the scope
      multiplies again, so it was off the screen; then `FRTR` at every poll. The level is
      read back now; a force is `TRMD AUTO`, at most three times before arming anew; empty
      blocks and timeouts are tried again
- [x] Samples scaled as in the logs; one channel stays on; the way the trigger delay
      counts is told from the first triggered captures
- [x] The new set: arming, forcing, 16-bit samples on HD models, depth 10k or 20k, the X
      Plus from firmware 1.3.5R3; which models speak which set
- [x] `tools/lanscope` version 3: states around arming and forcing, level, channels (the
      PowerShell one tried with PowerShell 7 on Linux)
- [x] Manual, test plan, version 0.6.5 (not published yet)

## Run 74: the newer Siglents and the pre-alpha, release 0.6.4 (2026-12-11)
Agreed with the user before it: the SDS2000X Plus and SDS800X HD **and the other models
with the new commands**; memory depth set small; the window asks about the log the first
time an untried driver connects; merge and publish. The user was away for the rest.
**No real scope has been tried.**
- [x] Siglent's new command set (`scpi_scope/siglent_new.rs`), scaled by the waveform's
      description; 12 bits fetched as bytes; 50 ms between commands but on HD models
- [x] SDS2104X and other SDS2000X by the old set, a guess
- [x] `Scope::untried` and the question about the traffic log (`app/log_question.rs`)
- [x] Manual, `about.md`, development release

## Run 73: the shared SCPI scope driver, Rigol and Hameg (2026-12-11)
Agreed with the user before it: as listed; the log with the first few waveforms in full;
the Rigol's screen points rather than its deep memory; the owner's settings are
overwritten, with a warning. **No real scope has been tried.**
- [x] One driver for other makes (`crates/instruments/src/scpi_scope.rs`) with a command
      set per family; the Siglent experiment is its first. A setting a scope has not got
      is named in the status and the scope kept (before, it was opened again and again)
- [x] The traffic log (**Settings → Scope connection**, `--scpi-log`)
- [x] Rigol DS1000Z / MSO1000Z; the LAN search no longer offers a port 5025 from a bare
      address on an LXI page
- [x] Hameg / R&S HMO
- [x] A fake scope per command set, from the owners' reports

## Run 72 (2026-12-11, branch `feature/run72`; merged at the user's word)

Movable text on the graphs.

- [x] Boxes of text on the graphs can be dragged elsewhere (user, 2026-12-10), kept as
      parts of the graph's (on a split screen the pane's) size, a double click puts one
      back. Agreed 2026-12-11: **all boxes except the rows along the top of the scope
      screen** (scales, time/div, time, capture number, DEMO and warning tags) and axis
      labels
- [x] One piece for all of them (`src/app/text_boxes.rs`); "Put all text back" in each
      graph's popup; dragging a box moves nothing under it
- [x] Cursors of the scope graph also in the zoom window, movable there too (agreed
      2026-12-11)
- [x] **Parts of the window** is gone: settings panel and tool icons under Appearance →
      Look, measurements and scrollback strip in the Tools menu (user, 2026-12-11)
- [x] Tests, manual page

## Run 71 (2026-12-11, branch `feature/run71`; merged at the user's word)
An icon rail of your own.
- [x] Settings > Appearance has two tabs, **Look** and **Icon rail**: add and remove
      shortcuts, drag them or move them with arrows, **Standard rail**; part of the layout
- [x] One table of everything that can have a shortcut (`src/app/shortcuts.rs`), used by
      the rail, the tab and the Tools, Open, Save and Help menus; the top bar's actions
      and the Help items too; separators are entries; one **Export** entry
- [x] The Tools menu in groups by what the tools are for, names without "…"
- [x] A gear for the program's settings; an own icon for each tool
- [x] "Preferences" is now called "Settings"
- [x] The readout at the pointer is switched in the screen settings popup only
- [x] Manual page; the overview, spectrum, zoom and icon-rail pictures

Seen in tests and pictures of the demo signal, not on the scope; which of "Your tests"
the user went through was not said.

## Run 70 (2026-12-10, branch `feature/run70`; merged as the user found it)
Panels that look alike.
- [x] Each graph is its own rounded panel (the graph is the panel, no box around it);
      the scrollback and the measurements are cards of the same width
- [x] Every panel but the scope graph's closes with an × in its top right corner
- [x] A graph's settings icon is in the same place on every one
- [x] The spectrum's axis numbers are inside the graph
- [x] Zoom, spectrum and the scrollback strip share the scope grid's edges; XY stays
      square, centred (user's choices, 2026-12-10)
- [x] Manual page; the overview, zoom and spectrum pictures (the rest are still to be
      retaken, TODO.md)

Seen in tests and pictures of the demo signal, not on the scope.

## Run 69 (2026-12-10, branch `feature/run69`; tried by the user, merged)
The right panel.
- [x] The channel cards fold together, by an arrow at the bottom, to switch, V/div and
      coupling (AC, DC, GND). With four channels, each row of two cards is to fold by
      itself. A single Channels card with a row per channel was built first and not
      liked (user, 2026-12-10)
- [x] The Timebase and Trigger cards fold to one line that still says how they stand
- [x] Cursors and math, and decoding, are small floating windows opened from corner
      icons of the scope graph, lit while their feature is on; the panel's tabs are gone
- [x] Fixed from run 68: **Decode settings** did nothing with Decode switched off
- [x] An arrow on the panel's edge hides and brings back the whole panel

Folding is by hand and open at first; the other corner popups stayed as they were
(user's choices, 2026-12-10). Tried in tests, with the demo signal and in the manual's
pictures on the scope; which of "Your tests" the user went through was not said.

## Run 68 (2026-12-10, branch `feature/run68`; tried and accepted by the user, merged)
Every setting in one place. The two rules are in CLAUDE.md ("UI standard"); a test
(`src/app/files.rs`) fails when two files of the window edit the same setting.
- [x] Parts of the window are switched in Preferences only; Tools > Show is gone
- [x] The XY view has its own traces, grid, colour and persistence (saved settings
      start from the screen's); the dark screen switch is in Preferences only
- [x] The scrollback's settings are in a corner icon on its strip; the Preferences
      section is gone. With nothing kept a thin line keeps the icon; Tools has
      "Scrollback settings"; the roll mode notice opens them too
- [x] The delay is switched in the measurements popup only
- [x] Reset UI, Save/Load layout apart from Save/Load setup, and Reset setup (asks
      first). Every saved setting is listed as layout, setup or preference
- [x] The Spectrogram has its own channel and window function; all but Flat/3D and the
      channel are in its popup
- [x] Bode's sweep setup is in a popup on the gain chart
- [x] The decoder protocol is picked in the Decode settings only; the software trigger
      and Search name it and open them. The trigger's "Show" box (a second Decode
      switch) is gone

Choices were the user's (2026-12-10). "Calibration…" stays in both Tools and
Preferences: it only opens a window. Tried in tests, with the demo signal and on the
scope (bench 178 of 178; clicking through it is under "Your tests").

## Run 67 (2026-12-10, branch `run67`; release 0.6.2)
- [x] **One OWNO Scope drives another's VDS1022 over the network**
      (`crates/instruments/src/owno_scpi.rs`; the server's `:SETup` and `:CAPTure:NEXT?`).
      Discussed 2026-12-10: full control, commands added to our server rather than
      mapped from the existing ones, tested here and with a test machine as the second
      computer. Also fixed on the way: a scope without roll mode was asked for it at
      slow timebases, and settings changed on a scope that is reached by SCPI were never
      read back by the core (`Scope::refresh` was not called). Not tried with the real
      scope on the server then (the user's window held it); the user found it working with
      the scope later the same day
- [x] **FFT on a Math trace**: Math as a third source of the spectrum and spectrogram.
      Discussed 2026-12-10: THD, SNR, SINAD and SFDR for it; no ENOB, share of the range
      or 8-bit limit line

## Run 66 (2026-12-09, branch `feature/run-66`)
- [x] **Decoded-stream logger** (`crates/core/src/declog.rs`, the "Decoded log" window, `--log-decoded`, bench case "decoded log"). Follow a serial line (the user's example: NMEA 0183
      from a GPS over UART) for as long as wanted and write the decoded messages to a
      file in a readable form, one line per message with a timestamp. **To discuss with
      the user first: how the results are displayed and exported** (a window with a
      live list, file formats, what a line holds, a command-line form).
      **Decided with the user 2026-12-09:** its own window ("Decoded log", beside the
      slow logger, not part of it) with Start/Stop, a live scrolling list (time,
      sentence, named fields, checksum ok or bad), the file chosen up front and a line
      count. Four file formats, picked in the window: CSV (one row per message), plain
      text lines (time and the sentence as received), raw bytes with timestamps (any
      protocol, also those without a message reader) and JSON lines. Each message is
      stamped with wall-clock time (date and time of the computer) and the seconds from
      the start of the log. **Also decided 2026-12-09:** a command-line form
      `--log-decoded` (no window, same formats); a message cut at the file's start is
      kept and marked partial; one file with no size or time limit (warn when the disk
      is nearly full: not built, a failing write ends the log with its reason); searching = a
      filter box over the live list only
      What exists (checked 2026-12-09): "Read as → NMEA 0183" (and Modbus, AT, MIDI) on
      the capture on screen, with the checksum; List → Save CSV… for what is on screen;
      recording every sample to WAV or CSV up to 100 kS/s (plenty for 4800 or 9600
      baud); the scrollback and the search over decoded frames, which finds UART bytes
      but not messages. Missing: nothing runs the decoder and the message reader over
      the gapless stream (`timeline.rs`, `acquisition/live.rs`, read without gaps up to
      100 kS/s) and appends each message to a file while the scope runs. Likely shape:
      the capture thread feeds it like it feeds the logger and the mask test
      (`logger.rs`), the stream is cut between frames as the search already does (a
      serial line within a stop bit), and `decode/stack.rs`'s message reader works on
      the characters. Also open: whether messages cut at the file's start are dropped,
      and searching messages as well (the manual says they cannot be searched yet)
- [x] **Trade sample rate for resolution** (user: from scopehal; the idea was first
      noted from OpenHantek6022): box-car-average the native rate down by a chosen
      factor (up to 200x; decided 2026-12-09: extend the High resolution control with a
      typed factor, and show the effective bits and rate) to get effective bits back from the 8-bit converter. We have
      the primitive (`crates/core/src/processing.rs`'s `smooth`). Acquire → **High
      resolution** already exists (each sample the mean of up to 16 neighbours,
      `docs/features/acquisition.md`); new is the chosen factor beyond 16 and the
      effective bits and rate shown
- [x] **macOS "Window" menu** in the menu bar, listing the open windows (views and the
      main window), so that minimized windows and windows hidden behind others can be
      found and brought forward (decided 2026-12-09: build and type-check it, the user
      tries it on a Mac; note it under "Your tests"). Only macOS can show it; it can be type-checked for the
      target here (CLAUDE.md, "Type checks for the other systems") but only tried by
      the user on a Mac
- [x] **Unattended trigger hunt** [7]: tries levels and holdoff until a rare glitch is
      caught. Decided 2026-12-09: caught = a trigger fires (the capture is kept, the user
      told); the hunt steps the level across a range for each holdoff in a list, waiting a
      set time at each step, and stops when caught or at the end

      Built as decided; the disk-nearly-full warning is not built (a failing write ends the
      log with its reason).
- Added besides: bench cases "decoded log" and "trigger hunt" (`--bench` has 177 tests
  now); the hunt is `crates/core/src/hunt.rs` and `src/app/hunt_window.rs`; the Window
  menu is `src/macos_menu.rs` (the system lists the windows in it).

## Auto-identify (2026-12-09, branch `feature/auto-identify`)
Not a numbered run; discussed with the user first (scope: single channels, logic and
analog, and I2C/SPI as a group; a button right of Auto set; a preference for auto set
to identify too; Apply offers decoder and trigger). The method follows the ideas of
dekajoule's OOS (`dsp/src/identify.rs`, read for ideas only, nothing copied: GPL).
- [x] `crates/core/src/identify.rs`: DC, step, clock, PWM, pulse train (odd or missing
      pulses), UART, CAN, LIN (each confirmed by decoding), I2C and SPI over both
      channels, sine, mains, triangle, sawtooth, periodic, noise; each with its trigger
      and decoder
- [x] The Identify button and window (`src/app/identify_window.rs`), Apply, and
      Preferences → "Auto set also identifies the signals"; German and French; manual
- [x] Added after the first version (asked for by the user): 1-Wire, CAN FD (the data
      rate found too) and pulse-width trigger hints (a narrow or missing pulse of a
      pulse train, the 1-Wire reset, the LIN break)
- [x] An idle input beside a signal reads "No signal: only picks up … from the other
      input" (auto set's crosstalk rule and switch), after the user found it said "noise"
- [ ] Not built (OOS has them): Manchester, AM, FM, bursts, composite video; SPI chip
      select (two inputs only)

## Jitter breakdown (2026-12-09, branch `feature/jitter-decomposition`)
Not a numbered run; asked for and discussed with the user first.
- [x] The jitter window has a "Breakdown" tab: tones, duty-cycle distortion (against an
      intended duty, typed or picked), data-dependent jitter and the rest, for clock and
      data signals, with a verdict in words and four charts
      (`crates/core/src/jitter/breakdown.rs`, `src/app/jitter_breakdown.rs`)
- [x] The user's condition: "make sure we can back what we say". Parts are claimed only
      when they stand out from their scatter and from what sampling can fake; "cannot
      tell" otherwise. No total jitter at a bit error rate, no bathtub curve, and no
      dual-Dirac tail fit (it gave 1 σ of deterministic jitter on pure Gaussian noise)
- [x] Bench case "jitter parts"; manual and pictures

## Run 65: auto ranging, until it works (2026-12-08, branch `feature/run65`)
The behaviour in numbers was agreed with the user and is in the manual ("Following the
signal"): fixed numbers, no new settings. Results are in TESTPLAN.md ("Run 65: the
results", and "step 2" for the causes found).
- [x] Decisions recorded with their reasons (`OWNOSCOPE_AUTORANGE_LOG=1`)
- [x] Simulated converter and its scenarios (`crates/core/src/autorange/sim.rs`)
- [x] Generator commands `wave`, `ramp`, `float`
- [x] The per-channel part of `autorange.rs` rebuilt; a range, position or level set by
      hand, by auto set or remotely switches its following off
- [x] The one "auto ranging" bench case split into eight: 20 rounds in a row, then the
      whole bench, 174 of 174

After step 2 the user asked for no more questions, so these were chosen without asking
(the agreed limits are unchanged):
- The rules are interlocked, so the fix is one rebuild, not one change per fault
- A coarse range gets a closer look before noise there counts as a signal; settling
  after a range change went from 0.3 to 0.15 s, with looks of 0.3 and 0.6 s, to stay
  within 3 s
- One capture far from the others does not choose the range
- A unit test now allows up to three changes where it asked for exactly one (0.5 V seen
  from 5 V/div, the closer look)
- Bench: pickup is tried at 2 ms/div with 80 mV of hum; "turned down" uses 1.8 and
  0.35 V and waits for AC coupling to settle
- The manual names the limits: slow signals cut by a fast timebase, and swings near
  30 mV or five divisions

## Run 64: the analysis and filters of long records (2026-12-08, branch `feature/run64`)
Readings and filtered samples are as before; figures before and after are in
TESTPLAN.md ("What a long record costs"). At 10M samples the analysis went from up to
27 s to 0.4 s.
- [x] `mean_width` and the nearest edge in `phase` walk the two edge lists together
- [x] `delay` takes the readings `analyze` has made instead of measuring again
- [x] Filters and high resolution: a thread a channel from 100,000 samples
      (`acquisition.rs`, `A_THREAD_EACH`), `smooth` without bounds checks and a second
      copy, the second mean of high-pass and band filters summed during the first pass
      (user: threads and tighter loops)
- [x] Added by the user: rise and fall time stop at the first pair of edges, and
      `measure` works the levels out once where it can (`levels::find_after`)
- [x] `analyze` timed again. It stays in the window's thread until the second scope
      shows how long records are (user; in TODO.md's Backlog)

## Run 63: before phase 7 (2026-12-08, branch `feature/run63`)
- [x] **What a long record costs**, timed at 5k, 1M and 10M samples without a scope
      (TESTPLAN.md has the figures; `cargo test --release timing_of -- --ignored
      --nocapture`). Nothing matters at 5,000 samples. At depth the analysis is by far
      the slowest (27 s at worst: two loops grow with the square of the edge count) and
      comes first in the Backlog. The raw-codes `Frame` and the difference-array fill
      are not worth it for speed; a buffer pool only with multi-million records.
- [x] **No period where the gaps between rising edges disagree** (`measure.rs`,
      `steady`): the longest at most 1.3 × the shortest and a sample. Agreed with the
      user: two edges still give a reading; one glitch or missing pulse removes it; the
      scope's counter fills in only with fewer than two edges; auto set goes on using the
      average (`ChanMeas::spacing`): gated, it mostly gave up on serial data in a
      simulation. Duty, phase and power factor go with the period. Bench "no period of
      serial data".

## Run 62, the rest (2026-12-08, branch `feature/run62-rest`)
- [x] **The stream link's `receive()`** (`crates/instruments/src/link/stream.rs`): reads
      straight into the message's buffer, from 4 KB up to 256 KB a read (was a 4 KB
      scratch copied on); a block's header makes the room for it once (up to 64 MB);
      the finished message is given that buffer, only what came after it is copied;
      the search for the end resumes where it stopped (a long answer of comma-separated
      numbers was looked through from the start after every read). A 10 MB block: under
      50 reads, no spare room, no second copy. Tried over TCP against the mock SCPI
      scope; no real instrument.
- [x] **The share of the time captured where the strip does not say it.** The status
      pill's "fps" already was the captures a second; with the strip hidden, or the
      scrollback keeping nothing, it now adds "N % seen": from the scrollback's last 10 s
      as the strip counts it, else captures a second × record length (not in roll mode or
      while recording). On the scope with the strip hidden: 6.9 % at 200 µs/div, as the
      strip said.

## Run 62, first part: auto ranging (2026-12-08, branch `feature/run62`)
The user's video of the behaviour: https://youtu.be/CD1GEzHWRrs (around 0:40).
Asked for by the user: item 1 of the run only; `receive()` and the capture rate stay in
TODO.md. Recommended choices taken. `crates/core/src/autorange.rs`: `fit()` keeps the
operator's position and moves it only as far as the signal needs to be on screen (the
recentring from the clamped extremes of an overload is gone); the zoom-in decision uses
the last `SMALL_FOR` seconds' extremes (a trail), not a union that only grows; after
overloads each step is wider (2, then 3, at most 3 ranges); a channel under the
smallest signal for 3 s goes once to the finest range (`quiet_answered`: left alone,
also if the operator picks a range, until a signal has come). Bench "auto ranging" has a
step with the inputs off and the signal back (passed 4 of 4: CH1 to the finest range;
CH2 picked up 40 to 60 mV for a while and was followed down to 10 to 20 mV/div, not
"quiet").
- [x] **Bug:** `crates/core/src/autorange.rs`'s `fit()` always recentres `offset_div`
      from `(low + high) / 2` of whatever capture it is given ("as near to where it
      was as possible"). During an overload the captured `low`/`high` are clamped at
      the *current* range's ADC rails, not the signal's true extremes, so `middle` is
      a biased guess that depends on which slice of the signal happened to still be
      in range — a different slice each time the clipped-escape path (`fit()` called
      again from the `clipped` branch of `frame()`, widening by up to two ranges a
      frame) runs, which is why the final offset is not reproducible. The same
      mechanism, gentler, explains a sine's offset "floating" even with no clipping:
      the zoom-in branch feeds `fit()` the `seen.low`/`seen.high` accumulated over the
      last settle window (`SMALL_FOR`/`SMALL_CAPTURES`), which shifts a little from
      window to window. Fix to build, per the user: stop recentring on every range
      change — only move `offset_div` when the signal would otherwise go off screen
      at the chosen range, and leave it exactly where the operator set it the rest of
      the time.
- [x] **Bug:** a channel whose swing stays under `SMALLEST_SIGNAL` (30 mV at the
      input) is left exactly where it was — the `swing >= SMALLEST_SIGNAL *
      ch.scale()` guard in `frame()` is a hard veto, not "wait and see". Reported:
      turning a signal off leaves the range at whatever it was (1–2 V/div); most
      scopes instead autorange down to the most sensitive range on a quiet input, to
      show the noise floor. Needs a decision with the user on the wanted behaviour
      before building it (the guard also exists on purpose, to stop idle-channel
      noise from being chased — simply removing it would reintroduce that).
- [x] **Bug:** the zoom-in decision's `seen.low`/`seen.high` only ever grow
      (`.min()`/`.max()`) within a `SMALL_CAPTURES`/`SMALL_FOR` window and reset only
      once a full window completes, so the decision always uses the largest swing
      seen anywhere in that window, never the signal's current size. For a
      continuously shrinking signal (reported: a sine turned down by hand) this
      delays downranging well past the point the `TOO_SMALL` (2.5-division)
      threshold alone suggests, because an older/larger reading keeps "poisoning"
      each window's decision. Worth trying a trailing estimate instead of a monotone
      union within the window.
- [x] Low priority, same family: the clipped-escape path can take several
      overloaded frames to reach a safe range when a signal reappears much larger
      than the current (too-fine) range, each of those frames also feeding `fit()`'s
      centring math (see the first bug above). Fixing the offset bug removes most of
      the visible symptom; escalating harder in one step (straight to the range the
      clipped span implies, rather than always +2) is a smaller follow-up worth
      trying once the offset fix is in and tried on hardware.

## Release 0.6.1 (2026-12-09)
- [x] Development release (tag `v0.6.1`, published as a GitHub pre-release): runs 62 to 66
      plus auto-identify and the jitter breakdown. Policy (user, 2026-12-09): every
      release that raises the last digit is an unstable development release whose new
      functions still need polishing and whose usability has to improve; the
      "sort of stable and usable" ones are the minor releases (0.6.0). The notes say so.
      The packages come from `gh workflow run release -f tag=v0.6.1`

## Release 0.6.0 (2026-12-07)
- [x] Release of the layered rebuild (runs 43 to 57: core, instrument layer, SCPI
      transports) and runs 58 to 61, after `multi` was merged into `main` and tried by
      the user with the generator (sine and square, I2C)
      Done: a build-only run (47824750086) built all five systems before the tag; the
      tag's run (47827112239) published the packages, `install.sh` and `SHA256SUMS`
      after its macOS job was re-run (GitHub had no macOS runner the first time)

## Run 61: tidying run 60's parts, and Run starting in Auto (2026-12-07, branch `feature/run61`, merged into `multi`)
Asked for by the user (2026-12-07). The pin now floats over the right end of a view's
first row (the views' first cards leave it free) instead of a strip of its own. The rail
has a fourth group, the parts of the window (film strip: the scrollback strip; table: the
measurements, whose switch already hid the whole card). Run from Stop sets Auto only
from the window (button and space bar, `toggle_run`); Single, and Run from remote
control, keep the mode. The switch is `Saved::run_in_auto` (on by default), in
Preferences' section renamed "Run and auto set".
- [x] The pin of a view's own window (run 60, `tool_window.rs`) sits in a strip of its
      own above the view's contents and takes room for nothing: put it in the view's own
      top panel instead, at its right
- [x] A "film roll" icon in the tool rail (left) that shows and hides the scrollback
      strip (`layout::Parts::strip`), lit while shown
- [x] A "table" icon in the tool rail that shows and hides the whole measurements panel
      under the screen (`layout::Parts::measurements`): the two-line channel readings
      as well as the detailed statistics and the delay, lit while shown
- [x] Run (from Stop) sets the trigger mode to Auto, so that it is seen that captures
      come. A switch in the preferences turns this off: the mode then stays as it was
      (Normal, Single). Decide whether Single (S) and remote control's Run are
      affected (recommended: only Run from the window and the space bar)

## Run 60: what the window shows, the wheel, and moving about the history (2026-12-07, branch `feature/run60`, merged into `multi`)
Picked from the Backlog by Claude at the user's request; the recommendations taken.
Found on the way: the old scrollback switch only turned the gapless reading off (captures
were still kept), so "off" became a third choice, **Nothing**, which feeds the timeline
nothing (`Command::KeepCaptures` in the core). The parts that can be hidden are the
inspector, the tool rail, the measurements, the strip and the pointer readout; the top
bar stays. The view windows' setting is a pin at their top left (a toggle, no popup);
Wayland has no "always on top" for programs (winit ignores it), so there it is greyed
and points to the window's own menu. Ctrl+wheel moves the trigger point a fifth of a
division a notch; the wheel is read from egui's raw events, which keep Shift and Ctrl.
- [x] Parts of the window shown or hidden, all in one place and alike: one "Show" group
      (switches, `ui_kit::toggle_row`) in the Display settings, kept in the settings,
      also in the View menu if there is one. Recommended parts: the measurements panel
      below the screen, the readout at the mouse pointer, the scrollback strip, the
      toolbar and the inspector (hiding the inspector gives the screen the room). A
      look through the window during the run may add others; keyboard and menus stay
      the way back to anything hidden
- [x] Scrollback: both options. "Hide the strip" is the switch above (still kept and
      gapless, PgUp/PgDn and the search still work). "Scrollback off" (Display
      settings, `Command::Scrollback(false)`): nothing kept, no gapless reading, the
      strip and its shortcuts gone, the capture history (`recent.rs`) still there.
      Docs say what each leaves working
- [x] Roll mode in Auto with the scrollback off (from "To check later"): recommended:
      keep nothing more; the manual says that looking back at a roll trace needs the
      scrollback on, and the strip offers to switch it on when the trace rolls
- [x] Mouse wheel on the screen: today it changes time/div (`screen.rs`). Recommended:
      plain wheel time/div as now; Shift + wheel volts/div of the channel nearest the
      pointer (the selected one if no trace is near); Ctrl/Cmd + wheel moves the trigger
      position (or zooms the strip when over it, as now). Views keep their own wheel.
      Listed in the shortcuts help (F1) and the manual
- [x] Moving about the history, thought through and written down in the manual first
      (one page saying what can be done: captures, the strip, zoom, search, live),
      then the keys: PgUp / PgDn a capture back / forward as now; Shift + PgUp / PgDn
      a screen's width back / forward in the scrollback; End to the oldest sample kept,
      Home back to live (as the user wrote them); Esc also back to live. In the F1
      help
- [x] Views in windows of their own: "always on top" (`egui::WindowLevel::AlwaysOnTop`)
      as a switch in a settings icon at the view window's top left (the corner popup
      of `corner.rs`), kept per view

## Run 59: USBTMC in the source picker, and backlog items needing no input (2026-12-07, branch `feature/run59`, merged into `multi`)
Chosen at the start (recommended and taken): USBTMC instruments are asked `*IDN?` once
when plugged in, only by a plain claim (Linux's `usbtmc` driver is never detached to
ask; such an instrument is listed by its USB name and asked when chosen), never the
one open or chosen; edges cut off at a record's end are left out of the probe
corners with the edge beside them; with peak detect a sample that goes straight back
over the level after a crossing is the pair's other reading (found on the scope: the
pair at a falling edge read the low level, then a reading part-way down just over
the middle); the noise floor is the median level of the spectrum shown; decoder
labels Hex / Text / Both in the Decode tab (Both as before for UART and SPI, `41 A`
on one line for the others, bytes that are no characters in hex); the strip's zoom by
Shift+drag or a right-button drag, at least a screen's worth, until another span is
picked; SCPI `:MASK:CREate/STATe/RESult?/COUNt?/CLEar`, no MCP tool.
- [x] USBTMC instruments plugged in are listed in the source picker, as the LAN
      search's are: maker and model (USB descriptor, or `*IDN?` asked once when it is
      plugged in), marked "no driver" where no driver takes it, so that their
      connection string need not be typed. Today only `--list-devices` shows them
      (`usb::tmc::list`); the session's search lists only what a driver claims
      (user, 2026-12-07)
- [x] **Bug** "probe corners" (bench) fails now and then with "Too few samples between
      edges" (run 50: once in the full bench, 2 of 10 alone; 0 of 4 on the build before).
      Likely, not proved: an edge cut off at the start or end of the record counts as
      two edges close together (one passing capture had an edge at sample 8). Fix:
      `probecomp::corner_error` ignores edges within a few samples of the record's ends
      (also helps the probe compensation in the window); the bench keeps a failing
      capture under a name of its own instead of overwriting it on the next run. Also
      seen: CH2 undershoots to −0.38 V where CH1 reaches −0.12 V (the probe the user
      knows to be a bit off, or its ground clip)
- [x] **Bug** Peak detect can give a wrong frequency, period and duty on a fast-edged
      square: 100 kHz at 10 µs/div read 141 or 153 kHz in 3 of 4 captures (duty up to
      99.7 %), sample mode right in 4 of 4 (scope and generator, 2026-12-06). Likely, not
      checked: the (minimum, maximum) pair at a falling edge comes out as low then high,
      an extra crossing (OWON's CAP files show the same, `crates/core/src/vendor.rs`)
- [x] FFT window: besides the line where 8-bit data stops being reliable, the noise
      floor of the spectrum shown, as a setting (off by default)
- [x] Decoding: the labels on the trace in hex, as text or both, for the decoders of
      bytes (I2C, SPI, CAN and the like; the UART's already show text). Today only the
      Decode tab's list and the CSV have the text column
- [x] The scrollback strip: select a range and zoom in on it
- [x] Pass/fail over SCPI for go/no-go testing [6]. The mask test drives the multi
      port, but `src/scpi.rs` has no query for its result

## Run 58: steadier and handier window (2026-12-07, branch `feature/run58-window`, merged into `multi`)
Chosen at the start (recommended and taken): the status pill as wide as the longest
text its source shows (kept per source, never narrower); the arrow of a typed box
24 points wide and lit in the accent colour (`pick` and `choose` already open from the
whole box); slider speed in Preferences → Appearance → Sliders (follow the pointer,
half speed, fine: then the knob moves by part of the pointer's movement and a click no
longer jumps it); the level button's steps are per cent of the signal's half swing
from its middle (50 % is three quarters of the way up, 0 % the middle, −50 % a
quarter); Ctrl+← → move the trigger position only without time cursors (they keep
those keys otherwise); the counter lines in jitter and trend count over 1 s; on a
logarithmic axis the spectrum is not dragged sideways.
- [x] The status pill one fixed width (that of its longest text), the text centred in
      it; the notices on the screen and other texts that change keep their place
      (fixed widths or padding where they move about)
- [x] Drop-down boxes easier to open: a larger target than the bare arrow
      (`ui_kit::type_or_pick`, `pick`, `choose`), and the arrow's hover colour the
      theme's highlight colour
- [x] Offset and trigger markers on the screen dragged in steps of 0.1 instead of
      0.01; Preferences: how sensitive sliders are (some find them too sensitive)
- [x] The trigger level's 50 % button: each press goes on to the next of 50 % → 0 %
      → −50 % → 50 %; back to 50 % once the level is changed by hand
- [x] Keyboard shortcuts for the trigger: Ctrl+PgUp / Ctrl+PgDn the level, Ctrl+1,
      Ctrl+2 (3, 4 … where a scope has them) the source, Ctrl+← / Ctrl+→ the
      position; listed in the manual's keyboard table
- [x] A frequency counter in the jitter view and the trend view
- [x] FFT window: a logarithmic frequency axis as a setting in its corner popup (off
      by default; the spectrogram has one, `crates/core/src/surface.rs`); the box of
      readings (SINAD, THD …) dragged out of the way, its place kept

## Run 57: connecting to a network instrument from the window, phase 6 (2026-12-07, branch `feature/run57-network-window`, merged into `multi`)
Chosen at the start (recommended and taken, as the user asked on 2026-12-07): one
box to type into or pick from (`ui_kit::type_or_pick`) with the scopes found and the
instruments of a LAN search (`Command::SearchLan`, in a thread of its own); a host
alone is saved as `scpi:lan:host` and asked over HiSLIP, VXI-11 and a raw socket at
once, the best that answers taken; `host:port` is a raw socket. The session asks an
address in a thread of its own, so the capture thread, the window and quitting never
wait on the network. Time goes by the rate the scope took.
- [x] The source picker lists instruments found on the LAN and takes an address
      (`host`, `host:port`, the transport chosen or tried); saved as a connection
      string (`src/app/theme.rs` `which_scope`, `devices::typed`, `devices::on_lan`,
      `transport::Address::Lan`, `registry::identify`, `fit`)
- [x] Status and errors of a network connection shown (unreachable, refused, slow);
      the window keeps working while a connection waits (`session.rs` `look`,
      `transport::unreached`, `registry::lan_failure`; "Connecting to <address>…",
      "slow: N s per capture" in the status pill)
- [x] Tried with the mock scope in a test machine; the manual's page on connecting
      (`docs/advanced/network-instruments.md`; Ubuntu test machine both ways, a slow
      one at 400 ms per answer)
- [x] The engine works out time from the rate the scope took (`engine::taken`, the
      capture's and the chunk's `sample_rate`); a record shorter than the screen is
      said on the screen (`Frame::screen_covered`). The mock's 1 kHz now reads 1.000 kHz

## Run 56: a mock SCPI scope over the LAN, phase 6 (2026-12-07, branch `feature/run56-mock-scpi-scope`, merged into `multi`)
Chosen at the start (recommended and taken, as the user asked on 2026-12-07): the mock
is the in-program mock scope behind a SCPI command set, served over a raw socket and
VXI-11, only in builds with the app's `mock` feature; the reference driver is in every
build but claims only the mock by `*IDN?`; it works as one for any SCPI scope would
(capabilities from a model table, one message to set, errors read, settings read
back, `:SINGle` per capture, settings read again once a second for changes on the
scope); an address in a connection string is asked `*IDN?` and the drivers claim it
by the answer; VXI-11 addresses may name the port mapper's port.
- [x] A mock SCPI scope, served over a raw socket and VXI-11 (`--mock-scpi-scope`, for
      development only): identification, block transfer, rounded settings, changes made
      on the scope itself, a slow network (`crates/instruments/src/mock_scpi/server.rs`,
      `src/mock_scope.rs`)
- [x] A reference driver for it, through the registry, tested end to end on this
      computer and from a test machine (`crates/instruments/src/mock_scpi.rs`,
      `registry::identify`, `devices::search`; both ways over the Ubuntu test
      machine's network, `--probe` and the window). Found on the way and fixed: a
      block whose last byte is a carriage return lost it (`link/stream.rs`). Found and
      left for run 57: the engine's time from the asked rate, not the one taken

## Run 55: USBTMC, phase 6 (2026-12-07, branch `feature/run55-usbtmc`, merged into `multi`)
Decided with the user at the start (2026-12-07): our own USBTMC on `nusb` (the crates
are old or on another USB library); Linux's `usbtmc` kernel driver is detached so every
system runs the same tested code, with `/dev/usbtmc*` kept as an address of its own (to
be made the default on Linux again if ours acts up); listing in `--list-devices`, clear
and abort, USB488's status byte. A `visa` transport for Windows' vendor drivers went to
the backlog.
- [x] A crate for it if one holds up (licence fitting MIT); otherwise USBTMC on `nusb`
      (Linux's `/dev/usbtmc*` kept as another way), udev and Windows notes: our own
      (`crates/instruments/src/usbtmc.rs`, `usb/tmc.rs` on `nusb` and libusb),
      `scpi:usbtmc:vid:pid[:serial]` and VISA `USB…::INSTR` addresses,
      `MessageLink::status_byte` for VXI-11, HiSLIP and USB488; notes in
      docs/installation.md and docs/advanced/remote-control.md
- [x] Tested against a fake only (`usbtmc/fake.rs`): there is no USBTMC device or test
      board (user, 2026-12-06). Added to "Not yet verified" in CLAUDE.md (also
      TESTPLAN.md, "Your tests")

## Run 54: VXI-11, HiSLIP and finding instruments on the LAN, phase 6 (2026-12-06, branch `feature/run54-vxi11-hislip`, merged into `multi`)
Decided with the user at the start (2026-12-06): VXI-11 and HiSLIP written here (no
crate); `mdns-sd` for mDNS; `--list-devices --network` searches the LAN; VISA resource
names are taken as addresses (saved as our connection strings).
- [x] VXI-11 (ONC RPC, port mapper; a crate if one holds up): our own
      (`crates/instruments/src/vxi11.rs`, `vxi11/rpc.rs`; no crate held up, see
      ARCHITECTURE.md), with VISA resource names as addresses
- [x] HiSLIP (synchronous and asynchronous channel, port 4880; a crate if one holds up):
      our own (`crates/instruments/src/hislip.rs`), synchronized mode, device clear and
      status byte on the asynchronous channel
- [x] Finding instruments: mDNS (`_scpi-raw._tcp`, `_lxi._tcp`, `_hislip._tcp`) and the
      VXI-11 broadcast; the LXI identification page for maker and model
      (`crates/instruments/src/lan.rs`, `--list-devices --network`; `*IDN?` where
      neither gives a name)
- [x] Tested against small servers in the tests; no real VXI-11 or HiSLIP instrument
      is at hand: add them to "Not yet verified" in CLAUDE.md (done; also TESTPLAN.md,
      "Your tests")

## Run 53: SCPI over LAN with a raw socket, and serial, phase 6 (2026-12-06, branch `feature/run53-scpi-client`, merged into `multi`)
Decided with the user at the start (2026-12-06): our own client, no crate (ARCHITECTURE.md
says why); `--scpi-query` for trying it from a test machine; the generators into the
instrument layer.
- [x] First look for crates with a licence fitting MIT (try omariglol's core, see
      ARCHITECTURE.md); use one where it holds up (none did: ARCHITECTURE.md)
- [x] SCPI client: queries, IEEE 488.2 blocks, `*IDN?`, `*OPC?`, error queue, timeouts,
      reconnecting after the network drops, quirks (`crates/instruments/src/scpi.rs`, framing
      in `link/stream.rs`)
- [x] Raw socket transport (SCPI over TCP, port 5025 and others) and serial line
      (`crates/instruments/src/transport.rs`; `--scpi-query` tries them)
- [x] The Siglent SDG, the JDS6600 and the test generator moved onto them; tests against
      our own SCPI server, on this computer and from a test machine; the bench's
      generator cases (`crates/instruments/src/generators/`; `--scpi-query` against
      `--scpi`, here and with an Ubuntu test machine both ways; bench 164 of 164)

## Run 52: the core crate, phase 5 of the layered rebuild (2026-12-06, branch `feature/run52-core-crate`, merged into `multi`)
Decided with the user at the start (2026-12-06): the app names the data folder for the
core (no folder lookup of the core's own); `Store::lock` and other test helpers behind
a `testing` feature of the core; the serial generator in the core until run 53; phase 6
follows without a stop.
- [x] `crates/core` (`ownoscope-core`) without egui: session, engine, stores,
      procedures, settings, virtual devices, the signal toolkit. The app keeps the
      window, the SCPI server, MCP, the command line and the bench, and names the
      core's modules at its root (`crate::settings` as before). `data_folder::set` in
      `main`; tests leave it unset. The recorded-data tests read `tests/data/` at the
      root
- [x] CLAUDE.md's layout rewritten for the three crates (also docs/development.md and
      ARCHITECTURE.md; the bless command corrected to `cargo test -- vds1022::commands
      sessions`); bench 164 of 164; the window on the scope
- [x] Phase 6 follows now (user, 2026-12-06)

## Run 51: the core API, phase 5 of the layered rebuild (2026-12-06, branch `feature/run51-core-api`, merged into `multi`)
Decided with the user (2026-12-06): each front end subscribes and gets its own queue
of events (new frame, status, settings changed remotely, calibration and recording
progress, log lines) with a wake-up callback (the window's asks egui to redraw, so the
capture thread takes no `egui::Context`); the stores are read through read access the
core hands out (lock guards), written only by commands.

Settings, confirmed with the user at the start of run 51 (2026-12-06):
1. The core's API is per setting: a `Change` enum with one variant for every field
   of `Settings` (channel range, coupling, offset, timebase, trigger level, …), plus
   one `Load(Settings)` for what really is a whole setup (a setup file, auto set's
   result, the defaults).
2. The window keeps its local copy for its widgets (they write into `&mut` fields);
   one function compares it before and after each frame and sends the `Change`s,
   tested on its own (it must cover every field). Controls can send their command
   directly later, one at a time.
3. SCPI, MCP, the headless commands and the bench send `Change`s directly.
4. Run, Stop, Single and Force are commands; Single finishing comes back as an event.
   `running` stays in the saved `Settings`.
5. Order, a commit each: the API module and the capture thread behind it; the
   window; SCPI and MCP; the headless commands and the bench; `Shared` private.
- [x] Commands, state and events in place of `Shared`; a new frame is an event, not an
      egui redraw (`src/acquisition/api.rs`; docs/development.md, "The core's API").
      The core stops a single shot itself; `Load` takes a setup as given, `Checked`
      (SCPI) passes changes through `Settings::sanitize`
- [x] The window, SCPI server, MCP, the headless commands and the bench use only it;
      `Shared` is private to `src/acquisition`. A window's SCPI server gets
      `Core::another`, so the window hears what comes in
- [x] Bench 164 of 164; the window on the scope

## Run 50: finding devices, phase 4 of the layered rebuild (2026-12-06, branch `feature/run50-registry`, merged into `multi`)
Decided with the user (2026-12-06): the saved source is a connection string (`auto`,
`scope`, `demo`, `sound` or one device's; old values read as before), and the
preferences list the open scope to pin it; `--probe` goes through the registry and
`Scope` and takes `demo`. Every VDS1022 gives "VDS1022" as its USB serial number, so
its candidates are `owon-vds:usb` and the flash serial is checked once open.
- [x] Registry (`crates/instruments/src/registry.rs`), plug-in events from `nusb`
      (`usb::changes`; every 1.5 s on FreeBSD), connection strings; the saved source
      setting carried over
- [x] A firmware dialog for any driver's request (`Status::NeedFirmware(Request)`,
      cached under the request's name, so downloaded images still count)
- [x] `--list-devices`, `--probe [connection]`
- [x] Bench 163 of 164: "probe corners" failed (two edges too close in one capture),
      then passed 8 of 10 alone (the build before run 50: 4 of 4); marginal as noted
      before. The window opened the scope pinned by its serial

## Run 49: demo and sound input as devices, phase 4 of the layered rebuild (2026-12-06, branch `feature/run49-virtual-devices`, merged into `multi`)
Decided with the user (2026-12-06): the sound input keeps today's behaviour (no
streaming, so no gapless scrollback and no recording to a file).
- [x] Demo and sound input implement `Scope` (`demo::scope::DemoScope`,
      `sound::scope::SoundScope`); the session opens them (Demo, Sound, or Auto without
      a scope); the engine's separate paths for them in capturing, gapless reading and
      recording are gone. Samples become values by their own scale. The demo is at the
      scope's input (the probe setting acts on it), takes its time from the clock, and
      keeps its long records (2 × 5000 + 64) for its random phase
- [x] Tests; screenshots compared with before (the same); bench 164 of 164

## Run 48: the capture thread on the trait, phase 4 of the layered rebuild (2026-12-06, branch `feature/run48-capture-engine`, merged into `multi`)
Decided with the user (2026-12-06): the session and the engine are two parts of the
one capture thread, the session acting only when there is no scope, it failed, or a
request needs the whole scope; waiting for firmware the scope is let go of and opened
again (the driver's `Resume` is used only when the image is at hand). From run 47:
all 5100 samples with `trigger_at`, chunks with `end`, a stream's unsettled start left
out (recordings too, blessed here), raw counts turned into values with the settings,
`apply` then `start`, no `stop` when the user stops.
- [x] The capture thread split into a session (`acquisition/session.rs`: finding,
      opening through `owon_vds::device` with the calibration folder as device store,
      firmware, status, retries, calibration through the `Calibration` extra) and an
      engine (`acquisition/engine.rs`, `live.rs`: triggered, roll, gapless and
      recording through `apply`, `start`, `poll`, force and the multi port; frames,
      averaging, software trigger, stores); the VDS1022 reached only through `Scope`.
      `Scope::cancel_force` added (a force the user no longer wants); the driver counts
      any bit for the external trigger; the app's own calibration file code removed
- [x] Bench 164 of 164 as in the run 43 baseline; the window on the scope (34
      captures a second, triggered 1 kHz square); `--autoset` on the scope. What needs
      hands is under "Your tests" in TESTPLAN.md

## Run 47: the OWON driver behind `Scope`, phase 3 of the layered rebuild (2026-12-06, branch `feature/run47-owon-scope`, merged into `multi`)
Decided with the user (2026-12-06): a capture holds all 5100 samples, the trigger at
50 + position × 5000; a `Chunk` says its `end` (samples counted since `start`), roll
chunks overlap; the driver always leaves out a stream's unsettled start (recordings
too, from run 48); the capture thread stays on `Vds1022` until run 48 and calls the
same quirk functions.
- [x] `Scope` for the VDS1022 (`owon_vds::device`): `OwonVdsDriver` (USB 5345:1234,
      `owon-vds:usb[:<serial>]`), opening with the device store's zero and gain files
      (the names the program uses) and `NeedsFirmware` with the image's name, size,
      SHA-256 and URL; `apply` rounds to the ranges and the clock's dividers, a setup
      taken while capturing goes with the next `poll` or `start`; `poll` for triggered
      captures (the questions the capture thread asks), roll and stream chunks; force;
      calibration and multi port extras. `Capture::triggered` is `None` where the
      scope was not asked; `Chunk` has `end` and the counted frequencies;
      `Calibration::own_values`
- [x] The quirks are the driver's: `trigger_place`, `roll_fresh`, `stream::unsettled`,
      used by `Scope` and by the capture thread; the calibration file names
      (`calibration::zeros_file`, `gains_file`)
- [x] Tests: on a made-up scope in the crate (opening, firmware request, rounding,
      Normal, Auto, force, roll, stream, multi port); every case of the command lists
      sends through `Scope` what `configure` sends; calibration through the extra
      sends what the procedures send and is kept in the device store; the recorded
      blocks of the real scope through `Scope`; on the scope with the generator
      (`the_scope_interface_on_the_scope`, `OWNOSCOPE_LIVE=1`): a triggered capture,
      force, roll mode and half a second streamed without a gap. Bench 164 of 164, as
      the run 43 baseline

## Run 46: the OWON driver takes `Setup` and moves, phase 3 of the layered rebuild (2026-12-06, branch `feature/run46-driver-setup`, merged into `multi`)
Decided with the user (2026-12-06): `configure(&Setup, Acquisition)`, the core asking
for roll mode and streaming (what any other scope needs; the VDS1022's 2.5 kS/s stays
inside the driver); the multi port's output is the driver's own state; calibration
procedures and data move, their file paths stay in the app until the device store;
from `stream.rs` only the block joining moves.
- [x] `configure` and `configure_stream` take `Setup`: `configure(&Setup, Acquisition)`
      (`configure_stream` is `Acquisition::Stream`), `set_multi_output`; the app's
      glue in `src/setup.rs`. Command lists identical but for two deliberate changes
      (blessed): a trigger level exactly halfway between two converter steps now
      rounds away from zero (`Channel::steps`, run 45; before, floating point noise
      decided), and self-calibration keeps the multi port's mode instead of switching
      it to trigger out
- [x] Into `ownoscope-instruments` as `owon_vds`: `vds1022.rs`, the flash, the FPGA
      image table and its checks (downloading stays in the app), the calibration
      procedures, block joining from `stream.rs`. Command lists and sessions
      unchanged by the move; the app's modules re-export what moved

## Run 45: the interfaces, phase 2 of the layered rebuild (2026-12-06, branch `feature/run45-interfaces`, merged into `multi`)
Discussed with the user on 2026-12-06: a channel's position is an offset in volts at
the input (the voltage at the centre line), samples are `i16` with a scale and offset,
the time setting is the sample rate and the trigger's place in the record. Reviewed and
merged by the user the same day. Described in docs/development.md, "The instrument
interface".
- [x] `Driver`, `Opening`, `Scope`, `Capabilities` (base and optional groups), `Setup`,
      `Capture`, `Chunk`, `Event`, `Identity`, the device store (`FolderStore`,
      `MemoryStore`), `MessageLink`; extras as `calibration()` and `multi_port()`
- [x] A mock scope in the crate (`scope::mock`, feature `fake`), with tests
- [x] `Setup` from `Settings` and back in the app (`src/setup.rs`), with tests.
      `Channel::steps` takes a level exactly between two counts away from zero; today
      float noise decides, so such a level may differ by one count: run 46's command
      lists will show whether `tests/data/` meets one
- [x] The design in `docs/development.md`
- [x] Stop: the user reviewed the interfaces

## Run 44: workspace, phase 1 of the layered rebuild (2026-12-06, branch `feature/run44-workspace`, merged into `multi`)
Discussed with the user on 2026-12-06: the fake links and the clock move now as well
(the driver needs them in run 46), the app imports from the crate directly (no
re-exports), and CI is changed in `release.yml` and tried locally (no push, no run).
- [x] Cargo workspace, the app at the root; `crates/instruments`
      (`ownoscope-instruments`) with `usb` (nusb and libusb, the `libusb` feature
      passed on) and `Link`. With them `link::fake` (feature `fake`, turned on by the
      app's dev-dependency), `clock` (`Stepping` under the same feature) and `hex`.
      `default-members` holds all crates, so plain `cargo build` and `cargo test` take
      them all; one version in `[workspace.package]` (`packaging/version.sh` reads it)
- [x] CI with `--workspace`; the type checks for Windows, macOS and FreeBSD; a
      packaging dry run (`packaging/package.sh`, `native.sh`); CLAUDE.md's commands.
      `cargo-deb` 3.8.0 and `cargo-generate-rpm` 0.21.1 installed here for it

## Run 43: safety net, phase 0 of the layered rebuild (2026-12-06, branch `feature/run43-safety-net`, merged into `multi`)
Discussed and agreed with the user on 2026-12-06 (no further discussion needed):
- recorded sessions are kept in the repository as test data, compressed with `flate2`
  (a few hundred kB of our own scope data)
- the clock is a small trait the capture thread is given: the system's in the program,
  a stepping one in tests; timing behaviour must not change
- command lists: each setting varied on its own around a few base setups, plus the
  combinations that interact (alternate × trigger kind, roll × peak detect, inverted ×
  trigger level), not every combination
- [x] Bench baseline, every case's result, into TESTPLAN.md (164 of 164)
- [x] The driver talks through a `Link` trait; `usb::Link` implements it
- [x] A fake link that records commands and plays back answers. Tests that record every
      command `configure`, `configure_stream`, the flash read, the FPGA upload and both
      calibrations send, for a large set of settings (every trigger kind and mode,
      alternate, external, holdoff, roll, peak detect, inverted channels, every range)
- [x] A few real data blocks from the scope (triggered, roll, streaming) as test data
- [x] A clock the capture thread is given instead of reading the system's (47 places
      in `acquisition.rs` and `live.rs` use time or pauses), so tests can run it on a
      fake clock
- [x] Recorded sessions from the scope, each block with the time it was fetched:
      Normal and Single captures, roll mode, gapless reading (scrollback) and a
      recording, at a few rates. Replay tests on the fake clock that pin down what
      comes out now (frames, trigger places, samples joined, gaps), so phases 3 to 5
      are checked against it, not only against the bench

How it was done (docs/development.md, "What stays the same"):
- `tests/data/commands.txt` lists each of four base setups in full and each of about
  300 changes as the commands it adds and drops; times come from a stepping clock, so
  the pauses of both calibrations are in it too
- the made-up scope behind the command lists (`src/vds1022/commands.rs`) answers like a
  VDS1022: its zero line follows the offsets and gains sent, so both calibrations run
  their full course and find its true values
- a replay moves the stepping clock on to the time each USB exchange was recorded at;
  every command must be the recorded one, and the steps must use up the recording

Chosen without asking (change if wrong):
- The scope is opened for the recordings as the flash has it, without the user's own
  calibration (the replays must not depend on files on this computer); its serial
  number is replaced by `TEST…` in the recorded flash
- A single shot in a session is ended by `scpi::mind_single` after the step, as without
  a window; the "single" session was recorded again for it
- A pause made longer or shorter alone does not change a replay, whose time follows the
  recording; what the capture thread computes from the time (samples taken, trigger
  places, gaps) does: a roll lag one sample longer changed three sessions
- The demo signal keeps its own clock for its slow changes (run 49 makes it a device);
  the log's time stamps stay the computer's

## Run 42: linear interpolation (2026-12-06, branch `feature/linear-interpolation`)
Discussed and agreed with the user on 2026-12-06. What to try: run 42 under "Your tests"
in TESTPLAN.md.
- [x] "Traces" offers Sin(x)/x (default), Linear and Dots (`TraceStyle` in
      `src/app/display.rs`). Why: on fast edges the windowed sinc (`trace_points` in
      `src/app/screen.rs`) adds overshoot and pre-shoot of its own: simulated on a clean
      step, worst sampling phase, 14 % at an ideal step, 9 % at a 10–90 % rise of 1
      sample, 5 % at 1.4, 3.6 % at 2. A saved "dots" setting is carried over
- [x] Small marks on the samples of channels and math once they are 8 points apart
- [x] **Bug** Peak-detect captures were drawn sinc although their samples are (minimum,
      maximum) pairs; now linear

Chosen without asking (change if wrong):
- No marks on reference traces, the XY view, persistence or the digital phosphor
- With **Dots**, references stay lines drawn with Sin(x)/x, as before
- Opened OWON, sound and old CSV files count as sample mode, whatever the scope is set to
  (before, they took its mode, which would now have drawn them linear in peak detect)

Not wanted: a softer sinc or spline choice (rounds edges or flattens peaks).

## Run 41: searching decoded frames (2026-12-05, branch `feature/frame-search-run41`)
Agreed with the user on 2026-12-05, done unattended. What to try: run 41 under "Your
tests" in TESTPLAN.md.
- [x] **Decoded frame** in the Search window: data byte, address or identifier (I2C also
      read or write), or any error, with all decoders, on this screen, the strip's span
      or everything. Long stretches are decoded in parts cut between transfers, or on a
      serial line in a stop bit (`src/timeline_search.rs`). The protocol trigger reads
      the same fields (`softtrig::tokens`)

Chosen without asking (change if wrong):
- Errors are what the decoder's list marks red; an I2C byte not acknowledged is none
- The value is typed in hexadecimal, as in the protocol trigger; no sequences of bytes
- A search of decoded frames switches the decoder on, so that the screen shows it
- Messages on top of a protocol (Modbus, NMEA, AT, MIDI, PN532) are not searched

## Run 40: one store for looking back (2026-12-05, branch `feature/one-store-run40`)
Agreed with the user on 2026-12-04 and 12-05, done unattended. What to try: run 40 under
"Your tests" in TESTPLAN.md.
- [x] The timeline is the only store (`src/timeline.rs`): captures are marks on it (trigger
      place, triggered, matched, failed, counter value, overload, probe correction of the
      time) and are cut out of the samples when wanted; an averaged result is kept in
      8 bits beside the raw samples
- [x] One strip in place of the history bar and the Capture history card; Scrollback off
      keeps captures only; one memory limit (64 MB to 2 GB, 256 MB) in Preferences
- [x] Search over this screen, the strip's span or everything, in the background
      (`src/timeline_search.rs`)
- [x] Mask failures are marks; series files, `--capture`, spectrogram, held spectra and
      Bode sweep take their captures from a short queue (`src/recent.rs`) or the timeline
- [x] Manual: the scope's trigger against the program's, and peak detect for short pulses

Chosen without asking (change if wrong):
- ◀ ▶ and PgUp / PgDn go capture by capture; where nothing is marked, half a screen
- Looking back does not stop the scope; neither does Search. Only "This screen" holds the
  screen on the capture it searches
- On a fast timebase's captures the search covers what the screen showed, not the rest of
  the record (its first samples can be junk)
- Save series asks "What the strip shows" or "Everything"; only captures are written
- Opening a series shows only its captures; opening a single capture empties the strip
- "Look at the failures" shows the newest failure, each further click the one before
- The strip marks only failed captures (red) and software-trigger catches
- An opened file's captures are not limited by the memory setting

## Run 39: split screen, charge counting (2026-12-05, branch `feature/split-charge-run39`)
Agreed with the user on 2026-12-05. What to try: run 39 under "Your tests" in TESTPLAN.md.
- [x] Split screen: off, stacked or side by side, one pane for each channel that is on;
      every pane is a whole screen drawn smaller (all divisions, same settings); math in
      its own pane or with a channel, chosen in the screen's popup (`src/app/panes.rs`).
      Zoom window, XY and spectrum are not split
- [x] Charge counting, a window of its own (`src/charge.rs`, `src/app/charge_window.rs`):
      mAh through a shunt on CH1, with CH2 also mWh and voltage against mAh; every sample
      where the signal is read without gaps, otherwise an estimate with the share of time
      seen; Zero; Save CSV. Counts from nothing at each Start; not written to a file as it
      goes

## Run 38: more 2-wire decoders, export for other programs (2026-12-04, branch `feature/decoders-export-run38`)
Agreed with the user on 2026-12-04. The bench was not run (a window of the program held
the scope). What to try: run 38 under "Your tests" in TESTPLAN.md.
- [x] Quadrature encoder (`src/decode/quadrature.rs`): stretches in one direction,
      count within the capture, counts a second, rpm with pulses per turn
- [x] PS/2 (`src/decode/ps2.rs`): both directions, parity, key and command names
- [x] Wiegand (`src/decode/wiegand.rs`): 26 and 34 bits with facility and card number
- [x] VCD and sigrok `.sr` export (`src/convert.rs`), logic and voltages. sigrok's
      decoders read from them what ours read. Found on the way and fixed: missing samples
      threw the level finder of run 37 off

## Run 37: automatic thresholds, protocol stacking (2026-12-04, branch `feature/thresholds-stacking-run37`)
Agreed with the user on 2026-12-04. The bench was not run (a window of the program held
the scope). What to try: run 37 under "Your tests" in TESTPLAN.md.
- [x] One kind of divider: the side panel's border is dragged with the short green handle
      of the borders between the graphs, in place of egui's line
- [x] Automatic threshold and trigger level from the signal's two levels
      (`src/levels.rs`). A level counts once held for 3 samples; where less than a
      signal is held and nothing else is there, or more than 1 % of the samples stick
      out, the lowest and highest sample count as before. Used by the decoders, the
      software trigger's protocol and "50 %" buttons, search, auto set, auto ranging
      and H. Not changed: the readings (frequency and so on are still taken at the middle
      of the swing), and the eye and jitter windows
- [x] Protocol stacking on the UART bytes: Modbus RTU and ASCII, NMEA 0183, AT commands
      (`src/decode/stack.rs`); a row of message boxes above the bytes, the list switches
- [x] MIDI: 31250 baud set when chosen, and message names

## Run 36: always-on scrollback (2026-12-04, branch `feature/scrollback`)
Asked by the user on 2026-12-04, with a preference to switch it off. What to try:
"Always-on scrollback" under "Your tests" in TESTPLAN.md.
- [x] Always-on scrollback (SW). One timeline (`src/timeline.rs`): converter readings
      as bytes, 256 MB at most, each stretch with its settings, in memory only. A strip
      under the screen to drag back through while the scope goes on, "Back to live".
      Up to 100 kS/s read without gaps and triggered by the program
      (`src/acquisition/live.rs`); faster, the captures with the gaps between them.
      Choices made while building, to change if they are not what was meant:
      - Normal and Single, up to 100 kS/s: the trace moves until the first trigger, then
        the capture stays on screen; the strip goes on
      - external, video and alternate trigger keep ordinary captures
      - the capture history (PgUp / PgDn, search, series) is kept as it was, beside the
        timeline: it still starts again with other ranges
      - the sound input puts only its captures on the timeline
      - the multi port gives no trigger pulses while reading without gaps

## Run 35: spectrum fixes, graph heights, persistence load (2026-12-04, branch `feature/spectrum-fixes-run35`)
Built with the demo signal only (a window of the program left open held the scope);
confirmed working by the user on 2026-12-04.
- [x] Bug: the spectrum's marker buttons. Done: stepping reaches every peak (it stopped
      at the 20th strongest), the arrows work with no marker set, "Δ" is lit and can be
      switched off, "R" and "M" no longer lie on top of each other
- [x] Bug: the popups' scroll bar now stands near the popup's right edge
- [x] Bug: a held spectrum starts again with another channel, wherever it is chosen
- [x] Adjustable heights of the graphs. Done: drag the border between two of screen,
      zoom window and spectrum; double click for the usual heights; saved
- [x] Persistence "Last 10 captures" without colour counted into the persistence picture.
      Done: headless frame from 9.7 to 2.6 ms. The ten no longer fade with age, and the
      picture starts again on a new view, as the other choices do

## Run 34: 3D spectrogram (2026-12-04, branch `feature/spectrogram-3d`)
Asked by the user on 2026-12-04. Tried with the demo signal only: a window of the
program left open held the scope. What to try: "3D spectrogram" under "Your tests" in
TESTPLAN.md.
- [x] 3D spectrogram view (SW): the waterfall as a surface in frequency, time and level
      ("Flat" / "3D" in the spectrogram window), after pictures of SignalScope Advanced
      2020 (only the look)
      Done: `src/surface.rs`, projected on the processor into an `egui::Mesh`, so nothing
      is left out on FreeBSD or ARM. Turn, move, zoom; surface, mesh or lines; five
      colour schemes and a logarithmic frequency axis (both also for the flat picture);
      height; floor and wall grid, colour scale, cursor along both axes that a click
      holds. Settings behind an icon on the picture.

## Run 33: settings popups on the views; the Display tab goes (2026-12-04, branch `feature/view-settings`)
Asked by the user on 2026-12-04. What to try: "Settings on the views" under "Your tests"
in TESTPLAN.md.
- [x] Wider padding inside popups (16 points), menus and drop-down lists (10); tooltips
      as before
- [x] Settings icon on the spectrum, XY view and zoom window, top left
      (`src/app/corner.rs`, one button and popup for all; `src/app/spectrum_settings.rs`).
      `OWNOSCOPE_POPUP=screen|references|spectrum|xy|zoom` opens one for pictures (it
      replaces `OWNOSCOPE_GRAPH`). The zoom window's drag hint is also in its rail tooltip
- [x] Reference traces behind their own icon beside the screen's settings
- [x] The Display tab is gone

## Run 32: the scope graph (2026-12-04, branch `feature/graph-settings`)
Asked by the user on 2026-12-04. What to try: "The scope screen's settings and digital
phosphor" under "Your tests" in TESTPLAN.md.
- [x] Settings button in the top left corner of the scope screen, with everything about
      how the screen looks; the inspector's Display card is gone, and the dark screen
      switch is also still in Preferences. `OWNOSCOPE_GRAPH=1` opens it for pictures
- [x] Research: graphics acceleration on FreeBSD and ARM Linux (`docs/development.md`).
      Nothing needs leaving out; tried by taking drivers away on x86-64, not on a Pi or
      a FreeBSD desktop
- [x] Digital phosphor (`src/app/digital.rs`, `src/phosphor.rs`): decay, brightness,
      trace colours / temperature / green; takes the place of persistence; computed on
      the processor
- [x] Research: what accelerating the drawing would add: not worth it
      (`docs/development.md` "Drawing load")

## Release 0.5.1 (2026-12-05)
- [x] Release of runs 32 to 41 and the window tidying
      Done: published with `install.sh`, `SHA256SUMS` and the packages of all five
      systems. Two tests that depended on speed were fixed first.

## Release 0.5.0 (2026-12-03)
- [x] Release; the one-liner tried against it and the new-version notice seen from a
      0.4.0 build
      Done: published with `install.sh`, `SHA256SUMS` and the packages of all five
      systems. One-liner tried on Ubuntu and Fedora with the scope; the FreeBSD test
      machine was already deleted. Results in TESTPLAN.md.

## Command line fixes before 0.5.0 (2026-12-03, branch `fix/cli-version-pipe`)
- [x] Bug: an unknown option was ignored and the window opened; there was no `--version`
      Done: `--version` and `-V`; the window refuses arguments it does not know (exit 2).
- [x] Bug: output cut off by a pipe panicked
      Done: `src/output.rs` replaces `println!` and `eprintln!`; the job runs to its end.

## Run 31: documentation review (2026-12-03, branch `docs/run-31-review`)
Written without the user; their reading of it is under "Your tests" in TESTPLAN.md.
- [x] `docs/installation.md` around the one-liner and the packages, with how to read the
      script first
- [x] Update instructions per system and way of installing, what is kept, what to redo;
      removing
- [x] `docs/about.md`, `README.md`, `docs/troubleshooting.md`

## Run 30: install script (2026-12-03, branch `feat/run-30-install-script`)
Tried on Ubuntu, Fedora and FreeBSD virtual machines with files of a build-only run; not
yet against a real release. A build-only run of the workflow made `install.sh` rightly.
What to try: "Install script" under "Your tests" in TESTPLAN.md.
- [x] One-line install script for Linux and FreeBSD (`packaging/install.sh`), attached to
      each release: native package or `.tar.gz` into `/usr/local`, checksum check, says
      what it does before `sudo` / `doas`, uninstall, update, warning about an older
      per-user menu entry

## Run 29: native packages (2026-12-03, branch `feat/run-29-native-packages`)
Made by the release workflow beside the `.tar.gz`; the CI's x86-64 and FreeBSD packages
were installed and used with the scope (virtual machines). The ARM ones are **not run**.
What to try: "Native packages" under "Your tests" in TESTPLAN.md.
- [x] `.deb` for x86-64 and ARM (`cargo-deb`), the libraries loaded at run time listed
      by hand
- [x] `.rpm` (`cargo-generate-rpm`)
- [x] FreeBSD package (`pkg create`), tried in the virtual machine

## Run 28: packaging groundwork, ARM and icons (2026-12-03, branch `feat/run-28-packaging`)
What to try: "Packages and icons" under "Your tests" in TESTPLAN.md.
- [x] One packaging script for all systems, used by every release job
      (`packaging/package.sh`, `packaging/version.sh`)
- [x] A build-only start of the release workflow: builds and packages a branch,
      publishes nothing (`gh workflow run release --ref <branch>`)
- [x] ARM Linux package (64-bit) in every release. **Not run on a Raspberry Pi**
- [x] The udev and devd rules as files in `packaging/` and in their packages; the
      FreeBSD package has the menu entry, icons and script
- [x] The icon on every system: checked what the packages carry and what the windows
      tell the desktop. How it looks in the desktops is **unverified** (Your tests)

## Crosstalk switch (asked 2026-12-03)
- [x] Preferences → Auto set → "Ignore crosstalk on an idle channel" (on by default; also
      for remote auto set in the window). The manual describes crosstalk as a shortcoming
      of the VDS1022i, with an example (`docs/features/acquisition.md`)

## Run 23: auto set bugs (2026-12-03, branch `fix/run-23-autoset`)
- [x] Bug: auto set could take noise on an idle channel for a signal. It was crosstalk:
      brief spikes at the other signal's edges, up to 0.4 Vpp. A channel under a fifth of
      the other's size and spiky is now not a signal
- [x] Bug: auto set sometimes left a fast signal overloaded (it aliased at the slow
      timebase of the range search). A channel that leaves the screen during the timebase
      search gets a wider range and the step is repeated

## Run 24: opening the scope (2026-12-03, branch `fix/run-24-opening`)
- [x] Bug: opening straight after another program used the scope could end in "USB read
      failed: device disconnected". Opening, and the first seconds after it, are now
      tried twice more before the error is shown (the failure did not come back in 54
      quick starts, so the retry is untried on hardware)
- [x] Bug: after a program was stopped while the scope streamed, the next start said
      "unexpected flash header". Samples were left waiting: the pipe is drained on
      opening, and the flash is read again if its answer is wrong

## Run 25: Bode sweep and generator bugs (2026-12-03, branch `fix/run-25-bode`)
What to try: "Bode sweep" under "Your tests" in TESTPLAN.md.
- [x] Bug: a sweep with an unrelated signal on CH2 never ended, as each range change
      started the point's time limit afresh. The limit now stands for the whole point
- [x] Bug: a sweep with nothing on CH2 plotted noise. It now ends with "no signal on
      CH2" when no frequency shows more than noise and crosstalk; **Self-test on both
      outputs** drives the test generator's second output too
- [x] Bug: the generator's firmware rebooted on `run` with 2400 changes or more: out of
      memory. All 4000 play now (firmware uploaded 2026-12-03)

## Run 26: shaky bench cases (2026-12-03, branch `fix/run-26-shaky`)
What to try: "Small signals" under "Your tests" in TESTPLAN.md.
- [x] "can extended" (4 of 20 failed): the decoders' bit rate came from the shortest
      pulse, which can measure a sample short of a bit. Fixed in the program
- [x] "averaging" (3 of 20): the generator's sine wanders, so the average shrinks away
      from the trigger. The case now judges it next to the trigger
- [x] "power readings" (5 of 20): the mains frequency picked every fifth sample, so an
      edge that moved by one seemed to move by five. Fixed in the program
- [x] More bench cases: "ranges square" and "ranges small sine". The ranges below
      100 mV/div need a resistor divider and are not covered

## Run 27: notice of a new release (2026-12-02, branch `feat/release-notice`)
What to try: "Notice of a new version" under "Your tests" in TESTPLAN.md.
- [x] Check the latest release version on GitHub: the first start asks whether to check
      at startup (user's choice), saying that nothing is downloaded or updated and
      linking the releases page; a card links a newer release; the answer is changed in
      Preferences → About OWNO Scope
- [x] Dialogs had a menu's narrow margin and an 18 pt heading (seen by the user):
      `ui_kit::dialog` for all of them, and the rule is in CLAUDE.md

## Runs 18 to 22: user interface (2026-12-02)

### Run 19: UI polish, the inspector (branch `ui-polish`)
Run 18 built the layout but left the controls as stock egui widgets, so the window does
not look like `assets/mockups/png/a-graphite-dark.png`. Compare `--screenshot` with it
after each item (inspector about 420 px wide at 1360x820; also check 900x560, light
theme, the four accents). Commit each item on `ui-polish`; do not push.
- [x] Proportions: inspector about 420 px; fixed card heights so the tab body gets room
- [x] `ui_kit`: select (dropdown like the stepper), slider row (label, slider, value box
      with unit), chip (toggle pill)
- [x] CH1/CH2/Timebase cards with `ui_kit` only: number badge, on/off toggle, "..." menu
      (invert, probe, other less-used settings; replaces "More"), accent outline on the
      selected channel
- [x] Trigger card as four rows (source, edge + coupling, mode, level); pulse, slope,
      video and holdoff behind "..."
- [x] Tabs as underlined text; Measure tab with the chip grid, Statistics and Delay toggles

### Run 20: UI polish, bar, rail, screen, measurements
- [x] Top bar: icons on the buttons, status pill centred, icon-only File/Save/Settings (File became
      **Open** and **Save and export**; Self-test and Calibration moved to Tools)
- [x] Tool rail: active tile, separators between groups (the views FFT, XY, zoom and trend
      are in the rail now too)
- [x] Screen overlay: small rounded chips instead of text blocks; trigger info into the
      Trigger card; marker badges on the traces (the grid now fills the screen block; the
      zoom, spectrum and XY plots keep their margins)
- [x] Measurements card: equal right-aligned columns that fit, coloured channel labels,
      delay line with one large value and the sparkline beside it, no wrapping (the
      Measurements menu, Statistics box and Trend button beside the table are gone: Measure
      tab and tool rail)
- [x] Pixel comparison with the mockup (`tools/docshots.py`), new docs pictures (compared by
      screenshots; only the three pictures that need no generator were retaken, the rest is
      under "Your tests" in TESTPLAN.md)
The remaining windows are Run 22.

Left different from the mockup (not on the user's list for Run 21): the steppers show a
drop-down arrow; the channel cards have no ×1/×10 and Invert row (behind "..."); the
sliders and Stop icon are egui's and Phosphor's outline ones; the zoom, spectrum and XY
plots keep their old margins and labels; the inspector is wider than 420 px where an
older saved width says so.

### Run 21: UI polish, the fix list (branch `ui-polish`)
Done 2026-12-02. Notes: the "..." menu is now an `egui::Area` of its own (`ui_kit::popup`),
the V/div, time/div and protocol drop-downs are a button with a list (`ui_kit::select`);
the inspector starts at 336 points (least 320), under a new panel id so that saved
widths are dropped; `nothing_widens_the_inspector` checks every tab, trigger tab, kind
and language at 320. At 900x560 the cards fill the height and the tabs need a scroll.
Run 22 redoes the Display, Capture and Decode bodies, which here only got rows that
wrap. The list below is the user's review of the windows of runs 19 and 20
(2026-12-02). "Cause?" notes come from reading the code and are **not verified**: reproduce each bug first. A changed
control changes its page in docs/ and needs its German and French lines.

Drop-downs and menus (do first, several items depend on it):
- [x] Bug: no drop-down inside a "..." menu works; picking one closes the menu. Seen with
      probe, filter, cut-off, the timebase menu (acquire, average) and the multi port's
      trigger out. Cause? `ui_kit::popup` is an `egui::Popup`, and egui keeps one popup
      open at a time, so the `ComboBox` inside replaces it. Fix once in `ui_kit` and check
      every `ComboBox` and menu in all three card menus (video sync and sensitivity too)

Top bar and Tools:
- [x] Remove the OWNO logo from the top left
- [x] Bug: Run/Stop changes width when clicked, so the buttons after it move. One width
      for both words, in all three languages
- [x] Take **Software trigger** out of Tools (menu and rail, both made by
      `inspector::tools`). Goes with the Trigger pane item below
- [x] Help menu: a link to the documentation on GitHub
      (https://github.com/matjanss/OWNOScope/tree/main/docs)

Scope screen:
- [x] Bug: the readout at the mouse pointer keeps changing size, e.g. when the last
      decimal is zero or the level moves around 0 (-0.x, +x). Pad the numbers: fixed
      decimals, room kept for the sign, so the box holds its width. Cause? `fmt_unit` /
      `fmt_si` change with sign, unit prefix and magnitude (`pointer_lines`,
      `pointer_readout` in `screen.rs`); the other live readouts may need the same
- [x] Bug: moving the trigger level changes the width of the inspector. Nothing in it may
      do that. Cause? the Level slider and value box in `trigger_box`: the box grows with
      its text and pushes the card wider

Inspector:
- [x] 20 to 25 % narrower at start-up (decided 2026-12-02: 20 % is fine too). Today
      `default_size` 420, `min_size` 380 (`app/mod.rs`), so about 315 to 335 with a lower
      minimum; a width saved by an older version must not keep it wide. Everything must
      fit comfortably with the added controls below, also in German and French: check
      with screenshots after those are in, and pick the width in that range
- [x] CH cards: probe setting (×1, ×10, other ratios) on the card itself, removed from
      the "..." menu
- [x] CH cards: **Auto** (auto range) to the right of the V/div drop-down, removed from
      the "..." menu
- [x] CH cards: a small **0** button beside the Pos value; remove "Position: Centre" from
      the "..." menu
- [x] V/div and time/div: the chosen value centred in the drop-down, the entries of the
      open list left-aligned (`ui_kit::stepper` / `select`)
- [x] Timebase and Trigger cards each over the full width, Trigger under Timebase
      (decided 2026-12-02). In the Timebase card, Pos goes on the same line and at the
      same height as the time/div drop-down, so the card stays low and tidy. The channel
      cards stay side by side. Check that the tab body below still gets enough room
      (also at 900x560)
- [x] Trigger pane: three tabs, **Regular**, **Alternate** and **Software**, instead of
      Alternate in the "..." menu and the software trigger's own window. All settings of
      the software trigger go into the pane (`softtrig_window.rs`, including zones drawn
      on the screen), then remove the window. The software trigger picks from the
      captures of the scope's trigger, so choosing its tab must leave that trigger set
      and visible. Then try every source, type, mode and edge combination, with the scope
- [x] Remove the **Measure** tab. Its settings (readings to show, statistics, delay and
      its channels and edges) open from a button in the measurements card under the screen
- [x] **Decode** tab: choose the protocol from a drop-down, not a row of buttons

### Run 22: UI polish, the remaining windows (branch `ui-polish`)
Runs after 21, so that these windows use `ui_kit` as the fixes leave it. The software
trigger's window is not among them: run 21 moves it into the Trigger pane.
- [x] `ui_kit` gaps these windows and run 21 show (tooltips on `segmented` choices,
      which Run 19 lost; a select with search; a labelled row/grid helper)
- [x] Analysis windows: spectrogram, eye, jitter, power, Bode, counter, probe
      compensation (`*_window.rs`): cards, selects, slider rows, chips, toggles
- [x] Tool windows: mask test, logger, search, trend: same
- [x] Inspector tabs not yet redone: Cursors & Math, Decode (all protocols), Display
      (views, references), Capture (history, connection): cards and `ui_kit` widgets
- [x] Preferences pages, calibration, self-test and firmware dialogs, file dialogs'
      pre-text: same
- [x] Check every window in dark and light, the four accents, both densities, and
      900x560; `--screenshot` with `OWNOSCOPE_VIEWS=...` for the views; update docs
      pictures (`tools/docshots.py`) and the pages that describe those windows
- [x] Last, a check of every window, menu and pane (asked 2026-12-02): wherever a value
      can both be picked from a list and typed or dragged, the two are one box
      (`ui_kit::type_or_pick`, as for the probe ratio and the filter's cut-off). One
      known: the current probe's sensitivity in a channel's "..." menu (a field and a
      list beside it). Look for more

Done 2026-12-02. Notes: `ui_kit` gained `pick` (searched from 14 entries), `choose`
(segmented, or a drop-down where the words do not fit), `line`, `form`/`row`, `field`
(name and control that wrap together), `group` and `slider`. A name in a narrow panel
goes through `line`. Menus (Tools, Export, the logger's readings, card "..." menus)
stay egui's. The software trigger's pane kept its stock choices.

### Run 18: UI redesign
Decided 2026-12-02 (night): the user is asleep and wants every remaining item below done in
one go, without waiting. Commit each item on `ui-redesign` as it works; what needs a Mac,
the scope or a look goes under "Your tests" in TESTPLAN.md. Do not push.
Questions and recommendations are in UI.md; do not start building before its
"Decisions" section is filled in. Steps, in order:
- [x] Research (online): the list in UI.md section 4; write takeaways into section 7
      (done 2026-12-02)
- [x] Reference sheet from the linked UI kits (palette, radii, buttons, sliders): notes
      in UI.md section 7; the kits' images are not copied into the repo
- [x] Mockups: 3 styles x dark/light, layouts A' and C', component sheets (UI.md
      section 5). Sources in `assets/mockups/project/` (`mock.css` holds all the
      tokens), published as a private artifact (2026-12-02). Not yet looked at by
      the user. PNGs of all 18 boards in `assets/mockups/png/` (rendered with
      Firefox from the same CSS; regenerate when `mock.css` changes)
- [x] Choose style, layout, accent, font; record in UI.md "Decisions" (Graphite, layout
      A', dark default, screen dark in light theme: 2026-12-02)
- [x] Global style pass: palette (layered greys, grey screen background), radii,
      spacing, light theme check against contrast targets (palette contrast test in
      `theme.rs`; `OWNOSCOPE_THEME=light|light-screen` for screenshots; 2026-12-02)
- [x] Wheel over a control changes it (V/div, s/div, trigger level; contrast test: done)
- [x] Fonts: Inter Regular/Medium/SemiBold bundled (Medium is the body; `.semibold()`
      replaces `.strong()`); readouts keep egui's Hack (no tabular Inter feature in egui).
      Still to check: macOS and Windows screenshots (needs the user's Mac)
- [x] Icon font (bundle the Phosphor font file ourselves, no crate; UI.md section 7)
      plus `ui_kit.rs`: buttons, icon buttons, segmented control, toggle,
      slider with value field, dropdown, stepper (Phosphor Regular in its own font family `icons`: Inter has pictures on the same private-use characters; `ui_kit.rs` has card, segmented, icon button, toggle, stepper; no slider with value field or dropdown of our own: egui's are restyled; 2026-12-02)
- [x] Top bar rebuilt (logo mark, run controls, status pill, Tools/Settings/Help);
      wordmark to About
- [x] Right panel replaced by the inspector (CH1|CH2 cards, Timebase|Trigger cards,
      tabs Measure / Cursors & Math / Decode / Display / Capture);
      layout behind a switch until the old one is removed (no `Layout` switch was built: the old panel was removed at once)
- [x] Views and tools: left rail plus Tools menu
- [x] Preferences window rebuilt (sections, search); P1 settings from UI.md section 3 (sections, search, accent, density, size, folder for file dialogs, reset; the other P1/P2 items of UI.md section 3 and export/import of settings are not built)
- [x] German and French lines for every new or renamed text
- [x] Contrast, keyboard and small-screen (1366x768) checks; frame time check (palette contrast test over 8 palettes, draw test at 1366x768 and 900x560, frame time 0.76 ms; keyboard and screen reader to be tried: TESTPLAN.md; the inspector is about 550 px wide because the Trigger card needs that much: narrower rows would give the screen more room)
- [x] Re-take the manual's screenshots, update docs/ (overview, settings pages) (all of `tools/docshots.py` retaken on the scope and generator; crops of the views set by eye; `DOCSHOTS_DATA` runs them with a copy of the calibration, so the saved window state is not touched)
- [x] Remove the old layout; `cargo fmt`, `clippy`, `test`

## Earlier work

Runs were lettered until 2026-11-30; TESTPLAN.md refers to these letters.

- [x] Live two-channel view; edge trigger with Auto / Normal / Single; Auto set; time
      and voltage cursors; CSV export
- [x] Readings: frequency, period, Vpp, max, min, mean, RMS, top, base, amplitude,
      duty (both), widths, rise and fall, overshoot, preshoot, phase; choice of
      readings and statistics; delay A→B with statistics, trend line and histogram
- [x] Readings made trustworthy: noise not measured as a signal, overload marked,
      statistics reset when the view changes, recalculation while stopped, tests
- [x] Capture and control made reliable: no lost settings, scope stopped on exit,
      command replies checked, software trigger window at the fastest timebases
- [x] Math + − × ÷ and invert; averaging; low-pass; zoom; XY; FFT; three views;
      probe ratios; screenshot export; setups; reference traces; persistence; UART
- [x] Averaging no longer doubles the rise time of fast edges; force trigger, invert per
      channel, math readings and cursors, keyboard shortcuts, negative duty
- [x] Signal generator (`tools/siggen`) and bench tests (`--bench`)
- [x] Single pressed while running no longer stops on an earlier capture
- [x] Run A: current display, crest and power factor, FFT window, scale, cursors, list
- [x] Run B: saved captures as the signal, pointer readout, area zoom
- [x] Run C: hand-set thresholds with logic trace, more UART formats, decoded list
- [x] Run D: I2C and SPI decoding
- [x] Run E: display options, graded persistence, eight named references
- [x] Run F: 5 and 10 ns/div, trigger level to ±5 divisions, hardware holdoff,
      pulse-width and slope triggers
- [x] Run G: roll mode, 500 ms to 100 s/div, with Normal and Single triggering
- [x] Run H: self-calibration, peak detect, high resolution
- [x] Run I: IBM Plex Sans, light and dark with a settings window, close buttons on the
      views, the name OWNO Scope
- [x] Run 0 (2026-11-30): daily use, the items below

### Run 0 in detail
- [x] Switch a channel off altogether (asked 2026-11-29). "Show" already switches it
      off in the scope (`SET_CHL_ON`), but the label does not say so: rename it and
      make the side panel show that the channel is off. Then measure on the scope
      whether one channel alone allows a higher sample rate (now capped at 100 MS/s)
      or at least more captures per second (§14)
      Done: The box has "Channel on" and greys out. On the scope: one channel gives 45
      captures/s against 34; the sample rate stays capped at 100 MS/s (divider 0 gives
      no captures). Bench case "one channel".
- [x] Measure and transform only a selected stretch, e.g. between the time cursors:
      readings, statistics, spectrum (OWA, SW)
      Done: "Measure between them" under the time cursors; the math trace, decoding
      and the delay's edges follow where they are readings. Bench case "readings
      between cursors".
- [x] Trend of any reading: a chart of its value over captures, with time, next to the
      delay's, and a histogram of any reading; save both as CSV (SW, §17, §9)
      Done: The Trend window (button under Statistics and beside the delay) replaces
      the delay histogram; it holds the last 10000 triggered captures, times included.
      No bench case of its own: capture times are checked by "capture history".
- [x] Capture history: keep the last N captures with their times (memory limit shown),
      stop and step back and forth through them, play them, save and open a series.
      With Normal triggering this stands in for segmented memory; show the dead time
      between captures (FB, SW, §17)
      Done: 500 captures unless chosen otherwise (about 20 MB; none to 10000). A
      change of ranges or timebase starts the list again. Statistics and persistence
      ignore stepping. A series is one CSV file of whole records. Bench case "capture
      history".
- [x] Search and mark in the capture and the history: edges, pulse width, runt,
      frequency or any reading outside limits, the rarest value; step through the
      matches (SW, §17; after the history)
      Done: Frequency limits are a case of readings outside limits. Searching stops
      the scope; it looks between the cursors when those limit the readings. "Rarest"
      lists the ten captures furthest from the median. Bench case "search" (runts in
      simulation only).
- [x] Slow logger: readings over hours or days as a chart and CSV, with the computer
      kept awake (OWA, SW; gaps between captures are fine here, unlike gapless logging)
      Done: Rows of mean, lowest and highest; a row every capture to every hour. Fed
      by the capture thread. Sleep is held off with systemd-inhibit (checked: cargo
      test sleep_is_held -- --ignored), caffeinate, or SetThreadExecutionState
      (Windows part not compiled here). Bench case "slow log".
- [x] Mask test: a mask made from a capture with tolerances (also drawn zones),
      pass/fail counts, stop on a fail, beep, keep failing captures in the history
      (FB, SW, §9; the multi port output is in run 6)
      Done: Limits (one set per channel) and rectangular zones; only triggered
      captures are judged, in the capture thread. The newest 200 failures are kept
      apart and "Look at the failures" makes them the history. Beep off unless ticked.
      The mask is not saved with a setup. Bench case "mask test".
- [x] Spectrum trace modes: average, peak hold, min hold, with a count and reset
      (SW, §15)
      Done: Held over every capture in the history, restarted by another range,
      channel or window. Bench case "spectrum quality".
- [x] Spectrum markers: peak, next peak left and right, delta marker, excursion
      threshold for the list; harmonic numbers in the list and on the plot; a line
      where 8-bit data stops being reliable (about 45 dB below the peak); a span that
      need not start at 0 Hz (OWA, SW, §15)
      Done: A peak must rise 6 dB (adjustable in the frequency list) above the dips
      beside it. Harmonics are those of the strongest component. Click for the marker,
      drag to move the span.
- [x] Spectrum quality readings: THD, SNR, SINAD, SFDR, ENOB, with a note of what the
      8-bit converter itself limits them to (SW, §15)
      Done: Of the strongest tone in the capture on screen, from a Blackman-Harris
      transform whatever window is shown; harmonics 2 to 10, aliases folded. ENOB is
      scaled to the full range. Bench: the DAC's sine reads THD 0.7 %, SINAD 32 dB.
- [x] Any probe ratio typed in, not only the fixed list (SW, §2)
      Done: A field next to ×1 and ×10 (list of usual ratios beside it); settings
      saved with whole ratios still load. No bench case: the generator cannot tell one
      ratio from another.
- [x] Compare with a reference: difference trace and a number for how far apart they
      are (SW, §17; shares its tolerances
      with the mask test)
      Done: The Δ button of a reference. Difference around the middle of the screen on
      the channel's scale; room taken from the mask test's settings. Bench case
      "compare with reference".
- [x] Names for the channels, shown on screen and saved in files (OWA, SW)
      Done: Up to 24 bytes, typed in the channel box; part of the settings, so setups
      and capture files keep them (the CSV column names stay ch1_V). No bench case.
- [x] Raster lines repeating at the cursor spacing, to count bit times; nudge cursors
      from the keyboard (OWA, SW)
      Done: "Repeat across the screen" under the time cursors; Ctrl (Command on a Mac)
      or Alt with the arrows move the first or second cursor by a thousandth of the
      screen, with Shift ten times that. No bench case.
- [x] Capture without the window for scripts: `--capture file.csv` with `--setup`,
      auto set first if asked, N captures, readings as text or JSON (SW, §11)
      Done: One capture is saved as "Save CSV" does, several as a series; --timeout,
      --demo too. Without --setup the defaults apply, not the remembered settings.
      Bench case "capture for scripts".
- [x] Bench cases: pulse and slope triggers on CH2 and on an inverted channel
      Done: All eight trigger cases also run on CH2, an inverted CH1 and an inverted
      CH2; all passed.
- [x] CAN decoding, classic: bit rate, identifiers (11 and 29 bit), data, stuffing,
      CRC, acknowledge; add a CAN pattern to the generator (OWA, SW, §8)
      Done: One channel, dominant low or high. Generator command `can`, uploaded after
      the run (2026-11-30); bench cases "can ..." use it, with remote, unanswered, bad
      CRC and error frames.
- [x] LIN decoding: break, sync, identifier with parity, data, both checksums; add it
      to the generator (SW, §8)
      Done: Bench cases "lin ..." use the generator's `lin` command, with both faults
      and a header without an answer.
- [x] 1-Wire decoding: reset, presence, bytes, ROM commands; add it to the generator
      (FB, SW)
      Done: Standard speed. Bench cases "1-wire ..."; the generator's `onewire`
      command awaits upload like `can`.

### Runs 1 to 7 (2026-11-30)

| Run | Subject |
| --- | --- |
| 1 | Bode plot |
| 2 | Math, filters and screen |
| 3 | Files and reports |
| 4 | Triggers made in software |
| 5 | Automation and remote control |
| 6 | USB protocol: multi port, more triggers, hardware limits |
| 7 | Deeper analysis |

#### Run 1: Bode plot
- [x] Bode plot from one capture: transfer function CH2 ÷ CH1 (cross-spectrum over
      input spectrum, averaged over captures, with coherence) for any broadband
      stimulus: noise, chirp, the harmonics of a square wave (SW, §16)
      Done: "Bode plot…" in the side panel, "From captures". Bins are used where CH1
      is within 45 dB of its strongest and not on the skirt of a stronger line; points
      below the least coherence (0.9) are hidden. Bench case "bode from captures"
      (square wave; noise and chirp in simulation only).
- [x] Gain and phase at one frequency from the FFT bins of both channels, and a stepped
      sine sweep driven by the signal generator (130 Hz to 100 kHz; add a better sine
      or a wider range to the firmware if it pays off) (SW, §16)
      Done: The frequency is refined between bins. The sweep uses the generator's
      square wave by default and measures its fundamental (5 Hz to 10 MHz, exact), so
      no firmware change was needed; its sine is a choice. It picks timebase and ranges
      itself, AC coupled, and puts the settings back. Generator on GPIO25 to the input
      only. Bench cases "bode sweep delay" (0.13 dB and 0.4° up to 100 kHz) and "bode
      sweep sine".
- [x] Bode display: gain and phase on a log axis, points per decade, 0 dB and −180°
      markers with gain and phase margin, CSV (SW, §16)
      Done: Phase drawn without jumps; margins from the lowest crossing of each kind
      (a −180° crossing below −60 dB is ignored as noise). CSV holds all points with
      coherence. No setting is saved with the points.
- [x] Manual sweep for a generator without remote control: set it by hand, the program
      logs the point once the reading is steady (SW, §16)
      Done: "By hand": five captures in a row within 0.5 % in frequency, 0.3 dB and 3°.
      It uses the ranges and timebase as set. Bench case "bode by hand".
- [x] Spectrum units dBm (50 Ω assumed, said so), dBu, and a reference level (SW, §15)
      Done: "Unit" and "Top of scale" under the spectrum's settings; the reference level
      is the top line of the plot, following the signal or fixed, in the unit shown. No
      bench case.

#### Run 2: math, filters and screen (SW)
- [x] User math expressions across channels, with factor and offset on a channel, and
      AND / OR / XOR of logic levels (OWA, SW, §7)
      Done: "Formula" in the math list (`src/formula.rs`). Factor and offset are
      written in the formula ("ch1 * 2 + 0.5"); the channels themselves are unchanged.
      Logic thresholds in formulas follow the signal or are given as logic(ch1, level),
      not taken from the decoder's. Bench case "math formulas".
- [x] Differentiate and integrate (SW, §7)
      Done: diff(x), int(x) (from the first sample) and smooth(x, samples) in formulas,
      with ready-made ones in the ▼ list.
- [x] High-pass, band-pass and band-stop filters next to the low-pass (SW, §7)
      Done: One per channel, zero phase, 3 dB at the cut-offs, which can be typed.
      Gentle (first order for high-pass, second for the bands); within a record's
      length of its ends a narrow filter has not settled. Bench case "filters".
- [x] Phase reading in the XY view (OWA, SW)
      Done: Between the strongest frequencies, said as "CH2 lags / leads CH1" (the same
      sign as the Phase reading); says so when the frequencies differ or under 2.5
      periods are on screen. Bench case "xy phase".
- [x] Image of the whole capture, not only the window (OWA, SW)
      Done: File → "Save whole capture as image…": an SVG with every sample of the
      record, channels and math at the screen's scales (no cursors, references or
      decoder boxes). Not looked at in a viewer yet.
- [x] Keep the screen awake while connected (FB)
      Done: On unless switched off in File → Settings; only while the scope is connected
      and running. gnome-session-inhibit or systemd-inhibit (Linux, GNOME one checked),
      caffeinate -d, SetThreadExecutionState (macOS and Windows not tried).

#### Run 3: files and reports (SW)
- [x] Read the vendor's CAP, BIN and CSV waveform files, marking where one captured
      frame ends and the next begins; write CAP if it is simple (OWA, FB, SW, §10)
      Done: "Open capture…" and `--open` read them (`src/vendor.rs`); a CAP's frames
      become the capture history, one step each; its maximum / minimum pairs are read
      as their middle. Frame times are unknown. Checked against files and screens of
      OWON's program 1.1.5-cf19 and tried on Oszi Waveform Analyzer's three samples
      (none committed). Writing CAP was dropped (2026-12-02): no backward
      compatibility with OWON's software.
- [x] Export to text, Excel or binary; WAV for audio tools; printing (FB, SW)
      Done: File → Export: tab-separated text, .xlsx, NumPy .npy as the binary form,
      16-bit .wav at the real sample rate. Read back with LibreOffice, Python's wave
      and NumPy. Printing is "Print report…", which opens the report in the browser
      (see the next item).
- [x] Test report: screenshot, settings, readings with statistics and mask results in
      one file (HTML or PDF) (SW, §10)
      Done: File → "Test report…" writes one HTML file; "Print report…" writes it to
      a temporary file and opens the browser. No PDF (print to PDF from the browser).
      Saved once from the live window; not yet looked at in a browser.
- [x] Probe compensation helper: judge the square wave and say which way to turn the
      probe's screw (SW, §12)
      Done: "Probe compensation…" in the side panel. Which direction of the screw
      helps differs between probes, so it says rounded or peaked and then, while the
      screw is turned, "keep turning" or "turn the other way". Bench case "probe
      corners" (square corners only); no probe has been adjusted with it.

#### Run 4: triggers made in software (SW; re-arm and keep the captures that match)
Fewer triggers per second than hardware would give: say so in the window. Builds on the
search of run 0.
- [x] Runt and window triggers (SW, §4)
      Done: "Software trigger…" in the trigger box (`src/softtrig.rs`). The capture
      thread keeps only matching captures (history, statistics, mask test and logger
      see no others), marks the match on screen and says how many a second it looks
      at. Single runs the scope in Normal underneath; no averaging meanwhile; off at
      each start. Bench cases "software runt trigger" and "software window trigger".
- [x] Timeout trigger (needs roll mode) and two-channel pattern trigger (SW, §4)
      Done: Timeout: no edge, or high or low, for longer than a time; without gaps in
      roll mode (500 ms/div and slower, where an edge has to date the stretch), and
      within a capture at faster timebases, which the window says. Pattern: CH1 and
      CH2 high, low or any as it becomes true, lasting any time, longer or shorter.
      Bench cases "software timeout trigger", "software timeout rolling" and
      "software pattern trigger".
- [x] Zone trigger: the trace must pass, or stay clear of, a drawn area (SW, §4)
      Done: Up to eight areas, each dragged on the screen for either channel, solid to
      pass through and crossed to stay clear of; all must hold. Not in roll mode. The
      areas are in seconds and volts, kept with the settings. Bench case "software
      zone trigger".
- [x] Protocol trigger after decoding: a byte, address or identifier (SW, §4)
      Done: One value, with the decoder as the side panel sets it up (all six
      protocols); data byte or word, I2C address (read, write or either), CAN or LIN
      identifier. Characters and fields with errors do not count; no sequences of
      bytes. Bench cases "software uart / i2c / can trigger".
- [x] Continuous auto-ranging and trigger level while running (FB, SW)
      Done: "Auto range" per channel (volts/div and position; not the timebase) and
      "Keep on the signal" for the trigger level (`src/autorange.rs`). Wider at once,
      finer after 1.2 s under 2.5 divisions; swings under 30 mV at the input are left alone. Pauses
      for Single, the mask test, auto set and a sweep; in Normal a capture is forced
      every 2 s without one. Bench case "auto ranging".

#### Run 5: automation and remote control (SW)
- [x] SCPI commands over TCP, local only unless switched on (SW, §11)
      Done: File → Settings (off unless ticked; a second tick lets other computers
      in) or `--scpi [port]` without the window (`src/scpi.rs`, `src/server.rs`).
      Commands in the README. No password; connections that begin like a web request
      are closed. Bench case "scpi over tcp". Math, decoders, software triggers and
      files are not reachable.
- [x] MCP server so an AI agent can set the scope and read captures (SW, §11)
      Done: `--mcp` on standard input and output (`src/mcp.rs`), opening the scope
      itself or driving another instance with `--connect host:port`. Six tools.
      Tried with the tests' own client only, not with an agent. Bench case "mcp
      tools".
- [x] Python example that uses these two (SW, §11)
      Done: `examples/remote.py scpi` and `... mcp`, standard library only; both run
      against the demo signal.
- [x] Self-test: zero level and noise floor with open inputs; try it with the
      generator holding both inputs at 0 V, open inputs are a later test (SW, §12)
      Done: File → "Self-test…", `--selftest`, `:SELFtest?` (`src/selftest.rs`).
      Every range, DC, ×1, three captures at 200 µs/div; limits 3 counts zero, and
      noise 2 counts RMS or 1.5 mV where more (the generator holding 0 V gave 4.7
      counts, 0.9 mV, at 5 mV/div). Open inputs not tried. Bench case "self-test".

#### Run 6: USB protocol and hardware limits (USB)
Never write the scope's flash. Facts from FlorentBR that cannot be checked with the
present wiring are marked unverified in the code and in CLAUDE.md.
- [x] External trigger in on the multi port; testing it needs a wire to the port, so
      that is a later test (Yes, USB, §4)
      Done: Source "Ext". Tried with nothing wired only (it stops the channels'
      triggers); the signal test is under "Your tests". Bench case "external trigger
      unwired".
- [x] Pass/fail and trigger out on the multi port, also as a scripted output;
      measuring the output is a later test (Yes, USB, §4, §14)
      Done: "Multi port" in the trigger box and `:MULTi` commands. The levels are
      unverified (bit from FlorentBR; OWON's program does not set it). Bench case
      "multi port" (settings accepted only).
- [x] Alternate trigger (Yes, USB, §4)
      Done: Works on the scope. No hardware sweep mode, so Normal and Single are the
      program's; no timing between the channels. Bench case "alternate trigger".
- [x] Gain calibration against a known voltage (self-calibration covers the zero line
      only); test in simulation, the run against a meter and source is a later test
      (USB, §12)
      Done: "Calibration…" and `--calibrate-gain`; sets the scope's own gain value per
      range from a DC voltage, kept in the user folder. Simulated, and converged on the
      scope without saving; not against a meter. No bench case (it needs a reference).
- [x] Record length beyond 5K (§14)
      Done: Not possible: any `SET_DEEPMEMORY` up to 65535 gives the same 5100-sample
      block, and OWON's program offers 5K only.
- [x] True ADC bit depth (§14)
      Done: 8 bits, every code appears at every range; code widths uneven by about
      ±0.3 steps (TESTPLAN.md).
- [x] Hidden trigger types and holdoff range (§14)
      Done: No types beyond edge, video, slope and pulse. Holdoff works to 30 s on the
      scope (was limited to 10 s here). Trigger coupling stays in the backlog. Bench
      case "long holdoff".
- [x] Equivalent-time sampling: first find out whether a per-trigger time finer than a
      sample exists; build it only if it does (SW, §1)
      Done: It does not (the trigger bytes repeat samples 2490..2589), so not built.

#### Run 7: deeper analysis (SW)
- [x] Spectrogram / waterfall of spectra over time (SW, §15)
      Done: "Spectrogram…" window (`src/spectrogram.rs`), over captures or within one.
      Bench case "spectrogram".
- [x] Zoom FFT (chirp-Z) for a narrow span at finer steps (SW, §15)
      Done: "Finer steps in a narrow span", used for the live spectrum when the span has
      fewer bins than the plot has pixels. Bench case "zoom spectrum".
- [x] Eye diagram for slow signals, with the bit clock recovered (SW, §9)
      Done: "Eye diagram…" (`src/eye.rs`). The clock is fitted per capture (a new phase
      after 12 bits without an edge), the rate found or typed; one channel, two levels.
      Bench case "eye diagram" (UART at 9600).
- [x] Jitter of one signal: period and edge timing over captures (SW, §9)
      Done: "Jitter…" (`src/jitter.rs`): period, cycle to cycle, time interval error and
      both widths, histogram and CSV. Bench case "jitter".
- [x] Power readings: ripple, mains harmonics, real and apparent power (needs a current
      channel for power) (SW, §9)
      Done: "Power…" (`src/power.rs`): ripple, harmonics of the mains or a typed
      frequency, and power with a channel in amps. Bench case "power readings" (square
      waves; no real current sensor yet).

#### Run 9: spectrum and readings (SW) (2026-11-30)
- [x] Phase spectrum (SW, §15)
      Done: A strip under the spectrum with the phase of each frequency found, as a
      cosine at the trigger; also in the marker's text and the frequency list. Of the
      capture on screen, also while a spectrum is held. No bench case: the generator's
      phase against the scope's trigger says nothing new.
- [x] Software frequency counter from edge times, finer than the reading now (SW, §17)
      Done: The Counter window: a line through all rising and falling edges of each
      capture, and the mean over a gate of 0.1 to 100 s, with its uncertainty from the
      scatter. Accuracy is the scope clock's. Bench case "counter".
- [x] Correct for a probe's or cable's frequency response, using a curve measured with
      the Bode plot (SW, §17; after run 1)
      Done: "Correct CHn by this" in the Bode window, or a saved Bode CSV loaded in the
      channel box. Taken out in the capture thread before the filters, so readings,
      spectrum, decoding, saved files and `--capture` with a setup see it. Gain counts
      from the lowest frequency measured, boost at most 30 dB, the last point holds
      above the range. Not tried on a real probe: TESTPLAN.md, "Your tests".
- [x] Kaiser window (the other five of the spec are there) (SW, §15)
      Done: β from 2 to 14 (8.6 unless changed), in the spectrum view and the
      spectrogram.
- [x] Channel power, occupied and adjacent-channel bandwidth (SW, §15)
      Done: A channel of any centre and width, the one on either side in dBc, and the
      bandwidth holding 99 % (or another part) of the power in view, without 0 Hz. Of
      the spectrum shown, so an average one steadies noise. Bench case "channel power".

#### Run 10: video trigger, trigger coupling, gapless logging (USB) (2026-11-30)
- [x] Video trigger (Yes, USB, §4; needs a video signal to test)
      Done as far as the wiring goes: trigger words and line register as OWON's program
      1.1.5-cf19 sends them, controls, SCPI. **Unverified**: pulses imitating sync from
      the generator never triggered it (TESTPLAN.md, "Your tests").
- [x] Trigger coupling (FB, USB; the vendor software mentions it, support on this model
      unconfirmed)
      Done: None found, so not built. OWON's program has the word only among its
      texts and always sends 0 in bit 9 of the edge trigger word (FlorentBR calls that
      bit coupling); on the scope bit 9 changes nothing (TESTPLAN.md).
- [x] Continuous gapless data logging (FB, USB; FlorentBR notes about 100 kS/s at most)
      Done: "Every sample, without gaps" in the Logger window and `--record`, CSV or
      WAV, both channels to 100 kS/s. On the scope 20 s at 100 kS/s: 2 000 000 samples,
      every period of the 1 kHz square 100 samples (101 about once in 300, the two
      clocks differing by 31 ppm). Not tried for hours, nor with a busy window. Bench
      case "gapless recording".

#### Run 11: frequency response: other sources (SW, USB) (2026-11-30)
- [x] Bode plot using the computer's sound output as the source, for audio circuits
      (SW, §16)
      Done: "Sound output" among the sweep's generators, through `aplay`, `afplay` or
      PowerShell. **Unverified**: tried only into ALSA's null device (`cargo test
      aplay -- --ignored`); no cable to the scope, macOS and Windows not tried.
- [x] Sweeps with common bench generators (Siglent SDG, JDS6600): needs one to test
      with (SW, §16)
      Done: Siglent over TCP or `/dev/usbtmc0`, JDS6600 over serial, channel 1 only.
      **Unverified**: no such generator here; to be tested elsewhere.
- [x] Multi port as a generator's sync input, so a sweep step is captured once it has
      settled (USB, §16; after the multi port work)
      Done: "Capture on its sync" uses the external trigger in Normal mode; the sweep
      waits its settling time and takes triggered captures only. **Unverified**: no
      signal wired to the multi port.
- [x] Stimulus level stepped per frequency band in a sweep (SW, §16; needs a generator
      with remote level)
      Done: Up to eight levels, each from a frequency up. **Unverified** on a circuit;
      the test generator takes it only for its sine, in steps of 6 dB.

#### Run 8: processor load and view controls (SW) (2026-12-01)
- [x] Lower the processor load (asked 2026-11-30: about 70 % of one core): measure it
      with each view open, then redraw less often, compute each spectrum once per
      capture, and redraw each separate window only when it needs it (immediate
      viewports now redraw the main window with it). GPU shaders only if drawing
      traces still dominates (SW)
      Done: Eight views open went from 77 % to 22 % of a core (table in TESTPLAN.md).
      One repaint per capture, separate windows drawn by themselves at up to 10 a
      second (`src/app/tool_window.rs`), spectrum results kept per capture
      (`src/app/spectrum_cache.rs`), spectrogram rows kept as pixels. No GPU shaders:
      the traces are not what costs. Clicking in the new windows not tried.
- [x] Span and start frequency in the spectrogram window itself; it now borrows the
      spectrum view's, under Views (asked 2026-11-30) (SW, §15)
      Done: Its own, also by dragging the picture and with the wheel over it.

#### Run 13: interface languages (SW) (2026-12-01)
- [x] Interface in other languages (FB)
      Done: English, German and French, chosen in File → Settings (`src/lang.rs`,
      `assets/lang/`). Menus, controls, tooltips, window titles, reading names and the
      main status lines; log, error details, decoder status, formatted result texts,
      files, report and remote commands stay English. The translations were written
      without a native speaker's check (TESTPLAN.md, "Your tests"). Chinese would need
      a font of several megabytes, so it was left out.

#### Run 12: more on serial links (SW) (2026-12-01)
- [x] K-line (ISO 14230, vehicle diagnostics) packets on top of UART (OWA, SW)
      Done: "K-line" decoder (`src/decode/kline.rs`), also for OBD over ISO 9141-2,
      with service names; part of the protocol trigger (data or service byte). Bench
      case "k-line" (generator bytes at 3.3 V). Not tried on a vehicle.
- [x] Split a one-wire half-duplex link into both directions, using two channels with
      diodes and a resistor (OWA, SW)
      Done as far as the wiring goes: UART "One wire" and K-line "Both ends"
      (`src/decode/split.rs`) give a stretch of low line to the channel that is lower.
      Bench case "k-line from both ends" (two separate generator outputs). **Unverified**
      on a real wire with a resistor or diodes: TESTPLAN.md, "Your tests".

#### Run 14: exotic decoders (SW) (2026-12-01)
Real signals are under "Your tests" in TESTPLAN.md. During run 15 most were checked
on another program's captures of real signals (TESTPLAN.md), which led to fixes.
- [x] Smartcard (ISO 7816) decoding with its change of bit rate (OWA, SW)
      Done: "Smartcard" (`src/decode/smartcard.rs`): answer to reset, PPS or specific
      mode and the new rate, command headers. Bench case "smartcard pps" (generator;
      the rate there goes down, as the timebase cannot follow an 8 times faster one).
      Not tried on a card.
- [x] USB full-speed decoding (OWA, SW; 100 MS/s gives about 8 samples per bit and the
      record only 50 µs, so check first that it can work on this scope)
      Done: It can for tokens, handshakes and data to about 40 bytes (synthesized at
      100 and 50 MS/s). "USB" (`src/decode/usb.rs`), low speed too. Bench case "usb
      low speed"; **full speed not tried on a bus** (the generator is too slow).
- [x] CAN FD with its two bit rates and sample point (OWA, SW; after classic CAN)
      Done: Part of the CAN decoder. Bench case "can fd" (500 k / 2 M from the
      generator). Frames are built by this program: not tried against another's.
- [x] Infrared remote control decoding, with names for known buttons (OWA, SW)
      Done: NEC, Samsung, Sony, RC-5 (`src/decode/infrared.rs`). Bench case "infrared
      nec". Not tried with a real remote.
- [x] Chip-specific meaning of decoded bytes, e.g. the PN532 RFID chip (OWA, SW)
      Done: PN532 only, over UART, I2C or SPI (`src/decode/pn532.rs`). Unit tests only.
- [x] Magnetic stripe card decoding (OWA, SW)
      Done: Track 1 and 2 / 3, both directions, logic or head signal
      (`src/decode/magstripe.rs`). Bench case "magnetic stripe". No head tried.

#### Run 15: exotic sources, files and display (SW) (2026-12-01)
- [x] XY replay like a phosphor screen, for oscilloscope music (OWA, SW)
      Done: "Phosphor screen" under XY (`src/phosphor.rs`, `src/app/replay.rs`):
      brighter where slower, fading, live or replaying the record at ×1 to ×0.001.
      No sound is played during a replay.
- [x] Sound card input and audio files as signal sources (OWA, SW)
      Done: "Sound input" under Scope connection (`src/sound.rs`, through arecord, sox
      or ffmpeg) and WAV files in "Open capture…". **Unverified**: the input was tried
      with ALSA's null device only (no microphone was recorded); macOS and Windows not
      tried. Compressed formats are not read.
- [x] Cut, paste and delete stretches of a capture (OWA, SW)
      Done: "Edit" under the time cursors while stopped: cut, copy, paste at the first
      cursor, delete, keep only, undo (`src/edit.rs`). The edited capture is shown
      like an opened file; only the capture on screen is edited, not the history.
- [x] Read and write .oszi files, Oszi Waveform Analyzer's open format (OWA, SW)
      Done: "Open capture…" and `--open` read them, File → Export writes them
      (`src/signal_files.rs`): the first two channels, up to 4 million samples.
      Read all of that program's sample files; a file of ours has not been opened in
      it (Windows program).

## GND coupling (2026-12-10)

- [x] Bug (reported by the user, 2026-12-10): GND looked the same as AC. The VDS1022
      grounds nothing (coupling codes 2 and 3 read as AC, tried on the scope); OWON's
      program draws the zero line itself, and the driver now does the same. Bench case
      "couplings"; auto set and auto ranging already left a grounded channel alone

## Closed without a fix
Seen once and not again (closed 2026-12-02). If one comes back, it gets a new item in
TODO.md.
- Bench case "scpi over tcp" read CH2's square wave at 4.32 Vpp for 3.3 (2026-11-30, in
  a full run; three runs alone passed)
- Bench case "auto ranging" reported "1 changes to settings that fitted" (2026-12-01,
  in a full run; eight runs alone passed)

## Platforms and project

- [x] Initial git commit; ignore `shots/`
- [x] macOS and Windows build and pass the tests (GitHub Actions)
- [x] Verify USB access on macOS (0.1.0 release package)
- [x] Releases with ready-made programs (built for version tags)
- [x] `--probe` in `--help`, and its output from Windows release builds (check on
      Windows)
- [x] README describes the display and math features; MIT license; FPGA images
      downloaded on request, not redistributed
- [x] FreeBSD build (tried in a virtual machine only). See "FreeBSD notes" in TODO.md
- [x] USB layer, platform fixes, README, release job (first run for v0.3.2, passed)
- [x] Virtual machine: build, tests, scope and bench, headless commands
