# OWNOScope test plan

Two kinds of tests: those run without anyone at the bench (results recorded here),
and those that need you, the scope and some signals (section "Your tests").

## How to run the automated checks

    cargo fmt --check
    cargo clippy --all-targets
    cargo test
    cargo test -- --ignored          # firmware downloads, needs internet
    ./target/release/owonscope --probe
    OWNOSCOPE_LIVE=1 ./target/release/owonscope --screenshot shots/live.png

## Automated checks

| Date | Check | Result |
| --- | --- | --- |
| 2026-11-29 | `cargo test`: 54 tests (measurements, trigger, auto set on simulated signals, filter, FFT, UART, CSV, setups, drawing every view without a display) | Pass |
| 2026-11-29 | `cargo test -- --ignored`: all five firmware images download and match their SHA-256 | Pass |
| 2026-11-29 | `cargo clippy --all-targets`, `cargo fmt --check` | Clean |

## Looked at in screenshots (demo signal)

Measurement table with statistics, math division, averaging, low-pass, zoom, spectrum
and XY. **Not yet looked at:** the serial decode boxes, the delay histogram, the File,
Views and Measurements menus (the screen was blanked).

## Done on the real scope

| Date | Test | Result |
| --- | --- | --- |
| 2026-11-29 | First start after a power cycle: firmware question, download, upload (board V5.0.1) | Pass (done by you) |
| 2026-11-29 | `--probe` with checked command replies: all settings accepted | Pass |
| 2026-11-29 | Live view: open CH2 input (about 4 counts of noise) shows no frequency or delay | Pass |
| 2026-11-29 | Live view: signal above the screen range marks CH1 readings in red | Pass |
| 2026-11-29 | `--autoset` with CH1 on the probe output: locks at 1.000 kHz, 5 Vpp, triggered, 3 of 3 runs | Pass (about 3 s) |
| 2026-11-29 | `--trigger-check`, probe output on CH1, 20 ns … 2 ms/div | First run: 22 of 40 triggered at 20 ns/div. After the fix: 40 of 40 at all 16 timebases |
| 2026-11-29 | `--autoset`, open CH2: picks 50 mV/div because the input picks up about 60 mV of slow noise | Expected, see below |

## Your tests

<!-- added per feature below -->

### Readings and control
- [ ] Unplug the scope while running: status changes to demo, the error text disappears,
      delay statistics restart. Plug it in again: it reconnects by itself.
- [ ] Press Stop, then change time/div, cursors and the delay setup: readings follow.
- [ ] Switch off the trigger source channel: the trigger moves to the other channel.
- [ ] Quit the app while it runs: the scope stops (trigger output / activity stops).
- [ ] Math ÷ with CH2 crossing zero: the trace has gaps, not spikes to zero.
- [ ] Fastest timebases (20–200 ns/div) with a fast edge: is the trace steady at the
      trigger point? (The trigger is found there; steadiness still needs your eyes.)
- [ ] Normal and Single mode at fast and slow timebases.
- [ ] Single with Average 16: stops after the average is complete.
- [ ] Slow timebases (50–200 ms/div) with Average on: does averaging reduce noise, or
      does the scope hand out the same capture repeatedly?

### Measurements
- [ ] Compare frequency, Vpp, top/base, widths, rise and fall time against a signal
      with known values (a function generator, or the probe output: 1 kHz, 5 V).
- [ ] Phase CH1→CH2 with the same signal on both channels reads about 0°.
- [ ] Menu "Measurements": tick and untick readings; "Statistics" rows; "Reset".
- [ ] Restart the app: chosen readings and statistics checkbox are remembered.

### File menu
- [ ] Save CSV, then Load reference with that file: the grey trace overlaps the signal.
- [ ] Save image: the PNG shows the whole window.
- [ ] Save setup, change several controls, Load setup: everything returns.

### Averaging and low-pass
- [ ] Average 16 on the probe signal: noise shrinks, edges stay sharp and in place.
- [ ] Average with Normal and Single trigger modes behaves sensibly.
- [ ] Low-pass 10 kHz on a noisy input removes the noise without shifting edges.

### Auto set
- [ ] Signals of about 2 Hz, 50 Hz, 1 kHz, 100 kHz, 1 MHz and 10 MHz: ends triggered
      with 2 to 8 periods on screen.
- [ ] 100 mV, 1 V and 20 V signals, and one with a large DC offset.
- [ ] ×10 probe setting.
- [ ] Signal on CH2 only (probe on CH1 left open): which channel does it pick? An open
      input with noise above 30 mV counts as a signal and may need a higher threshold.
- [ ] Nothing connected: controls are left as they were, or noise is shown clearly.
- [ ] "Cancel auto set", and turning a knob while it runs, both stop it.

### Views
- [ ] Zoom: drag on the main screen and on the zoom screen; wheel on the zoom changes
      the factor; wheel on the main screen still changes time/div.
- [ ] FFT of a sine from a generator: peak frequency and level match (use flat top for
      level). Change span, window and source.
- [ ] XY with two sines: line, circle and Lissajous figures look right.
- [ ] Zoom and FFT together in a small window (900 × 560) stay usable.

### Probe ratios and histogram
- [ ] ×10 probe with the matching ratio selected shows the right voltages; check one
      higher ratio for plausibility.
- [ ] "Histogram" next to the delay statistics fills up and follows jitter.

### Serial decode
- [ ] A UART sender (microcontroller, USB-serial adapter) on CH1 at 9600 and 115200:
      text, bit rate detection and the boxes under the trace are right.
- [ ] RS-232 levels with "Idle level: Low"; 7 data bits and parity.
- [ ] Wrong baud rate or parity shows red boxes, not plausible nonsense.

### Other platforms
- [ ] macOS (M4): download the build from the Actions run or build locally; the scope
      connects, firmware downloads, live traces appear. An unsigned download needs
      right click → Open.
- [ ] Windows: switch the driver to WinUSB with Zadig; same checks; `--probe` prints
      in the terminal.
