# OWNO Scope — done

Finished runs and items, moved here from [TODO.md](TODO.md), which explains the tags.
What is still to be tried is under "Your tests" in [TESTPLAN.md](TESTPLAN.md).
Runs 71 and earlier, and the older items: [docs/history/done-to-run71.md](docs/history/done-to-run71.md).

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
      after settings, `*OPC?` and `:TFORce`; what RAW reads need is noted at run 85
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

