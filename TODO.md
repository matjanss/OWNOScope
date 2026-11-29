# OWNOScope — to-do list

Source: "Oscilloscope Software Functional Spec — VDS1022i Feasibility"
(https://claude.ai/code/artifact/c0d39995-e6da-4361-b8c3-d87b15cb757a, rev 25)
plus a code review. Work from the top down.

Tags: **Yes** = the spec says the scope supports it · **SW** = software only ·
**USB** = needs protocol work first (FlorentBR's documentation or a USB capture) ·
**Bug** = found in review.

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
- [x] Auto-lock to signal: automatic trigger level and timebase (low frequencies down
      to a few hertz are tested in simulation; check on the bench, see TESTPLAN.md)
- [x] More measurements: fall time, +width / −width, overshoot, preshoot,
      Vtop, Vbase, Vamp, phase CH1→CH2 (Yes)
- [x] Choose which measurements are shown (Yes)
- [x] Statistics (min / max / mean / σ) for every measurement (SW)
- [x] Averaging acquisition, 2/4/8/16/64 (Yes)
- [ ] Peak detect (Yes, USB: command exists, always set to off; data layout unchecked)
- [x] Save/recall to file: settings, waveforms, reference trace (Yes)
- [x] Zoom window on the captured record (Yes)
- [x] XY / Lissajous mode (Yes)
- [x] FFT, then three-view layout: waveform, math, FFT (Yes)

## 4. Medium
- [ ] Trigger holdoff in hardware (USB: command exists, fixed at 100 ns)
- [ ] Pulse-width and slope triggers (Yes, USB)
- [ ] Faster timebases, 10 and 5 ns/div (Yes)
- [ ] Roll mode, then timebases from 500 ms to 100 s/div (SW, USB)
- [ ] Trigger level to ±5 divisions (Yes; now limited by the driver's clamp)
- [ ] External trigger in / pass-fail out on the multi port (Yes, USB)
- [x] Probe ratios ×1 … ×1000 (SW; free entry of a ratio still open)
- [x] Per-channel low-pass filter (SW)
- [x] Screenshot export button (Yes)
- [ ] High-resolution mode by oversampling (SW)
- [ ] Intensity (colour-graded) persistence (SW)
- [ ] Mask test and zone trigger (SW)

## 5. Later
- [ ] Alternate and video triggers (Yes, USB)
- [x] Histogram of the delay (jitter) (SW)
- [ ] Histograms of other readings (SW)
- [ ] Runt / window / timeout / two-channel pattern triggers by re-arm + filter (SW;
      timeout needs roll mode)
- [x] Serial decode UART (SW, limited to the visible record)
- [ ] Serial decode I2C / SPI, then CAN / LIN; protocol trigger after decode (SW)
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
