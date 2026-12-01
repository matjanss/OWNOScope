<p align="center">
  <img src="assets/images/logo-wordmark.png" alt="OWNO Scope" width="640">
</p>

 OWON → OW NO → "Oh no!".

A small, native viewer for the OWON VDS1022 / VDS1022i USB oscilloscope.
No Java, no Mono: one Rust program for macOS (Apple silicon), Linux, Windows and FreeBSD.
Only on FreeBSD does it use libusb, the one that is part of the system.

<p align="center">
  <img src="assets/images/screenshot.png" alt="The OWNO Scope window with two live channels, and the spectrogram and Bode plot in windows of their own">
</p>

This readme is long and uninspiring, I'll have to clean that up (later), but most of the information you need is here. For installation instructions on FreeBSD and Windows, see (way) below.

Bottom line: I needed to use the VDS1022i on my Mac, and didn't like the original app that much. ngcopeclient doesn't support Owon devices and they don't accept LLM/AI work so I (re)created an app for Owon VDS1022i (and compatible devices) with Claude (yes, shoot me, I don't care).

This work would not have been possible without the work done earlier by [florentbr](https://github.com/florentbr/Owon-VDS1022) with his unofficial release of the original software and the work done by [Elmue](https://github.com/Elmue/Oszi-Waveform-Analyzer) in his waveform analyzer project.

A lot of work is still to be done, interface is one, that kinda sucks right now.

## What it does

- Live two-channel display (10 × 8 divisions), Run / Stop / Single
- Volts/div 5 mV … 5 V (probe ratio ×1, ×10 or any typed from ×0.001 to ×100000), DC / AC / GND coupling, position
- Either channel can be switched off altogether, in the scope too: about a third more
  captures per second with one (the highest sample rate stays 100 MS/s)
- Time/div 5 ns … 100 s, trigger point anywhere on screen (at 5 and 10 ns the screen
  holds only 5 and 10 samples; the trace between them is reconstructed). From 500 ms/div
  on the trace [rolls in](#roll-mode) as it is sampled
- Edge, pulse-width and slope triggers on CH1 or CH2: rising or falling edge; positive
  or negative pulses longer than, about, or shorter than a width (30 ns to 10 s); edges
  that take longer, about, or shorter than a time between two levels. Level up to five
  divisions from the centre, Auto / Normal / Single, and a Force button to capture without waiting for
  the trigger; holdoff from 100 ns to 30 s, done by the scope (not by the demo signal)
- [External and alternate trigger](#external-and-alternate-trigger): a logic signal at
  the multi port, or a trigger of its own for each channel
- [Multi port](#multi-port) as trigger output, mask test pass/fail output, or a level
  set by hand or by a script
- [Triggers made in software](#software-triggers): runt, window, timeout, two-channel
  pattern, zones drawn on the screen, and a value read by a decoder
- Deeper analysis: [spectrogram](#spectrogram), [zoom FFT](#zoom-fft),
  [eye diagram](#eye-diagram), [jitter](#jitter), and [power readings](#power) with ripple
  and mains harmonics
- Ranges and trigger level that [follow the signal](#following-the-signal) while it runs
- A name for each channel, shown on screen and saved with captures and setups
- Invert per channel (screen, trigger, readings, math and export all follow)
- Current display per channel for shunt resistors and current probes: set the
  sensitivity in mV/A (1 Ω shunt = 1000 mV/A) and the scales, trigger, cursors,
  readings, spectrum and CSV are in amps. Math gives W (V × A), Ω (V ÷ A) or S.
  A probe ratio, if any, still applies first. A reference trace is hidden
  while its channel shows the other unit
- Measurements: frequency, period, Vpp, max, min, mean, RMS, top, base, amplitude,
  positive and negative duty cycle, pulse widths, rise and fall time, overshoot, preshoot, phase,
  crest factor, and power factor (one channel in volts, the other in amps; shown on
  the CH2 row, over whole periods of the voltage); pick which are shown, with
  optional statistics
- **Delay measurement** from an edge on one channel to the next edge on the other
  (or the same) channel, with running mean / min / max / σ statistics, a trend line
  and a histogram
- Math trace: CH1 + − × ÷ CH2, inverted CH1 / CH2, or a [formula](#math-formulas)
  (arithmetic, derivative, integral, logic), with its own readings, statistics and
  voltage cursors
- Trend of any reading (and of the delay) over the triggered captures: a chart of its
  value against time and a histogram, each saved as CSV
- Capture history: the newest 100 to 10000 captures (500 unless chosen otherwise, about
  20 MB) are kept with their times. Stop, then step or play through them (PgUp /
  PgDn), see the time between two and how much of it went unseen, and save or open the
  series. With Normal triggering it stands in for segmented memory, with dead time
- Search the capture or the whole history for edges, pulses by width, runts, readings
  outside limits or the rarest values of a reading; matches are listed, marked on the
  screen and stepped through (N / Shift N)
- Slow logger: mean, lowest and highest of chosen readings, a row every capture to
  every hour, charted and written to a CSV file as it goes. It runs also with the window
  minimised and keeps the computer from sleeping (`systemd-inhibit` on Linux,
  `caffeinate` on macOS, on FreeBSD only under GNOME); the scope does not look between
  captures
- Mask test: limits made from a good capture with the room you choose, and zones drawn
  on the screen that the trace must stay out of; counts of passes and failures, stop on
  a failure, a beep, and the failing captures to look through
- Time and level cursors, overload warning. The time cursors' distance can repeat
  across the screen as numbered lines, to count bit times
- "Measure between them" under the time cursors limits readings, statistics, delay and
  spectrum to that stretch of the signal; the rest of the screen is dimmed
- Up to eight named reference traces, kept from the screen or loaded from saved
  captures, each shown or hidden by itself and drawn with its name (they are gone when
  the program closes; "Save…" writes one to a file)
- Compare with a reference: the difference as a trace, its largest and RMS value, and
  how much of it leaves the room set in the mask test
- Display options: lines or dots, trace colours, grid brightness, and persistence: the
  last 10 captures, 0.5 to 30 s, or infinite, optionally colour-graded by how often
  the signal passes (blue rarely, red every time). Timed and graded persistence start
  again when ranges, timebase or trigger point change, hold still while stopped, and
  are not shown in the XY view, which keeps the last 10
- Zoom window: drag over an area of the screen to look at it enlarged, in time and
  height (a flat drag zooms in time only); double click goes back a step
- XY plot, and FFT spectrum: six window shapes (Kaiser with an adjustable β), dB or
  linear RMS
  scale, peak and pointer readout, two frequency cursors (drag them on the
  spectrum), and a list of the frequencies found, which can be copied
- Spectrum over many captures: average, peak hold or min hold, with a count; a marker
  (peak, next peak left or right, click) and a second to compare with; harmonic numbers
  in the list and on the plot; a dashed line 45 dB below the strongest, under which
  8-bit data is not to be trusted; any start frequency (drag the spectrum sideways);
  THD, SNR, SINAD, SFDR and effective bits of the strongest tone, with what an ideal
  8-bit converter would give at that swing
- Spectrum levels in dBV, dBm (into 50 Ω) or dBu, with the top of the scale (the
  reference level) following the signal or fixed
- Phase of each frequency below the spectrum; [channel power](#channel-power), adjacent
  channels and occupied bandwidth
- [Frequency counter](#frequency-counter) that reads finer than the readings, and
  [correction](#probe-and-cable-correction) of a probe's or cable's frequency response
- [Bode plot](#bode-plot): gain and phase of CH2 against CH1 from broadband captures,
  from a sweep of the signal generator, or from any generator set by hand, with phase
  and gain margin and CSV
- Serial (UART) decoding of one or both channels: automatic or fixed bit rate, 5 to 9
  data bits, one or two stop bits, either bit order, parity, high or low idle level.
  Characters are boxed on the screen and listed with their times; the list can be
  copied or saved as CSV
- I2C decoding with the clock on one channel and the data on the other: start, repeated
  start and stop, 7-bit address with read or write, data bytes, acknowledge or not
- SPI decoding of a clock and one data line: rising or falling edge, either bit order,
  words of 4 to 32 bits, split at pauses in the clock
- CAN (classic) decoding from a transceiver's receive line or one bus line: bit rate
  found or set, 11 and 29 bit identifiers, remote frames, length, data, stuff bits, check
  sum and acknowledge
- LIN decoding: break, sync (which gives the bit rate), identifier with its parity,
  data, and whether the check sum is the enhanced or the classic one
- 1-Wire decoding (standard speed): reset, presence, ROM commands, ROM code with its
  check sum, data
- [K-line](#k-line) vehicle diagnostics (ISO 14230 and OBD over ISO 9141-2), and a
  [one-wire link split](#one-wire-half-duplex-links) into its two directions
- CAN FD with its two bit rates and sample points; [smart cards](#smart-cards),
  [USB](#usb), [infrared remote controls](#infrared-remote-controls),
  [magnetic stripes](#magnetic-stripes), and bytes read as [PN532](#pn532) frames
- Logic thresholds for decoding, automatic or set by hand with hysteresis, shown as
  dashed lines with the resulting logic trace
- Auto set that locks on to the signal (ranges, timebase, trigger)
- Averaging (2 … 64 captures) and a software filter per channel: low-pass, high-pass,
  band-pass or band-stop, without phase shift, 3 dB down at the cut-offs (gentle slopes;
  at the ends of a record a narrow filter has not settled)
- [Peak detect and high resolution](#peak-detect-and-high-resolution), and
  [self-calibration](#self-calibration) of the zero line
- The zoom window, spectrum and XY plot close with the × in their top right corner
- Dark or light appearance, following the system or chosen under File → Settings; in
  light, the scope screen can stay dark. Each has its own trace colours
- CSV and PNG export, a drawing (SVG) of the whole capture, also what lies beside the
  screen, saved setups, device log
- [Export](#exports-reports-and-other-programs-files) to tab-separated text, Excel,
  NumPy and WAV; a test report as a web page, which can be printed; reads the waveform
  files of OWON's own software
- [Probe compensation helper](#probe-compensation)
- [Sound files and sound input](#sound-and-oszi-files) as signals, `.oszi` files of Oszi
  Waveform Analyzer, [editing a capture](#editing-a-capture), and an XY view with a
  [phosphor screen](#phosphor-screen)
- The screen stays awake while the scope is connected and running (File → Settings)
- The interface in [English, German or French](#languages)
- In the XY view, the phase by which CH2 lags or leads CH1
- Open a saved capture (File → Open capture) in place of the live signal: zoom,
  cursors, readings, spectrum and decoding work on it; Run goes back to the live
  signal and the settings it had
- Built-in demo signal when no scope is connected

Mouse: the pointer over the screen reads the time and, per trace, the level where it
is and the signal at that time; with cursors on, also its distance from both. Drag the
coloured markers on the left (channel position), the orange marker
on the right (trigger level) and the triangle on top (trigger point). The mouse wheel
over the screen changes time/div. Dragging anywhere else on the screen selects an
area to zoom into; with the zoom open, dragging its shaded part moves it.

The views opened from the side panel and toolbar (trend, logger, Bode plot, spectrogram,
settings and so on) are windows of their own: put them beside the main window or on
another monitor. Keyboard shortcuts work in the main window. A view in a window of its
own is drawn up to ten times a second, and when it is used, so open views add little to
the processor load (the frequency list the most, for its phases).

Keyboard (F1 or the "Keys" button shows this list):

| Key | Action |
| --- | --- |
| Space | Run / Stop |
| S | Single capture |
| F | Force trigger (Normal and Single) |
| A | Auto set / cancel |
| ← → | Time/div: faster / slower |
| ↑ ↓ | CH1 trace larger / smaller (volts/div) |
| Shift ↑ ↓ | CH2 trace larger / smaller |
| 1 2 | Switch CH1 / CH2 on or off |
| E | Trigger edge: rising / falling |
| H | Trigger level to half of the signal |
| C | Cursors: off / time / level |
| Ctrl (⌘) arrows | Move the first cursor; with Shift ten times as far |
| Alt arrows | Move the second cursor |
| PgUp PgDn | Capture history: one back / forth |
| N / Shift N | Search: next / previous match |

Keys are ignored while a control has the keyboard focus (for example while typing a number).

## Languages

The interface is in English, German or French: File → Settings → Language. The log,
error details, the status lines of the decoders and some result texts, saved files,
reports and remote commands stay English.

Another language is a text file in `assets/lang/` with pairs of lines (the English
text, then the translation) and an entry in `src/lang.rs`; `cargo test translations`
names the texts that are missing.

## Math formulas

Choose "Formula" as the math trace and type an expression, or start from one in the ▼
list.

| | |
| --- | --- |
| Values | `ch1`, `ch2` (in volts or amps), `t` (seconds from the trigger), `pi`, numbers such as `2.5`, `1e-3`, `10k`, `4u` |
| Arithmetic | `+ - * / ^`, brackets; `×` and `÷` work too |
| Functions | `abs`, `sqrt`, `exp`, `ln`, `log10`, `min(a, b)`, `max(a, b)`, `mean(x)` (of the whole record) |
| Calculus | `diff(x)` per second, `int(x)` from the first sample of the record, `smooth(x, samples)` |
| Logic | `x > y`, `x < y`, `and` (`&`), `or` (`\|`), `xor`, `not`; results are 0 and 1 |

- Factor and offset of a channel are written in the formula: `ch1 * 100 - 2.5`. The
  channel itself stays as it is.
- `and`, `or`, `xor`, `not` and `logic(x)` turn a signal into levels with a threshold
  half way up its swing; `logic(x, 1.4)` sets it. A line that hardly changes is compared
  with 1.5.
- The unit follows from the operations (`ch1 * ch2` of volts and amps is W, `diff` V/s,
  `int` Vs) and is left out where there is none to give.
- The scale fits the values unless fixed. Division by zero leaves a gap.
- A derivative of 8-bit samples is noisy: `diff(smooth(ch1, 9))` helps.
- `int(ch1 - mean(ch1))` keeps a slope when the record does not hold whole periods.

## Bode plot

"Bode plot…" in the side panel. Connect CH1 to the input of the thing under test (with
the generator) and CH2 to its output, probes alike. Three ways to get the points:

- **From captures**: any signal on CH1 that holds many frequencies, such as noise, a
  chirp or a square wave. Set the scope so that CH1 fills a good part of its range.
  The transfer function is collected over all captures (the stretch between the cursors,
  if "Measure between them" is on) until the ranges or the timebase change or you press
  Reset. A square wave gives its odd harmonics only. *Coherence* says how much of CH2
  follows from CH1 (1: all of it); points below the least coherence are hidden. It needs
  at least two captures, and noise from one source cannot be seen with one alone.
  Between points that lie far apart the phase is drawn the shortest way round, so with
  long delays and few points it can be off by whole turns.
- **Sweep**: the program sets a [generator](#sweep-generators), by default the
  [test generator](tools/siggen/README.md), from 5 Hz to 10 MHz. It sets both channels to AC coupling,
  chooses timebase and ranges for every frequency, averages four captures and puts your
  settings back at the end. *Square* measures the fundamental of a square wave of 3.3 V,
  at exactly the frequency asked for; *Sine* uses the generator's own sine, 130 Hz to
  100 kHz in coarse steps. Touching a control stops the sweep. The port is found by
  itself on Linux; elsewhere type its name.
- **By hand**: set any generator yourself. Once five captures in a row agree, the
  reading becomes a point; a frequency measured again replaces its point. At least 2.5
  periods must be on screen (about five or more are better).

Phase is negative where CH2 lags. The margins are those of an open loop: the phase left
to −180° where the gain falls through 0 dB, and the gain left to 0 dB where the phase
passes −180°. Probes ×1 on both channels limit what can be trusted above a few MHz.

### Probe and cable correction

A curve from the Bode plot can be taken out of a channel again. Measure with CH1 on the
signal itself and CH2 behind the probe or cable, over the frequencies that matter, and
press "Correct CH1 by this" (or CH2) for the channel it will be used on; or save the CSV
and "Load…" it later next to "Correction" in the channel box. "Off" forgets it.

- The gain at the lowest frequency measured counts as right: the probe ratio is still
  yours to set.
- Below the lowest point the correction fades to nothing at 0 Hz; above the highest it
  stays as at that point, which says little about frequencies never measured.
- No frequency is raised or lowered by more than 30 dB; raising raises the noise too.
- Captures are corrected as they arrive, so readings, spectrum, decoding, saved files
  and `--capture` with a setup file see the corrected signal. The first and last samples
  of a record are less exact. Opened files are left as they are.
- Remove the correction before measuring a new curve.

## Frequency counter

"Counter…" in the side panel. It lays a straight line through the times of all rising
and falling edges of a capture, and takes the mean over the captures of the gate time
(0.1 to 100 s). More periods on screen and a longer gate give more digits. "±" is the
scatter of what was measured; the accuracy is that of the scope's clock (a few tens of
parts in a million against the test generator's). The edges must be evenly spaced, and
the signal slower than half the sample rate.

## Channel power

Tick "Channel power and bandwidth" under the spectrum's settings. It shows the power in
a channel of the centre and width given, the channels one spacing below and above it in
dB against it (dBc), and the occupied bandwidth: the stretch that holds 99 % (or another
part) of the power between the edges of the view, with half the rest on either side and
0 Hz left out. For noise-like signals set the trace to "Average". The rectangular window
leaks too much for the bandwidth to mean anything.

## Recording every sample

"Logger…" → "Every sample, without gaps" writes each sample of the channels that are on
to a file until you stop it: CSV (`time_s,ch1_V,ch2_V`), or a WAV file of 32-bit numbers
if the name ends in `.wav`. The rate is that of the timebase, up to 100 kS/s (5 ms/div
or slower); the screen shows the signal meanwhile. At 100 kS/s CSV grows by about 2.5 MB
a second, WAV by 0.8 MB.

Without the window:

    ownoscope --record signal.wav --seconds 60            # 100 kS/s, default settings
    ownoscope --record signal.csv --seconds 600 --setup setup.json

- The samples are as the scope took them: no filter, average, high resolution or probe
  correction. Invert, probe ratio and current display apply.
- Changing the timebase or a channel, or stopping the scope, ends the recording.
- If the computer is too busy to fetch the samples in time (at 100 kS/s within about
  30 ms), the summary counts the gaps; in CSV the time jumps there, in a WAV file zeros
  stand in. The length of a gap comes from the computer's clock.
- A WAV file holds at most 4 GB.

## Sweep generators

| Generator | "Where" | Frequencies | Level |
| --- | --- | --- | --- |
| Test generator (`tools/siggen`) | serial port; found by itself on Linux | 5 Hz to 10 MHz square, 130 Hz to 100 kHz sine | sine only, about: 3.3 Vpp halved in up to three steps |
| Siglent SDG | network address (port 5025), or on Linux `/dev/usbtmc0` | 5 Hz to 10 MHz | peak to peak volts |
| JDS6600 | serial port, 115200 baud | 5 Hz to 10 MHz | peak to peak volts |
| Sound output | empty for the default; on Linux an ALSA device name | 20 Hz to 20 kHz, sine | percent of full scale |

**Only the test generator has been tried.** The Siglent and JDS6600 commands follow the
published descriptions of their protocols; the sound output was tried only into a device
that discards it. Channel 1 of the generator drives the input; the program switches it
off when the sweep ends.

- **Sound output**: for audio circuits. Connect the headphone or line output, both sides
  alike, to the input and CH1. The program plays through `aplay` on Linux, `afplay` on
  macOS, PowerShell on Windows and `play` (SoX) on FreeBSD. The system's volume applies on top; check what your
  circuit and your ears can take before a sweep, with the speakers unplugged.
- **Levels by frequency**: "Another from…" sets a different level from a frequency up,
  for a circuit whose gain would overload at some frequencies or bury the output in
  noise at others. The gain shown does not depend on it.
- **Capture on its sync**: wire the generator's sync output (3.3 or 5 V logic, nothing
  higher) to the multi port. The sweep then takes only captures the sync started. Not
  yet tried with a sync signal; with nothing wired the sweep gives up and says so.

## Roll mode

From 500 ms/div (1000 samples per second) down to 100 s/div (5 per second) the screen
fills while the signal is sampled: the newest sample is at the right edge, and the
trace moves left.

- A change of time/div, volts/div, position or coupling, or switching a channel on or
  off, starts the trace again, as do Stop and Run. Other controls leave it as it is.
- Readings, cursors, zoom, spectrum and decoding work on what is on screen.
- Averaging is off, and the moving trace is left out of statistics and persistence.
- In **Auto** mode the trace keeps rolling and is not triggered.
- In **Normal** and **Single** mode it rolls until the signal triggers and the screen
  to the right of the trigger point has filled; then that capture is shown. Normal mode
  keeps it until the next one is complete, Single stops. **Force** takes the screen as
  it is. A change of the trigger controls or the trigger point brings the moving trace
  back and looks only at what happens from then on.
- The program does this triggering itself, on the samples: all edge, pulse-width and
  slope settings and the holdoff apply, but what happens between two samples (a pulse
  shorter than 1 ms at 500 ms/div, 200 ms at 100 s/div) is not seen.

## Peak detect and high resolution

"Acquire" in the Horizontal box chooses how samples are made.

- **Peak detect**: the scope keeps the highest and the lowest reading of every pair of
  samples, so a pulse far shorter than a sample interval still shows (150 ns pulses do
  at every timebase, roll mode included). The trace shows the noise's extremes too:
  an idle input looks about twice as noisy, and the smallest signal that gets a
  frequency is twice as large. Averaging is off. At 5 µs/div and faster every reading
  is a sample anyway. The program's own triggers and the spectrum work on these
  samples, so the spectrum gains noise at its upper end. The demo signal ignores it.
- **High resolution**: each sample is the mean of up to 16 neighbours, which the
  program computes (the record holds exactly one screen, so the scope cannot sample
  faster for it). Noise on a steady level falls to about a quarter, roughly 2 bits
  finer steps. The bandwidth falls with it, to about 1/36 of the sample rate; the
  side panel shows it. At fast timebases a screen holds few samples: the mean covers
  fewer, none from 500 ns/div on. It needs a little noise to work and does not make
  levels more accurate.

Auto set looks with plain samples and then returns to your choice.

## Self-calibration

File → Calibration… (also under "Scope connection", or `--calibrate`) sets where
0 V appears, for every range of both channels and wherever the trace is moved.

- Disconnect everything from both inputs first, and let the scope warm up. It takes
  about half a minute. A signal on an input, or a result far from the factory's, stops
  it and nothing is changed.
- The result is kept in your user folder (`calibration-<serial>.json`) and used for
  that scope from then on, on this computer only. The scope's flash is never written.
- "Use factory values" (`--calibrate --factory`) deletes it, and the amplification
  values below with it.

### Amplification, from a known voltage

The same window (or `--calibrate-gain <1|2> <volts>`) sets how much a channel
amplifies. Put a steady voltage you have measured with a good meter straight on the
input, without a ×10 probe, and enter it. The program switches the input to ground and
back and adjusts the scope's amplification value until the voltage reads right, within
about 0.5 %, on each range it fills between 1.5 and 4.6 divisions (3.3 V: 1 V/div and
2 V/div). Other voltages add other ranges; between them they can cover 7.5 mV to 23 V.
A reading more than 15 % off to begin with is refused. The values are kept in your user
folder (`gain-calibration-<serial>.json`); nothing is written to the scope. Run the zero
line again afterwards. **Tried on the scope without saving, against its own reading;
not yet against a meter.**

## Self-test

File → "Self-test…", `ownoscope --selftest` or `:SELFtest?`: with nothing connected to
the inputs, or both held at 0 V, it reads for every range of both channels (DC, ×1)
where 0 V appears and how much noise there is, and fails a range whose zero is more
than 3 converter counts off (25 counts are a division) or whose noise is above 2 counts
RMS, or 1.5 mV RMS where that is more (5 and 10 mV/div, where the noise of whatever
holds the input shows). It changes nothing and puts your settings back. A zero line that is off is mended
by [self-calibration](#self-calibration).

## Pulse and slope triggers

Below 500 ms/div the scope decides when to trigger; the program then finds the same place
in the samples. (For roll mode see above.)

- A pulse trigger fires at the end of the pulse, a slope trigger when the signal reaches
  the second level.
- "≈" is loose: on a VDS1022 it accepted widths within about 5 to 10 % of the one set.
- Widths shorter than a few sample intervals cannot be seen in the samples. In Normal
  and Single mode the scope is then taken at its word; in Auto mode such captures read
  "no trigger".
- The demo signal has the same triggers, done in software.

## Video trigger

Trigger type "Video", on CH1 only: NTSC, PAL or SECAM, on every line, every field, odd
or even fields, or one line by its number. The commands to the scope are those OWON's
program sends. **It has not been tried with a video signal**: pulses imitating sync, from
the test generator, did not trigger it. The level may or may not matter. If you try it,
use "Normal" mode and report what happens.

## External and alternate trigger

Choose them as the trigger's source.

- **Ext** triggers on an edge of a logic signal at the multi port (rising or falling),
  with Auto, Normal and Single and the holdoff. No channel shows that signal, so the
  trigger point on screen is where the scope puts it, to a few samples. Roll mode and
  the demo signal have no external trigger. **Not yet tried with a signal on the port:**
  it is built as OWON's program builds it, and with nothing wired the scope stops
  triggering on the channels, as it should.
- **Alternate** gives each channel its own type, edge, level, width and holdoff, for two
  signals that have nothing to do with each other: both stand still. The scope has no
  Auto / Normal in this case and hands out captures whether a channel triggered or not;
  the program keeps them all in Auto, those with a trigger on either channel in Normal,
  and the first with both in Single. Each trace is moved so that its own trigger sits at
  the trigger point, so **there is no timing between the channels**: phase, delay from
  one channel to the other and power factor are not shown, and math between the traces
  means little. It needs both channels on, no averaging is done, and roll mode falls
  back to the one trigger channel.

## Multi port

"Multi port" under the trigger controls says what the port puts out:

- **Trigger out**: a pulse at every trigger (as before).
- **Pass / fail**: high from a capture that fails the mask test until the next that
  passes, and low while no test runs. The program sets it, so it follows a capture by
  some milliseconds.
- **Level**: high or low by the tick box, or from a script: `:MULTi:MODE LEVel`, then
  `:MULTi:LEVel ON`.

With the external trigger the port is an input. **The output levels of the last two have
not been measured**: how to set them is known from FlorentBR's description only.

## Software triggers

"Software trigger…" in the trigger box. The scope captures as it always does (its own
trigger still decides where each capture sits), and the program keeps only the captures
that hold what you ask for. The others are never shown, counted in statistics, logged,
mask tested or put in the history.

**They catch much less often than a trigger inside the scope would**: what happens
between two captures is missed, and the program looks at some tens of captures a second.
The window says how many it looked at and kept.

| Kind | Keeps a capture in which |
| --- | --- |
| Runt | a pulse crosses one level and comes back without reaching the other |
| Window | the signal leaves, or enters, the band between two levels |
| Timeout | no edge, or no change from high or from low, for longer than a time |
| Pattern | CH1 and CH2 come to be high or low as asked, for any time, longer or shorter |
| Zone | the trace passes through the solid areas you drew and stays clear of the crossed ones |
| Protocol | the [decoder](#decoding-i2c-and-spi) reads a byte, an I2C address or a CAN or LIN identifier of that value |

- Only what is on screen is looked at; what matched is marked there.
- Use Auto mode to have every capture looked at. In Normal and Single mode the scope
  hands out only what its own trigger fired on. Single stops at the first match.
- No averaging while a software trigger is on.
- A timeout is watched without gaps only in [roll mode](#roll-mode) (500 ms/div and
  slower), counted from an edge. At faster timebases a capture has to hold the whole
  stop, so the time must be shorter than the screen. In roll mode the catch shows
  once the screen right of the trigger point has filled.
- Zones need a trigger point, so there are none in roll mode.
- The condition is kept between starts and in setups; it always starts switched off.

## Following the signal

- **Auto range** (in each channel's box) changes volts/div and position while the scope
  runs: wider as soon as the signal clips or outgrows the screen, back on screen when it
  has left it, and finer once it has been lower than two and a half divisions for over a second (and fits the finer range).
  It leaves the timebase alone, and swings under 30 mV at the input (noise).
- **Keep on the signal** (trigger box) moves the level to the middle of the trigger
  channel's signal once it is well away from it; for the slope trigger, both levels. In
  Normal mode a capture is forced every two seconds while none arrives.

Both rest during Single, a mask test, auto set and a Bode sweep. Unlike auto set they
keep looking.

## Capture without the window

For scripts:

    ownoscope --capture out.csv                          # one capture
    ownoscope --capture out.csv --autoset                # auto set first
    ownoscope --capture out.csv --setup bench.json --count 20 --json > readings.json

- The settings and the readings listed come from `--setup` (a file from File → Save
  setup); without it, the defaults. The program's remembered settings are not used.
- The captures go to the file: one as "Save CSV" writes it, several as a series.
  Readings go to standard output, as text or with `--json`; messages to standard error.
- `--timeout <seconds>` (15) is how long to wait for each capture, which matters with a
  Normal trigger. A Single trigger counts as Normal when `--count` is above 1.
- `--demo` uses the demo signal. The exit code is 1 when anything fails.
- JSON values are in volts, amps, seconds and hertz, ratios such as the duty cycle from
  0 to 1; a reading that a capture lacks is `null`.

## Remote control (SCPI)

Programs can set the scope and read captures over TCP, one line of commands at a time,
in the style of SCPI. Either with the window (File → Settings → "Listen for SCPI
commands over TCP", off unless ticked) or without one:

    ownoscope --scpi                # port 5025, this computer only
    ownoscope --scpi 6000 --demo    # another port, the demo signal
    ownoscope --scpi --allow-network

**There is no password.** The program listens on this computer only unless you let
other computers in; then anyone on the network can set the scope and read its captures.
Commands cannot read or write files. A setup file cannot switch remote control on.

Commands take the short form (capitals below) or the long one, in any case; several go
on a line with `;` between them. Numbers may carry a unit and a prefix (`2ms`,
`500mV`). A command with `?` answers with one line; if it fails the line is empty and
`:SYSTem:ERRor?` says why.

| Command | |
| --- | --- |
| `*IDN?` `*RST` `*OPC?` | who it is, default settings, wait until settings are in effect |
| `:RUN` `:STOP` `:SINGle` `:FORCe` | |
| `:AUToset` `:AUToset?` | auto set; with `?` it answers with what it found |
| `:ACQuire:MODE SAMPle\|PEAK\|HRESolution`, `:ACQuire:AVERage <n>` | |
| `:CHANnel<n>:DISPlay ON\|OFF`, `:SCALe <per div>`, `:POSition <divisions>`, `:COUPling DC\|AC\|GND`, `:PROBe <ratio>`, `:INVert ON\|OFF` | a scale becomes the nearest range |
| `:TIMebase:SCALe <s per div>`, `:TIMebase:POSition <0 to 1>` | the position is where the trigger sits on screen |
| `:TRIGger:ALTernate ON\|OFF` | each channel its own trigger; `SOURce` then says whose the commands below set |
| `:MULTi:MODE TRIGger\|PFAil\|LEVel`, `:MULTi:LEVel ON\|OFF` | the [multi port](#multi-port) |
| `:TRIGger:SOURce CH1\|CH2\|EXTernal`, `:MODE AUTO\|NORMal\|SINGle`, `:TYPE EDGE\|PULSe\|SLOPe\|VIDeo`, `:VIDeo:STANdard NTSC\|PAL\|SECam`, `:VIDeo:SYNC LINE\|FIELd\|ODD\|EVEN\|LNUMber`, `:VIDeo:LNUMber <n>`, `:SLOPe POSitive\|NEGative`, `:LEVel <v>[,<v2>]`, `:WHEN LONGer\|EQUal\|SHORter`, `:WIDTh <s>`, `:HOLDoff <s>` | |
| `:TRIGger:STATus?` | `RUN`, `WAIT` or `STOP` |
| `:CAPTure? [seconds]` | wait for a new capture and hold it: the queries below read that one until a setting changes or `:CAPTure:RELease`. Answers `1` |
| `:MEASure:<reading>? [CH<n>]` | `FREQuency PERiod VPP VMAX VMIN MEAN RMS TOP BASE AMPLitude DUTY NDUTy PWIDth NWIDth RISE FALL OVERshoot PREShoot PHASe CREst PFACtor`; `9.9E37` where there is none |
| `:MEASure:ALL? [CH<n>]`, `:MEASure:DELay?` | all readings as `NAME=value`; delay from CH1 rising to CH2 rising |
| `:WAVeform:SOURce CH<n>`, `:WAVeform:FORMat ASCii\|REAL` | |
| `:WAVeform:PREamble? [CH<n>]` | samples, seconds between them, time of the first, unit, triggered (0 or 1) |
| `:WAVeform:DATA? [CH<n>]` | the samples on screen: numbers with commas, or with `REAL` a definite-length block of little-endian 32-bit floats |
| `:SYSTem:ERRor?`, `:SYSTem:SETTings?` | the oldest error; all settings as JSON |
| `:SELFtest?` | the [self-test](#self-test): the verdict, then each range, between `;` (about half a minute) |

Without a held capture each query waits for a new one made with the settings as they
are (the last one when stopped).

## For AI agents (MCP)

`ownoscope --mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) server
on standard input and output. Its tools set the scope, run auto set, measure and fetch
waveforms: `scope_status`, `scope_configure`, `scope_control`, `scope_measure`,
`scope_waveform` and `scope_command` (any command of remote control).

    ownoscope --mcp                              # opens the scope itself
    ownoscope --mcp --demo                       # the demo signal
    ownoscope --mcp --connect 127.0.0.1:5025     # drives a window or --scpi

Only one program can use the scope, so to watch what the agent does, switch remote
control on in the window's settings and use `--connect`. With Claude Code, for example:

    claude mcp add ownoscope -- /path/to/ownoscope --mcp --connect 127.0.0.1:5025

Long waveforms are reduced to pairs of lowest and highest values (500 values unless
more are asked for, up to 5000).

## From Python

[examples/remote.py](examples/remote.py) uses both, with the standard library only:

    python3 examples/remote.py scpi              # auto set, readings, waveforms to CSV
    python3 examples/remote.py mcp --program target/release/ownoscope --demo

## Capture files

"Save CSV" writes the part of the capture on screen. The first line,
`# OWNOScope {…}` (the earlier spelling, kept so that all versions read each other's
files), holds the settings the capture was made with (the timebase in
seconds per division) and what the screen showed; skip it in other programs. Below it
is plain CSV: `time_s` from the trigger point, then `ch1_V` / `ch2_V` (`_A` for a
current channel). A saved series from the capture history holds one such block after
the other, each with its time in the first line. Files without the first line, as older versions wrote them, open
too, with timebase and scales chosen to show the whole signal.

## Exports, reports and other programs' files

File → **Export** writes the part of the capture on screen:

| Format | Contents |
| --- | --- |
| Text (`.txt`) | tab separated: `time_s`, `ch1_V`, `ch2_V` (`_A` for current) |
| Excel (`.xlsx`) | the same columns on one sheet |
| NumPy (`.npy`) | the binary form: a 64-bit array, one row per sample, the same columns (`numpy.load`) |
| WAV (`.wav`) | 16 bits, one sound channel per scope channel, at the real sample rate; full scale is the furthest the converter reaches from 0 V at that range |

File → **Test report…** writes one web page (HTML) with a picture of the window, the
channel and trigger settings, the chosen readings with their statistics, the delay and
the mask test's counts. **Print report…** opens the same page in the browser, from
which it can be printed or saved as PDF.

File → **Open capture…** (and `--open`) also reads the files of OWON's VDS1022
software:

- **BIN** (one screen) and **CAP** (a recording): a CAP's frames become the capture
  history, so each step of the history is one frame. Times of the frames are not known.
  A CAP holds a highest and a lowest value for each stretch of time (2000 pairs per
  frame); each pair is shown as its middle, so a pulse shorter than a stretch shows at
  half its height at most.
- Its **CSV**, with times and values in the units of its header.

Files of other scope models are refused. Writing OWON's formats is not supported.

## Probe compensation

"Probe compensation…" in the side panel. Set the probe and its channel to ×10, clip the
probe to the scope's probe output (about 1 kHz) and show a few periods ("Auto set"
does). The helper reads the level shortly after each edge against the level just before
the next one: rounded corners mean under-compensated, peaks over-compensated, within
1 % of the step is good. Turn the screw; the helper says whether it is getting better
or worse. Which way to turn differs between probes.

## Zoom FFT

With a narrow span in the spectrum view, "Finer steps in a narrow span" (on by default)
computes the span itself at every pixel (chirp-Z transform), so a peak's frequency and
level read between the steps of the whole transform. It does not separate components
better: that takes a longer record (a slower timebase). Held spectra (average, peak and
min hold) are drawn as before.

## Spectrogram

"Spectrogram…" draws spectra over time as colours: frequency across, time downwards.

- **Over captures**: a row for each capture, up to 400, the newest at the bottom. A
  change of ranges, timebase, channel or window starts again. Time between captures is
  not to scale.
- **Within the capture**: stretches of the capture on screen (128 to 2048 samples,
  overlapping by three quarters), so a change within one record shows. Long stretches
  give fine frequencies and coarse times.

"Span" and "Starts at" choose the frequencies across the picture (its own, not those of
the spectrum view); dragging the picture sideways moves it and the wheel over it narrows
or widens it. Pointing at the picture reads frequency, level and time, and "Save
values…" writes every row as CSV.

## Eye diagram

"Eye diagram…" lays the bits of a serial signal over each other. The program finds the
bit clock from the signal's edges: the shortest time between two edges is taken as one
bit, and whole numbers of bits between the others refine it. Tick "Bit rate" to give it
instead, which is needed if the shortest pulse on screen is two or more bits. After more
than 12 bits without an edge the clock takes a new phase, so asynchronous links work.
Readings: bit rate, eye height and width, jitter of the edges about the clock, the two
levels and Q. It needs at least 6 samples a bit (so signals up to some megabits per
second) and some tens of bits on screen; it collects over every capture until the
ranges, timebase, channel or rate change.

## Jitter

"Jitter…" times the edges of one signal over captures: periods, the change from one
period to the next, time interval error (each edge against a steady clock fitted to its
capture), and high and low widths, each with mean, RMS and peak-to-peak jitter, a
histogram and CSV of all values. Both work on what is on screen. Edges are placed
between samples, which for an edge faster than the sample spacing is only good to a
sample, and noise on a slow edge adds jitter too: measure a clean source first to know
the floor.

## Power

"Power…" reads the capture on screen:

- **Ripple** of each channel: mean, RMS of the rest, and peak to peak (use AC coupling
  and a finer range for small ripple on a high level; the mean is then about zero).
- **Harmonics** of the mains (found between 45 and 65 Hz) or of a typed frequency: RMS
  and percent for up to the 40th, THD, a bar chart and CSV. Show at least one period,
  better ten (20 ms/div).
- **Real and apparent power**, reactive power, power factor and the cosine between the
  fundamentals, with the voltage on one channel and the current on the other (that
  channel set to show Amps). Over whole periods where there is a fundamental.

No limits of any standard are applied. **Never connect the probes to the mains
directly**: the scope's grounds are joined to the computer's. Use an isolated current
probe or transformer and a differential probe or a low-voltage transformer.

## Decoder files

"Serial decode" → "List" → "Save CSV…" writes one line per result, in time order.
Times are in seconds from the trigger point, and only what is on screen is decoded.

| Protocol | Columns | Last column |
| --- | --- | --- |
| UART | `start_s,end_s,channel,hex,decimal,text,error` | empty, `framing` or `parity` |
| I2C | `start_s,end_s,event,hex,decimal,text,ack` | `ack`, `nak`, or empty |
| SPI | `start_s,end_s,channel,bits,hex,decimal,text,error` | empty or `short` |
| CAN, LIN, 1-Wire | `start_s,end_s,field,hex,decimal,text,note,error` | empty or `error` |

I2C events are `start`, `restart`, `write to` and `read from` (with the 7-bit address),
`data`, `broken` (a byte cut short) and `stop`. A 10-bit address shows as an address
0x78 to 0x7B followed by a data byte.

## Decoding I2C and SPI

Both need the two channels, so neither has a chip select or a second data line.

- **I2C** is read from the first start condition on screen; bytes before it cannot be
  told apart.
- **SPI** words end where the clock rests longer than 1.5 clock periods (or a "Pause"
  set by hand). Without such pauses the bits are counted off, so put the start of a
  burst on screen. "Read on" rising suits SPI modes 0 and 3, falling modes 1 and 2.
  A word with too few clock pulses is marked in red.

## Decoding CAN, LIN and 1-Wire

Each needs one channel. Only whole frames on screen read well:

- **CAN**: a frame is read when the line has rested for six bit times before it, on
  screen. "Dominant: Low" suits a transceiver's receive pin (CAN_L, which a dominant bit
  also pulls low, with a hand-set threshold between its two levels); "High" suits CAN_H.
  CAN FD is not decoded. A frame nobody acknowledged is marked.
- **LIN**: frames begin at a break of at least 10.5 bit times followed by the sync byte
  0x55. The last byte of a response counts as its check sum, so have the whole response
  on screen: one that the screen's edge cuts off is marked "cut short" instead.
- **1-Wire**: read from the first reset on screen; samples at least every 5 µs
  (1 ms/div or faster). After "search ROM" the slots are only counted. Overdrive speed
  is not decoded.

## Sound and .oszi files

"Open capture…" and `--open` also read WAV files (8 to 32 bit PCM or 32 bit float, the
first two channels, full scale reading as 1 V) and the `.oszi` files of Oszi Waveform
Analyzer (the first two channels; digital ones read as 0 and 3.3 V). A file is shown
whole, up to 4 million samples a channel: zoom to look closer. File → Export writes
the part on screen as `.oszi` too.

"Sound input" under "Scope connection" records from the computer's sound input (left
is CH1, right CH2) in place of the scope, at 48 kS/s shown at the rate of the
timebase. 1 V is full scale; nothing says what voltage that is. It needs `arecord`
(Linux, part of ALSA's tools), `rec` (SoX) or `ffmpeg` (macOS), or `sox` (Windows and
FreeBSD). `OWNOSCOPE_SOUND_DEVICE` names another input than the usual one: an ALSA
device on Linux, a device such as `/dev/dsp1` on FreeBSD. Only tried with silent
devices, on Linux and FreeBSD. Recording runs only while this source is chosen and running.

## Editing a capture

Stop, choose the time cursors, and use "Edit" below them: cut, copy, paste at the
first cursor, delete or keep only the stretch between them, with undo. The result is
shown like an opened file (save it from the File menu); Run goes back to the live
signal.

## Phosphor screen

Tick "XY: CH1 against CH2", then "Phosphor screen": the trace is brighter where the
beam moves slowly and fades after the set time. "Replay the record" draws the capture
or file on screen from start to end, again and again, at real time or slower, as
pictures made of sound ("oscilloscope music") are meant to be watched. A sound file
opens with both zero lines in the middle.

## CAN FD

The CAN decoder also reads FD frames: rate switch, up to 64 bytes, stuff count and the
17 or 21 bit check sum. "Bit rate" is that of the start and end of a frame, "FD data
rate" that of the data; "Automatic" tries the usual pairs and takes one with a good
check sum. "Read at" sets where in a bit each is sampled. Checked on a capture of a real FD bus
from Oszi Waveform Analyzer's samples, not yet captured with this scope.

## Smart cards

"Smartcard" reads the I/O line of a contact card (ISO 7816-3), from before the card's
answer to reset: both bit conventions, the answer's fields, a PPS exchange, the change
of bit rate after it (or at once for a card in specific mode), parity and refused
characters, and the first five bytes of commands. The whole session must fit on the
screen at a timebase that still gives four samples a bit at the fastest rate: the
record is 5000 samples, so short sessions only.

## USB

"USB" reads full speed (12 Mbit/s) and low speed (1.5 Mbit/s) from D+ on one channel and
D− on the other: packet kind, address and endpoint, frame number, data, check sums. At
100 MS/s there are 8 samples to a full speed bit and the record holds 50 µs, enough for
tokens, handshakes and data packets up to about 40 bytes, not a whole 64 byte packet
with its token. Use ×10 probes with short ground leads; a trigger on D+ catches
whichever packet comes. Full speed was checked on a 250 MS/s capture of a real bus (Oszi Waveform
Analyzer's sample), not yet on this scope; low speed was tried with the test
generator.

## Infrared remote controls

"Infrared" reads NEC (with its repeat), Samsung, Sony and RC-5 codes from a receiver
module's output or from the signal that drives the sending diode (a carrier is taken
out). 10 ms/div shows a whole frame. Buttons are named for the small 21 key remote of
electronics kits (NEC address 0), Samsung and Sony televisions and the RC-5 television
commands.

## Magnetic stripes

"Magnetic stripe" reads one track: track 1 or tracks 2 and 3, in either direction, with
parity and the check character. The signal is the logic output of a head amplifier, or
"Read head" for the head itself (its peaks are the flux changes). Use roll mode or a
slow timebase with Single, so that a whole swipe is on screen. Checked on real captures of bank cards (Oszi Waveform Analyzer's
samples) and with the test generator, not yet with a head on this scope.

## PN532

With "Read as PN532 frames" the bytes that the UART, I2C or SPI decoder reads are shown
as the NFC chip's frames: ACK and NACK, direction, command and reply names, data and
check sum. Over SPI set the bit order to LSB first.

## K-line

"K-line" among the serial decoders reads vehicle diagnostics: ISO 14230 (KWP2000)
messages and OBD over ISO 9141-2, from 8N1 serial at 10400 baud unless set otherwise.
Each message shows its format byte, addresses, length, service (with the name of the
common ones, replies and refusals) and checksum. A pause of more than 20 ms ends a
message. The 5 baud initialisation itself is not read; its answer (sync and key bytes)
is.

The K-line runs at the vehicle's battery voltage (12 or 24 V): use a ×10 probe. The
scope's ground is the computer's ground: connect it only to the vehicle's ground.

## One-wire half-duplex links

With one wire for both directions (K-line, LIN, many sensor and servo buses), the
program can tell who sent what. Put a resistor of a few hundred ohms, or two diodes
against each other, in the line between the two sides, CH1 on one side and CH2 on the
other: the side that pulls the line low goes lower than the other. Choose "One wire"
among the UART channels, or "Both ends" for K-line. The threshold under CH1 says when
the line counts as low; it must lie above the level of the side that does not send.
Stretches that neither side holds clearly lower are counted and left out. Tried only
with two separate signals from the test generator, not yet with such a wire.

## Install

Each [release](https://github.com/matjanss/OWNOScope/releases) has a package for macOS
(Apple silicon), Linux (x86-64) and Windows (x86-64). Unpack it and start `OWNO Scope.app`,
`ownoscope` or `ownoscope.exe`. (Release 0.1.0 still has the earlier names,
`OWNOScope.app` and `owonscope`.)

The programs are not signed by a registered developer. On macOS, open the app once, then
allow it under System Settings → Privacy & Security → "Open Anyway"; or remove the
download mark first:

    xattr -dr com.apple.quarantine "OWNO Scope.app"

Command line options go to the program inside the app:
`"OWNO Scope.app/Contents/MacOS/ownoscope" --probe`.

On Linux, `./install-desktop-entry.sh` from the unpacked package adds OWNO Scope with
its icon to the applications menu; Wayland shows a window's icon only that way. Built
from source: `packaging/linux/install-desktop-entry.sh target/release/ownoscope`.
Run it again after moving the program.

### FreeBSD

Releases after 0.3.1 also have a package for FreeBSD 15 (x86-64). **Little tried:** in a
virtual machine with the scope passed to it, it builds, passes its tests, uploads the
FPGA firmware, talks to the scope and passes the bench tests, and the window draws on a
virtual X server. Nobody has used it on a FreeBSD desktop yet.

A desktop normally has what the window needs (X11 or Wayland libraries, `libxkbcommon`,
Mesa). File dialogs go through `xdg-desktop-portal`; install `sox` for the sound input,
sound output and, without a sound theme, beeps. The screen is kept on under GNOME, and
on other X11 desktops with `xset`; not under other Wayland desktops. Set up
[USB access](#per-platform-usb-setup) first.

## Build

Install Rust (https://rustup.rs), then in this folder:

    cargo build --release
    ./target/release/ownoscope

On FreeBSD, `pkg install rust pkgconf` brings all that building needs (tried with Rust
1.98 on FreeBSD 15.1; 1.95 or newer is needed).

## Per-platform USB setup

- **macOS**: nothing to install.
- **Linux**: allow your user to open the scope, then re-plug it:

      echo 'SUBSYSTEM=="usb", ATTRS{idVendor}=="5345", ATTRS{idProduct}=="1234", MODE="0666"' | \
        sudo tee /etc/udev/rules.d/70-owon-vds1022.rules
      sudo udevadm control --reload-rules

  Newer kernels bind a serial driver to the scope; the app detaches it automatically.
- **FreeBSD**: only root may open USB devices. To let every user open the scope, save
  this as `/usr/local/etc/devd/ownoscope.conf`:

      notify 100 {
          match "system" "USB";
          match "subsystem" "DEVICE";
          match "type" "ATTACH";
          match "vendor" "0x5345";
          match "product" "0x1234";
          action "chmod 0666 /dev/$cdev";
      };

  then run `service devd restart` as root and re-plug the scope. Without it the program
  says that no scope is found.
- **Windows**: the app talks through WinUSB. If the scope has the vendor driver
  installed, switch it to WinUSB once with Zadig (https://zadig.akeo.ie).

## FPGA firmware

The scope forgets its FPGA image at every power-on, so the program uploads one when it
connects. The images are OWON's and are **not part of this repository**.

- The first time one is needed, the app asks before downloading it from
  [FlorentBR's OWON-VDS1022 repository](https://github.com/florentbr/OWON-VDS1022)
  (a fixed commit). Only the image for your board version (V1 … V5) is fetched.
- The download is checked against a known SHA-256 and kept in your user data folder
  (Linux `~/.local/share/ownoscope/firmware`, macOS
  `~/Library/Application Support/OWNOScope/firmware`, Windows
  `%APPDATA%\OWNOScope\data\firmware`). After that no internet connection is needed.
- If you already have the file, choose it in the same question or under
  "Scope connection".
- Without the window: `ownoscope --probe --download-firmware`.

## Protocol sources

USB commands, calibration and data layout follow FlorentBR's documentation of the
scope (github.com/florentbr/OWON-VDS1022, Python API) and were cross-checked with
the protocol notes in github.com/ismi9/owon-vds-c2. If something misbehaves with
the real scope, open "Device log", press "Copy all" and send the text along.

## License

OWNO Scope is under the [MIT license](LICENSE). That license does not cover OWON's FPGA
images, which are downloaded separately, or the IBM Plex Sans font built into the program,
which is under the [SIL Open Font License](assets/fonts/OFL.txt).

## Bench tests with the signal generator

With an ESP32 running [tools/siggen](tools/siggen/README.md) on USB, its GPIO25 and
GPIO26 on the CH1 and CH2 probes (×1) and the grounds joined, the program tests itself
against known signals:

    ownoscope --bench                 # all tests, some minutes
    ownoscope --bench uart            # those with "uart" in their name
    ownoscope --siggen "square 1 1k"  # set a signal by hand

It covers levels, square waves and their readings, delay and phase, sine, spectrum,
serial, I2C, SPI, CAN, LIN and 1-Wire decoding, the history, search, logger, mask test,
cursor gating, reference comparison, spectrum quality, channel power, the frequency
counter, probe correction, gapless recording, `--capture`, the Bode plot, math
formulas, filters, the XY phase, probe compensation,
the spectrogram, zoom FFT, eye diagram, jitter and power readings,
pulses, pulse-width, slope, far-level, alternate and unwired external triggers, holdoff, auto set, Single, Force,
roll mode, the software triggers, auto-ranging, remote control, the MCP tools and the
self-test. Captures of failed tests are saved in `shots/bench/`. Close the
OWNO Scope window first, as only one program can use the scope. On macOS, Windows and
FreeBSD (`/dev/cuaU0`, for example) name the generator's serial port with `--port`.

## Development

Open the folder (or `OWNOScope.code-workspace`) in VS Code / VS Codium and install the
recommended extensions (rust-analyzer, CodeLLDB, Even Better TOML).

- Ctrl/Cmd+Shift+B builds; Terminal → Run Task offers Run, Test, Lint and
  "Check scope over USB"; F5 starts the debugger.
- Before committing: `cargo fmt`, `cargo clippy --all-targets`, `cargo test`.
  `cargo test -- --ignored` also checks the firmware downloads (needs internet).
- `--calibrate` runs [self-calibration](#self-calibration) without the window, with
  nothing on the inputs; with `--factory` it goes back to the factory values.
- `--trigger-check` tests the trigger at every timebase with a signal on CH1.
- `--open capture.csv` starts by showing a saved capture.
- `--autoset` runs auto set on the scope without the window (`--demo` for the demo
  signal); `--setup file.json` starts with a saved setup.
- `--probe` opens the scope, loads its FPGA and grabs one capture, printing the USB
  conversation.
- `--screenshot file.png` saves a picture of the window and exits (use the `shots/`
  folder, which git ignores); `OWNOSCOPE_LIVE=1` makes it use the real scope instead
  of the demo signal.

| Path | Contents |
| --- | --- |
| `src/vds1022.rs` | USB protocol, calibration, FPGA upload, data frames |
| `src/usb.rs` | the USB transfers: `nusb`, or the system's libusb on FreeBSD |
| `src/acquisition.rs` | capture thread, edge alignment, demo/scope switching |
| `src/softtrig.rs`, `src/autorange.rs` | software triggers, ranges and level that follow the signal |
| `src/analysis.rs` | readings, overload and math trace derived from one capture |
| `src/autoset.rs` | auto set |
| `src/spectrum.rs` | FFT, held spectra, markers' helpers, quality readings, channel power, phase |
| `src/stream.rs` | recording every sample: joining blocks, the file |
| `src/counter.rs`, `src/correction.rs` | frequency counter, probe and cable correction |
| `src/history.rs`, `src/search.rs` | capture history, searching captures |
| `src/bode.rs`, `src/sweep.rs` | frequency response and the stepped sweep |
| `src/generator.rs` | the signal generator on its serial port |
| `src/stimulus.rs` | the sources a sweep can set: test generator, Siglent, JDS6600, sound |
| `src/mask.rs`, `src/logger.rs` | mask test, slow logger |
| `src/awake.rs`, `src/beep.rs` | holding off sleep, sounds |
| `src/capture.rs` | `--capture` |
| `src/persistence.rs` | counts behind timed and colour-graded persistence |
| `src/decode.rs`, `src/decode/` | logic levels; UART, I2C, SPI, CAN, LIN and 1-Wire decoding |
| `src/headless.rs` | checks without the window |
| `src/bench/` | bench tests with the signal generator |
| `src/processing.rs` | high resolution, filters and averaging |
| `src/formula.rs` | math expressions |
| `src/picture.rs` | the drawing of a whole capture |
| `src/convert.rs`, `src/report.rs` | text, Excel, NumPy and WAV export; the test report |
| `src/vendor.rs` | reading the files of OWON's software |
| `src/probecomp.rs` | probe compensation |
| `src/calibration.rs` | self-calibration and its file |
| `src/export.rs` | saving and opening captures (CSV) |
| `src/measure.rs` | measurements, including delay statistics |
| `src/app/` | window: screen, controls, readouts, decoding, dialogs |
| `src/settings.rs` | scope settings |
| `src/demo.rs` | demo signal |
| `src/firmware.rs` | download, check and storage of the FPGA images |
| `tools/siggen/` | test signal generator, ESP32 firmware ([its README](tools/siggen/README.md)) |

Pushing a version tag (`v0.2.0`, matching the version in `Cargo.toml`) tests and builds
on macOS, Linux, Windows and FreeBSD and attaches the packages to that release on
GitHub. A failing FreeBSD build does not hold back the other three.
`gh workflow run release -f tag=v0.1.0` does the same for a tag that already exists.
Nothing else starts a cross-platform build.

Planned work is in [TODO.md](TODO.md), tests in [TESTPLAN.md](TESTPLAN.md).
