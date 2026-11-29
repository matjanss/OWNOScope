# OWNOScope — to-do list

Source: "Oscilloscope Software Functional Spec — VDS1022i Feasibility"
(https://claude.ai/code/artifact/c0d39995-e6da-4361-b8c3-d87b15cb757a, rev 25)
plus a code review and a comparison with FlorentBR's software (2026-11-29).
Work through **Next up** first, then make new runs from the numbered sections, from the
top down.

Tags: **Yes** = the spec says the scope supports it · **SW** = software only ·
**USB** = needs protocol work first (FlorentBR's documentation or a USB capture) ·
**Bug** = found in review · **FB** = found in FlorentBR's or the vendor's software.

## Next up (in this order, one run per session; a run holds several items)

- [x] Averaging doubled the rise time of fast edges: confirmed and fixed
- [x] Small additions (FB): force trigger, invert per channel, math readings and
      cursors, keyboard shortcuts, negative duty cycle

### Run A: readings and spectrum (SW, no scope needed)
Branch `feature/run-a-readings` (merge into `main` when the run is done).
- [x] Current display: volts converted to amps for shunts and current probes
- [ ] More readings: crest factor; power factor (needs a voltage and a current channel,
      so after current display)
- [ ] FFT: Hamming window, linear Vrms scale, cursors, list of frequency components

### Run B: screen and references (SW, no scope needed)
- [ ] Display options: dots, timed or infinite persistence, trace colours, grid
      brightness
- [ ] Intensity (colour-graded) persistence (builds on the persistence options)
- [ ] Eight named reference traces instead of one

### Run C: decoding (SW, no scope needed)
- [ ] I2C decoding: SCL and SDA on the two channels
- [ ] UART: most-significant-bit-first option

### Run D: triggers and fastest timebases (USB, scope plugged in, signal on CH1)
- [ ] Faster timebases, 10 and 5 ns/div: only 10 and 5 samples per screen at 100 MS/s;
      `--trigger-check` must pass at them; setups store the timebase as an index into
      `TDIV`, so convert saved settings and setup files, or they shift by two steps
- [ ] Trigger level to ±5 divisions (now limited by the driver's clamp)
- [ ] Trigger holdoff in hardware (command exists, fixed at 100 ns)
- [ ] Pulse-width and slope triggers (if this grows too large, leave it for its own run)

### Run E: roll mode (USB, scope plugged in; on its own, it is large)
- [ ] Roll mode, then timebases from 500 ms to 100 s/div
- [ ] Single and Normal triggering in roll mode

### Run F: acquisition (USB, needs you at the bench)
- [ ] Self-calibration of zero offset and amplitude, kept in the user folder (probes
      disconnected)
- [ ] Peak detect (command exists, always set to off; data layout unchecked; needs
      short pulses to test)
- [ ] High-resolution mode by oversampling

## Done
- [x] Live two-channel view; edge trigger with Auto / Normal / Single
- [x] Time and voltage cursors; Auto set; CSV export
- [x] Frequency, period, Vpp, max, min, mean, RMS, duty, rise time
- [x] Delay A→B with statistics and trend line
- [x] Math: + − × ÷, invert CH1 / CH2
- [x] Overload warning per channel
- [x] Reference trace: save, show/hide, clear (kept in memory only)
- [x] Persistence / afterglow (last 10 captures)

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
Peak detect and self-calibration are in run F.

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
- [ ] Serial decode SPI, then CAN / LIN; protocol trigger after decode (SW)
- [ ] 1-Wire decoding (FB, SW)
- [ ] Trigger coupling (FB, USB; the vendor software mentions it, support on this model
      unconfirmed)
- [ ] Export to text, Excel or binary; printing (FB, SW)
- [ ] Keep the screen awake while connected (FB)
- [ ] Interface in other languages (FB)
- [ ] User math expressions, custom digital filters, differentiate / integrate (SW)
- [ ] Slow-signal eye diagram (SW, builds on colour-graded persistence)
- [ ] Read the vendor's CAP waveform files (SW)
- [ ] Test report export (SW)
- [ ] Self-test: zero level and noise floor with open inputs (SW)
- [ ] SCPI translator and MCP/agent interface (SW)
- [ ] Equivalent-time sampling (SW; first confirm a per-trigger sub-sample time exists)

## Platforms and project
- [x] Initial git commit; ignore `shots/`
- [x] macOS and Windows build and pass the tests (GitHub Actions, started by hand)
- [ ] Verify USB access on macOS, and on Windows with WinUSB
- [ ] Releases with ready-made programs; signing for macOS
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

## Open hardware questions
- [ ] Higher sample rate with one channel on
- [ ] True ADC bit depth
- [ ] Peak detect: real glitch capture or decimation
- [ ] Record length beyond 5K
- [ ] Multi port as a scripted digital output
- [ ] Hidden trigger types and holdoff range
- [ ] Writing calibration data (reading it from flash already works)

## Not planned (the hardware cannot)
Segmented memory, delayed/dual timebase, LAN/web control on the device itself,
true power analysis without a current probe.
