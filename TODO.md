# OWNO Scope — to-do list

Source: "Oscilloscope Software Functional Spec — VDS1022i Feasibility"
(https://claude.ai/code/artifact/c0d39995-e6da-4361-b8c3-d87b15cb757a, rev 25)
plus a code review and comparisons with FlorentBR's software and Oszi Waveform Analyzer
(both 2026-11-29; see the Reference sections at the end).
Work through **Next up** first, then make new runs from the numbered sections, from the
top down.

Tags: **Yes** = the spec says the scope supports it · **SW** = software only ·
**USB** = needs protocol work first (FlorentBR's documentation or a USB capture) ·
**Bug** = found in review · **FB** = found in FlorentBR's or the vendor's software ·
**OWA** = found in Oszi Waveform Analyzer.

## Next up (in this order, one run per session; a run holds several items)

- [x] Averaging doubled the rise time of fast edges: confirmed and fixed
- [x] Small additions (FB): force trigger, invert per channel, math readings and
      cursors, keyboard shortcuts, negative duty cycle

### Run A: readings and spectrum (SW, no scope needed)
- [x] Current display: volts converted to amps for shunts and current probes
- [x] More readings: crest factor; power factor (needs a voltage and a current channel,
      so after current display)
- [x] FFT: Hamming window, linear Vrms scale, cursors, list of frequency components

### Run B: saved captures and the mouse (SW, no scope needed)
- [x] Open a saved capture as the signal itself, not only as a grey reference: zoom,
      cursors, readings, FFT and decoding work on it, Run goes back to the live signal
      (OWA, SW). The file keeps the settings it was made with, the timebase in seconds
      (run F shifts the `TDIV` indices); old CSV files must still load
- [x] Pointer readout on the main screen: time and value under the mouse, and the
      distance from a cursor (OWA, SW)
- [x] Drag over an area to zoom into it, double click to go back (OWA, SW; builds on
      the zoom window, whose factors are a fixed list now; dragging the markers and
      cursors must keep working)

### Run C: decoding basics and UART (SW, no scope needed)
- [x] Decoding thresholds set by hand, with hysteresis, and the resulting logic trace
      shown; automatic stays the default (OWA, SW; the later decoders use it too)
- [x] UART: 5 to 9 data bits, one or two stop bits, most significant bit first, both
      channels at once (OWA, SW)
- [x] Decoder results as a list that can be saved to a file (OWA, SW)

### Fix first: found on the bench 2026-11-29
- [x] Bug: Single pressed while running could stop on a capture taken before the press
      (fixed; confirmed on the scope)

### Signal generator (ESP32 on USB, wired to CH1 and CH2)
- [x] Firmware in `tools/siggen`: square, pair, sine, DC, UART, I2C, SPI, pulses;
      waveforms and commands tested on the PC
- [x] Bench tests that set the generator and compare what OWNOScope reads
      (`--bench`, `src/bench/`)
- [x] Uploaded; signals checked on the scope with `--bench`
- [x] Open tests in TESTPLAN.md that its signals cover, as bench cases

### Run D: I2C and SPI (SW, no scope needed; after run C)
- [x] I2C decoding: SCL and SDA on the two channels
- [x] SPI decoding: clock and one data line on the two channels; clock edge, bit
      order, word length; no channel is left for chip select, so split words at pauses
      in the clock (OWA, SW)

### Run E: screen and references (SW, no scope needed; after run B)
- [x] Display options: dots, timed or infinite persistence, trace colours, grid
      brightness
- [x] Intensity (colour-graded) persistence (builds on the persistence options)
- [x] Eight named reference traces instead of one (loaded from the files of run B)

### Run F: triggers and fastest timebases (USB, scope plugged in, signal on CH1)
- [x] Faster timebases, 10 and 5 ns/div: only 10 and 5 samples per screen at 100 MS/s;
      `--trigger-check` must pass at them; setups store the timebase as an index into
      `TDIV`, so convert saved settings and setup files, or they shift by two steps
      (capture files store seconds already: `settings::nearest_tdiv`)
- [x] Trigger level to ±5 divisions (now limited by the driver's clamp)
- [x] Trigger holdoff in hardware (command exists, fixed at 100 ns)
- [x] Pulse-width and slope triggers (condition codes and the slope mode bit differ
      from FlorentBR's description: see `trigger_word` in `src/vds1022.rs`)

### Run I: interface fixes from testing on the Mac (SW, no scope needed; before run G)
- [x] **High priority:** use the font of OpenSights, IBM Plex Sans, compiled into the
      program (the present one looked bad on the Mac); fixed-width text stays Hack
- [x] Bug: with the Mac set to light, the plot was dark and the rest of the window
      light: both of egui's themes are styled now, and the plots have a light palette
      (`src/app/theme.rs`)
- [x] Settings page (File → Settings…), first with the appearance: follow the system,
      dark or light; the plots follow, or stay dark if chosen
- [x] An X in the top right corner of the zoom window, the spectrum and the XY plot, to
      close them without the menu
- [x] Name: "OWNO Scope" wherever people read it, `ownoscope` for the binary, package
      and release files. Kept on purpose: storage names "OWNOScope", the settings key
      "owonscope", the `# OWNOScope` first line of captures, the repository's name, and
      the generator's `owonscope-siggen` (checked by `--bench`; renaming it needs an
      upload)
- [x] Explain the name in the README: a play on "Oh no!" (OWON → OW NO → "Oh no!")
- [x] The same in the GitHub description, with the new name (the title of release
      0.1.0 keeps the old one)

### Run G: roll mode (USB, scope plugged in; on its own, it is large)
- [x] Roll mode, then timebases from 500 ms to 100 s/div
- [x] Single and Normal triggering in roll mode

### Run H: acquisition (USB, needs you at the bench)
- [x] Self-calibration of zero offset and amplitude, kept in the user folder (probes
      disconnected; "amplitude" is the size of the position offset, the gain needs a
      known voltage)
- [x] Peak detect (command exists, always set to off; data layout unchecked; needs
      short pulses to test)
- [x] High-resolution mode by oversampling (the record holds one screen, so it is the
      mean of up to 16 neighbouring samples, done by the program)

## TBD
Left for later; not part of a run until picked up.

- [ ] Bug: auto set can take noise on an idle channel for a signal (left on
      2026-11-29). With 3.3 V, 1 kHz on CH2 and CH1 idle (0.4 Vpp crosstalk), 20 runs:
      12 right, 4 left CH1 overloaded at 20 mV/div, 4 triggered on CH1 (once "locked"
      to 16.67 MHz). `is_signal` in `src/autoset.rs` accepts anything from 30 mVpp;
      consider the size relative to the other channel. Bench case "auto set on CH2"
      fails now and then because of it
- [ ] Bug: auto set sometimes leaves a fast signal overloaded (100 kHz from the
      generator, about 1 run in 8, the same before runs D to F). At 10 ms/div the
      signal is sampled at 50 kS/s and aliases to a few hertz, so a capture can show
      only part of its swing. Look at the fitted ranges again when the channel clips.
      Bench case "auto set 100000 Hz" fails now and then because of it
- [ ] More bench cases: sensitivities and small signals (needs a resistor divider);
      pulse and slope triggers on CH2 and on an inverted channel

## Done
- [x] Live two-channel view; edge trigger with Auto / Normal / Single
- [x] Run H: self-calibration, peak detect, high resolution
- [x] Run G: roll mode, 500 ms to 100 s/div, with Normal and Single triggering
- [x] Run I: IBM Plex Sans, light and dark appearance with a settings window, close
      buttons on the views, the name OWNO Scope
- [x] Run D: I2C and SPI decoding. Run E: display options, graded persistence, eight
      references. Run F: 5 and 10 ns/div, trigger level to ±5 divisions, holdoff,
      pulse-width and slope triggers
- [x] Time and voltage cursors; Auto set; CSV export
- [x] Frequency, period, Vpp, max, min, mean, RMS, duty, rise time
- [x] Delay A→B with statistics and trend line
- [x] Math: + − × ÷, invert CH1 / CH2
- [x] Overload warning per channel
- [x] Reference traces: keep, load, name, show/hide, save (kept in memory only)
- [x] Persistence / afterglow (timed, infinite and colour-graded came with run E)

## 1. Make the readings trustworthy
- [x] Bug: noise is measured as a signal (idle CH2 shows a frequency and a delay);
      require a minimum swing of several ADC counts
- [x] Bug: on overload, mark the affected measurements and keep them out of statistics
- [x] Bug: unplugging switches to demo data without resetting statistics; error text sticks
- [x] Bug: measurements, delay and overload are not recalculated while stopped
- [x] Bug: statistics and afterglow carry over after timebase, scale or source changes
- [x] Bug: ÷ draws 0 when the divisor is 0 (should leave a gap); math trace has no scale readout
- [x] Tests for `measure`, `delay`, `soft_trigger` and overload detection

## 2. Make capture and control reliable
- [x] Bug: a settings change can be lost (read the generation counter before the settings)
- [x] Bug: scope is probably not stopped on exit (capture thread is never joined)
- [x] Bug: command reply status is ignored; a late reply can desync after a retry
- [x] Bug: switching off the trigger source channel silently stops triggering
- [x] Check on hardware: software trigger window at the fastest timebases (it was too
      narrow at 20 ns/div; fixed)

## 3. Next features
Peak detect and self-calibration are in run H.

- [x] Auto-lock to signal: automatic trigger level and timebase (low frequencies down
      to a few hertz are tested in simulation; check on the bench, see TESTPLAN.md)
- [x] More measurements: fall time, +width / −width, overshoot, preshoot,
      Vtop, Vbase, Vamp, phase CH1→CH2 (Yes)
- [x] Choose which measurements are shown (Yes)
- [x] Statistics (min / max / mean / σ) for every measurement (SW)
- [x] Averaging acquisition, 2/4/8/16/64 (Yes)
- [x] Save/recall to file: settings, waveforms, reference trace (Yes)
- [x] Zoom window on the captured record (Yes)
- [x] XY / Lissajous mode (Yes)
- [x] FFT, then three-view layout: waveform, math, FFT (Yes)

## 4. Medium
Not yet in a run; items planned in a run are listed only under Next up.
Most useful first.

- [ ] Switch a channel off altogether (asked 2026-11-29). "Show" already switches it off
      in the scope (`SET_CHL_ON`, the channel's on bit), but the label does not say so:
      rename it and make the side panel show that the channel is off. Then find out on
      the scope whether one channel alone allows a higher sample rate (now capped at
      100 MS/s) or at least more captures per second
- [ ] Measure and transform only a selected stretch, e.g. between the time cursors
      (OWA, SW)
- [ ] Slow logger: readings over hours or days as a chart and CSV, with the computer
      kept awake (OWA, SW; gaps between captures are fine here, unlike gapless logging)
- [ ] Raster lines repeating at the cursor spacing, to count bit times; nudge cursors
      from the keyboard (OWA, SW)
- [ ] FFT: harmonic number in the frequency list, a line where 8-bit data stops being
      reliable (about 45 dB below the peak), and a span that need not start at 0 Hz
      (OWA, SW)
- [ ] External trigger in / pass-fail out on the multi port (Yes, USB)
- [x] Probe ratios ×1 … ×1000 (SW; free entry of a ratio still open)
- [x] Per-channel low-pass filter (SW)
- [x] Screenshot export button (Yes)
- [ ] Mask test and zone trigger (SW); tolerances, pass/fail counts, stop on a match,
      beep, multi port output (FB)
- [ ] Continuous gapless data logging (FB, USB; FlorentBR notes about 100 kS/s at most)
- [ ] Record and replay a series of captures (FB, SW)
- [ ] Continuous auto-ranging and trigger level while running (FB, SW)

## 5. Later
- [ ] Alternate and video triggers (Yes, USB)
- [x] Histogram of the delay (jitter) (SW)
- [ ] Histograms of other readings (SW)
- [ ] Runt / window / timeout / two-channel pattern triggers by re-arm + filter (SW;
      timeout needs roll mode)
- [x] Serial decode UART (SW, limited to the visible record)
- [ ] CAN decoding: classic, then FD with its two bit rates and sample point; check
      stuffing and CRC (OWA, SW)
- [ ] LIN decoding; protocol trigger after decode (SW)
- [ ] 1-Wire decoding (FB, SW)
- [ ] Trigger coupling (FB, USB; the vendor software mentions it, support on this model
      unconfirmed)
- [ ] Export to text, Excel or binary; printing (FB, SW)
- [ ] Keep the screen awake while connected (FB)
- [ ] Interface in other languages (FB)
- [ ] User math expressions, custom digital filters, differentiate / integrate (SW);
      include factor and offset on a channel, and AND / OR / XOR of logic levels (OWA)
- [ ] Names for the channels, shown on screen and saved in files (OWA, SW)
- [ ] Phase reading in the XY view (OWA, SW)
- [ ] Image of the whole capture, not only the window (OWA, SW)
- [ ] K-line (ISO 14230, vehicle diagnostics) packets on top of UART (OWA, SW)
- [ ] Split a one-wire half-duplex link into both directions, using two channels with
      diodes and a resistor (OWA, SW)
- [ ] Slow-signal eye diagram (SW, builds on colour-graded persistence)
- [ ] Read the vendor's CAP, BIN and CSV waveform files, marking where one captured
      frame ends and the next begins (OWA, FB, SW; after run B)
- [ ] Test report export (SW)
- [ ] Self-test: zero level and noise floor with open inputs (SW)
- [ ] SCPI translator and MCP/agent interface (SW)
- [ ] Equivalent-time sampling (SW; first confirm a per-trigger sub-sample time exists)

## 6. Exotic
Only on request.

- [ ] Smartcard (ISO 7816) decoding with its change of bit rate (OWA, SW)
- [ ] USB full-speed decoding (OWA, SW; 100 MS/s gives about 8 samples per bit and the
      record only 50 µs, so check first that it can work on this scope)
- [ ] Infrared remote control decoding, with names for known buttons (OWA, SW)
- [ ] Chip-specific meaning of decoded bytes, e.g. the PN532 RFID chip (OWA, SW)
- [ ] Magnetic stripe card decoding (OWA, SW)
- [ ] XY replay like a phosphor screen, for oscilloscope music (OWA, SW)
- [ ] Sound card input and audio files as signal sources (OWA, SW)
- [ ] Cut, paste and delete stretches of a capture (OWA, SW)
- [ ] Read and write .oszi files, Oszi Waveform Analyzer's open format (OWA, SW)

## Platforms and project
- [x] Initial git commit; ignore `shots/`
- [x] macOS and Windows build and pass the tests (GitHub Actions)
- [x] Verify USB access on macOS (0.1.0 release package)
- [ ] Verify USB access on Windows with WinUSB
- [x] Releases with ready-made programs (built for version tags)
- [ ] Signing and notarizing for macOS
- [ ] Linux ARM build (Raspberry Pi, 64-bit): add to `release.yml` (check which ARM
      runners a private repository may use), then try on a Pi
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
- [x] `--probe` in `--help`
- [x] Console output of `--probe` from Windows release builds (check on Windows)
- [x] README: describe the new display and math features
- [x] License for the source code (MIT)
- [x] Don't redistribute the FPGA images: download them on request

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

## Open hardware questions
- [ ] Higher sample rate with one channel on
- [ ] True ADC bit depth
- [x] Peak detect: real glitch capture (150 ns pulses are always seen)
- [ ] Record length beyond 5K
- [ ] Multi port as a scripted digital output
- [ ] Hidden trigger types and holdoff range
- [ ] Writing calibration data (reading it from flash already works)

## Not planned (the hardware cannot)
Segmented memory, delayed/dual timebase, LAN/web control on the device itself,
true power analysis without a current probe.
