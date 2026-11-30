# OWNO Scope — to-do list

Source: "Oscilloscope Software Functional Spec — VDS1022i Feasibility"
(https://claude.ai/code/artifact/c0d39995-e6da-4361-b8c3-d87b15cb757a, rev 29, taken
in full on 2026-11-30) plus a code review and comparisons with FlorentBR's software and
Oszi Waveform Analyzer (both 2026-11-29; see the Reference sections at the end).

Features are ordered by how useful they are and how likely they are to be used. Work
through the runs under **Next up** in order; the **Backlog** holds the rest, most
useful first. Each item is listed once.

Tags: **Yes** = the spec says the scope supports it · **SW** = software only ·
**USB** = needs protocol work first (FlorentBR's documentation or a USB capture) ·
**Bug** = found in review · **FB** = found in FlorentBR's or the vendor's software ·
**OWA** = found in Oszi Waveform Analyzer · **§n** = section n of the spec.

## Next up (in this order, one run per session; a run holds several items)

| Run | Subject | Needs |
| --- | --- | --- |
| 0 | Daily use: readings, history, logger, mask test, spectrum, decoders | scope and generator; nobody at the bench |
| 1 | Bode plot | scope and generator |
| 2 | Math, filters and screen | nothing |
| 3 | Files and reports | nothing |
| 4 | Triggers made in software | scope and generator |
| 5 | Automation and remote control | scope and generator |
| 6 | USB protocol: multi port, more triggers, hardware limits | you at the bench |
| 7 | Deeper analysis | nothing |

### Run 0: daily use (long, unattended)

Rules for this run (set 2026-11-30; the user is asleep):
- **Ask nothing.** Where a choice comes up, take the sensible default and write it down
  under the item here.
- **The generator board may be uploaded to without asking** (the user, 2026-11-30:
  "The esp is hooked up to usb so you can do whatever you like"). This covers this run
  only. Run `pio test -e native` and `pio run` first; 115200 baud.
- Never run `--calibrate`. Leave the user's settings and calibration files as they
  were. Do not push, tag or start a build on GitHub.
- An item that gets stuck: keep what works, write down why, leave it unticked and go on
  with the next. The same for bench tests if the scope or generator stops answering.
- Nobody can move probes or add parts: GPIO25 to CH1 and GPIO26 to CH2 is all there is.
- Screenshots fail on a blanked screen: rely on the tests that draw the window without
  a display, and list the views still to be looked at in TESTPLAN.md.
- If this file is not committed yet, commit it first on the run's branch.
- Add a bench case for every item the generator can feed, and finish with a full
  `--bench`. Merge into `main` only if the checks pass. The bench cases "auto set on
  CH2" and "auto set 100000 Hz" may fail now and then (accepted bugs, see Backlog):
  do not work on them, and they do not hold up the merge.

Items, most useful first:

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
      Done: One channel, dominant low or high. Generator command `can` written and
      passing its native tests, but not uploaded (refused by the permission check);
      bench cases "can ..." draw the frames with `pulse` instead.
- [x] LIN decoding: break, sync, identifier with parity, data, both checksums; add it
      to the generator (SW, §8)
      Done: Bench cases "lin ..."; the generator's `lin` command awaits upload like
      `can`.
- [x] 1-Wire decoding: reset, presence, bytes, ROM commands; add it to the generator
      (FB, SW)
      Done: Standard speed. Bench cases "1-wire ..."; the generator's `onewire`
      command awaits upload like `can`.

### Run 1: Bode plot
- [ ] Bode plot from one capture: transfer function CH2 ÷ CH1 (cross-spectrum over
      input spectrum, averaged over captures, with coherence) for any broadband
      stimulus: noise, chirp, the harmonics of a square wave (SW, §16)
- [ ] Gain and phase at one frequency from the FFT bins of both channels, and a stepped
      sine sweep driven by the signal generator (130 Hz to 100 kHz; add a better sine
      or a wider range to the firmware if it pays off; ask before uploading) (SW, §16)
- [ ] Bode display: gain and phase on a log axis, points per decade, 0 dB and −180°
      markers with gain and phase margin, CSV (SW, §16)
- [ ] Manual sweep for a generator without remote control: set it by hand, the program
      logs the point once the reading is steady (SW, §16)
- [ ] Spectrum units dBm (50 Ω assumed, said so), dBu, and a reference level (SW, §15)

### Run 2: math, filters and screen (SW)
- [ ] User math expressions across channels, with factor and offset on a channel, and
      AND / OR / XOR of logic levels (OWA, SW, §7)
- [ ] Differentiate and integrate (SW, §7)
- [ ] High-pass, band-pass and band-stop filters next to the low-pass (SW, §7)
- [ ] Phase reading in the XY view (OWA, SW)
- [ ] Image of the whole capture, not only the window (OWA, SW)
- [ ] Keep the screen awake while connected (FB)

### Run 3: files and reports (SW)
- [ ] Read the vendor's CAP, BIN and CSV waveform files, marking where one captured
      frame ends and the next begins; write CAP if it is simple (OWA, FB, SW, §10)
- [ ] Export to text, Excel or binary; WAV for audio tools; printing (FB, SW)
- [ ] Test report: screenshot, settings, readings with statistics and mask results in
      one file (HTML or PDF) (SW, §10)
- [ ] Probe compensation helper: judge the square wave and say which way to turn the
      probe's screw (SW, §12)

### Run 4: triggers made in software (SW; re-arm and keep the captures that match)
Fewer triggers per second than hardware would give: say so in the window. Builds on the
search of run 0.
- [ ] Runt and window triggers (SW, §4)
- [ ] Timeout trigger (needs roll mode) and two-channel pattern trigger (SW, §4)
- [ ] Zone trigger: the trace must pass, or stay clear of, a drawn area (SW, §4)
- [ ] Protocol trigger after decoding: a byte, address or identifier (SW, §4)
- [ ] Continuous auto-ranging and trigger level while running (FB, SW)

### Run 5: automation and remote control (SW)
- [ ] SCPI commands over TCP, local only unless switched on (SW, §11)
- [ ] MCP server so an AI agent can set the scope and read captures (SW, §11)
- [ ] Python example that uses these two (SW, §11)
- [ ] Self-test: zero level and noise floor with open inputs (needs the inputs
      disconnected) (SW, §12)

### Run 6: USB protocol and hardware limits (USB, you at the bench)
- [ ] External trigger in on the multi port (Yes, USB, §4)
- [ ] Pass/fail and trigger out on the multi port, also as a scripted output
      (Yes, USB, §4, §14)
- [ ] Alternate trigger (Yes, USB, §4)
- [ ] Gain calibration against a known voltage (needs a good meter and a source;
      self-calibration covers the zero line only) (USB, §12)
- [ ] Record length beyond 5K (§14)
- [ ] True ADC bit depth (§14)
- [ ] Hidden trigger types and holdoff range (§14)
- [ ] Equivalent-time sampling: first find out whether a per-trigger time finer than a
      sample exists; build it only if it does (SW, §1)

### Run 7: deeper analysis (SW)
- [ ] Spectrogram / waterfall of spectra over time (SW, §15)
- [ ] Zoom FFT (chirp-Z) for a narrow span at finer steps (SW, §15)
- [ ] Eye diagram for slow signals, with the bit clock recovered (SW, §9)
- [ ] Jitter of one signal: period and edge timing over captures (SW, §9)
- [ ] Power readings: ripple, mains harmonics, real and apparent power (needs a current
      channel for power) (SW, §9)

## Backlog
Not yet in a run. Most useful first.

### Low: now and then
- [ ] Video trigger (Yes, USB, §4; needs a video signal to test)
- [ ] Trigger coupling (FB, USB; the vendor software mentions it, support on this model
      unconfirmed)
- [ ] Continuous gapless data logging (FB, USB; FlorentBR notes about 100 kS/s at most)
- [ ] Phase spectrum (SW, §15)
- [ ] Software frequency counter from edge times, finer than the reading now (SW, §17)
- [ ] Correct for a probe's or cable's frequency response, using a curve measured with
      the Bode plot (SW, §17; after run 1)
- [ ] Kaiser window (the other five of the spec are there) (SW, §15)
- [ ] Bode plot using the computer's sound output as the source, for audio circuits
      (SW, §16)
- [ ] Sweeps with common bench generators (Siglent SDG, JDS6600): needs one to test
      with (SW, §16)
- [ ] Interface in other languages (FB)
- [ ] K-line (ISO 14230, vehicle diagnostics) packets on top of UART (OWA, SW)
- [ ] Split a one-wire half-duplex link into both directions, using two channels with
      diodes and a resistor (OWA, SW)
- [ ] More bench cases: sensitivities and small signals (needs a resistor divider)
- [ ] Bug: auto set can take noise on an idle channel for a signal. With 3.3 V, 1 kHz
      on CH2 and CH1 idle (0.4 Vpp crosstalk), 20 runs: 12 right, 4 left CH1 overloaded
      at 20 mV/div, 4 triggered on CH1 (once "locked" to 16.67 MHz). `is_signal` in
      `src/autoset.rs` accepts anything from 30 mVpp; consider the size relative to the
      other channel. Bench case
      "auto set on CH2" fails now and then because of it
- [ ] Bug: auto set sometimes leaves a fast signal overloaded (100 kHz from the
      generator, about 1 run in 8). At 10 ms/div the signal is sampled at 50 kS/s and
      aliases to a few hertz, so a capture can show only part of its swing. Look at the
      fitted ranges again when the channel clips. Bench case
      "auto set 100000 Hz" fails now and then because of it

### Very low: narrow audience or doubtful
- [ ] Channel power, occupied and adjacent-channel bandwidth (SW, §15)
- [ ] Multi port as a generator's sync input, so a sweep step is captured once it has
      settled (USB, §16; after the multi port work)
- [ ] Stimulus level stepped per frequency band in a sweep (SW, §16; needs a generator
      with remote level)
- [ ] Writing calibration data to the scope (§14; reading it from flash already works;
      a mistake could spoil the factory values)

### Exotic: only on request
- [ ] Smartcard (ISO 7816) decoding with its change of bit rate (OWA, SW)
- [ ] USB full-speed decoding (OWA, SW; 100 MS/s gives about 8 samples per bit and the
      record only 50 µs, so check first that it can work on this scope)
- [ ] CAN FD with its two bit rates and sample point (OWA, SW; after classic CAN)
- [ ] Infrared remote control decoding, with names for known buttons (OWA, SW)
- [ ] Chip-specific meaning of decoded bytes, e.g. the PN532 RFID chip (OWA, SW)
- [ ] Magnetic stripe card decoding (OWA, SW)
- [ ] XY replay like a phosphor screen, for oscilloscope music (OWA, SW)
- [ ] Sound card input and audio files as signal sources (OWA, SW)
- [ ] Cut, paste and delete stretches of a capture (OWA, SW)
- [ ] Read and write .oszi files, Oszi Waveform Analyzer's open format (OWA, SW)

## Done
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

## Platforms and project
- [x] Initial git commit; ignore `shots/`
- [x] macOS and Windows build and pass the tests (GitHub Actions)
- [x] Verify USB access on macOS (0.1.0 release package)
- [x] Releases with ready-made programs (built for version tags)
- [x] `--probe` in `--help`, and its output from Windows release builds (check on
      Windows)
- [x] README describes the display and math features; MIT license; FPGA images
      downloaded on request, not redistributed
- [ ] Verify USB access on Windows with WinUSB
- [ ] Linux ARM build (Raspberry Pi, 64-bit): add to `release.yml` (check which ARM
      runners a private repository may use), then try on a Pi
- [ ] Signing and notarizing for macOS
- [ ] FreeBSD build: the USB library, nusb 0.2, has backends for Linux, macOS and
      Windows only, so first find another way to the scope (likely libusb, which is part
      of FreeBSD, for this platform only; USB is all in `src/vds1022.rs`, plus
      `nusb::DeviceInfo` in `src/acquisition.rs`); GitHub has no FreeBSD
      runners (a virtual machine inside a Linux job could do)

## Other scopes
- [ ] Research, then decide: support the Siglent SDS1204X-E (asked as "SDS1204X"; check
      the exact model). Look at its remote interfaces (SCPI over USB or LAN), how fast
      waveforms can be fetched, and what a second kind of scope needs here: four
      channels, other ranges, triggers and memory depth, where the code assumes two
      channels and the VDS1022. Report before building. A friend of the user has one and
      can test, with a delay between rounds: make test builds report enough by
      themselves (a probe command and a log to send back)

## Reference: FlorentBR's software
github.com/florentbr/OWON-VDS1022 (checked 2026-11-29). GitHub reports **no license**:
use it to learn how the scope behaves and write our own code; do not copy.

`api/python/vds1022/vds1022.py` shows the USB commands for the items above:
`set_trigger` (holdoff, pulse, slope, alternate, external), `_push_sampling` (roll mode,
peak detect), `force_trigger`, `read_iter` (continuous reading), `calibrate`,
`set_multi`. `decoder.py` in the same folder has I2C, UART and 1-Wire. The vendor
manual is `doc/manual_en.pdf`. The app's Java code has not been read.

## Reference: Oszi Waveform Analyzer
github.com/Elmue/Oszi-Waveform-Analyzer, described at
netcult.ch/elmue/Oszi-Waveform-Analyzer (checked 2026-11-29: version 3.0, commit
2ce3e93). C# for Windows, actively developed. It analyses captures after the fact and
has no live view of the VDS1022. License **GPL-3.0**, ours is MIT: use it to learn and
write our own code; do not copy code, and do not commit its sample files.

Where to look:
- `Compiled/Manual.htm`: manual with every feature
- `SourceCode/ExImport/Owon.cs`: OWON's BIN, CAP and CSV formats, worked out from the
  vendor's Java software; `Compiled/Samples/` has VDS1022 files in all three formats
- `SourceCode/Operations/`: decoders (`Decode*.cs`), A/D conversion, math, filter
- `SourceCode/PostDecoder/`: ISO 7816, ISO 14230, PN532

Left out on purpose: transfer from other makes of scope, and the VDS2052 (this program
is for the VDS1022; other makes as live scopes are under Other scopes).

## Not planned (the hardware cannot)
Segmented memory without dead time (the history in run 0 is the software stand-in),
delayed/dual timebase, digital (logic analyzer) channels, a frequency counter on the
trigger comparator, LAN/web control on the device itself, true power analysis without a
current probe, eye diagrams or analysis beyond the 25 MHz analog bandwidth.
