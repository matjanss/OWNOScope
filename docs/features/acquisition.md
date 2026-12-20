# Channels and acquisition

[Manual](../README.md) › Channels and acquisition

This page covers how the signal gets from the probe to the screen: the settings of each
channel, the timebase, the ways of making samples, and the helpers that choose settings
for you.

## The screen

The screen is 10 divisions wide and 8 high. **Volts/div** says how many volts one
division stands for vertically, **time/div** how much time one division covers
horizontally.

The converter has 8 bits, with 25 steps to a division. To get the finest readings,
choose the range in which the signal fills as much of the screen as it can without
leaving it. A signal that runs off the converter's range is marked **OVERLOAD**; its
readings are then wrong and are left out of the statistics.

## Channel settings

Each channel has its own card in the inspector (**CH1**, **CH2**). The arrow at the bottom
of a card folds the two cards of its row to their number, volts/div and coupling, and
unfolds them. The `>` beside the channel's number folds the two to one line: number,
name and switch. With four channels, CH1 and CH2 fold apart from CH3 and CH4. A channel that is off keeps its card, greyed.

![The inspector: the two channel cards, the Timebase card and the Trigger card.](../images/cards.png)

| Setting | What it does |
| --- | --- |
| Channel on | Switches the channel off altogether, in the scope too. With one channel off, captures come about a third faster; the highest sample rate stays 100 MS/s. Keys 1 and 2 |
| Name | Behind the card's dots. Shown on the screen and saved with captures and setups |
| Volts/div | 5 mV to 5 V per division at the input; the probe ratio multiplies this |
| Auto | The button beside volts/div: lets the range [follow the signal](#following-the-signal) |
| Coupling | **AC** removes the steady part, to look closely at ripple on a high level. **DC** shows the whole signal. **GND** shows where 0 V is. The VDS1022 cannot ground its inputs, so for GND the program draws the zero line itself (as OWON's program does): it does not show an error of the scope's own zero |
| Pos | Moves the 0 V line up or down; you can also drag the marker left of the screen. **0** beside the value centres it |
| Invert | Behind the card's dots, as are Name, Shows and Correction. Shows the signal upside down. The trigger, readings, math and export all follow |
| Bandwidth limit | Behind the card's dots, for a scope that has one (the [Siglent](../advanced/network-instruments.md#siglent-sds1000x-e), not the VDS1022): its own low-pass against noise |
| Probe | The attenuation of the probe: ×1, ×10 and other common ratios from the list, or any from ×0.001 to ×100000: click the box and type it (Enter takes it, Escape does not), or pick one from the list behind its arrow |
| Shows | Volts, or [amps](#measuring-current) |
| Filter | A [software filter](#software-filter): its kind (**LP** low-pass, **HP** high-pass, **BP** band-pass, **BS** band-stop) and beside it the cut-off, which works like the probe's box: type it (such as 3k) or pick one. A band has its upper end on a second line, **To** |
| Correction | Takes a probe's or cable's [frequency response](bode.md#probe-and-cable-correction) out of the channel |

**Set the probe ratio to what the switch on the probe says.** The scope cannot tell,
and a wrong setting makes every voltage wrong by that factor. Use ×10 for fast signals:
it loads the circuit less and has far more bandwidth than ×1. Check the probe's
[compensation](maintenance.md#probe-compensation) once.

### Measuring current

A scope measures voltage. To show current, put a small resistor (a shunt) in the line
and measure across it, or use a current probe. Set **Shows** to Amps and give the
**Sensitivity** in mV/A: a 1 Ω shunt gives 1000 mV/A, a 0.1 Ω shunt 100 mV/A. Type it into
the box (Enter takes it) or pick a common one from the list behind its arrow.

Scales, trigger, cursors, readings, spectrum and saved files are then in amps, and the
math trace gives W (V × A), Ω (V ÷ A) or S. A probe ratio, if any, applies first. A
reference trace is hidden while its channel shows the other unit.

Remember that the scope's grounds are joined: a shunt can normally only sit in the
ground side of a circuit.

### Software filter

![CH1 is the generator's square wave; CH2 is the same signal through the software low-pass at 3 kHz.](../images/filter.png)

Removes frequencies you do not want to see. **Low-pass** keeps what is below the cut-off
(to remove noise), **high-pass** what is above it, **band-pass** what lies between two
frequencies and **band-stop** everything else.

The filter works on the captured samples, without shifting the signal in time, and is
3 dB down at the cut-offs. Its slopes are gentle, and a narrow filter has not settled
at the two ends of a record.

## More than two channels
A scope with four inputs gets
four channel cards in the inspector, two to a row, with CH3 and CH4 in their own colours
(Settings → Appearance changes them). The screen, the split panes, the readings, the
spectrum, the persistence and phosphor, the scrollback, auto set, auto range, the self-test,
the exports (CSV, the report, `.oszi` with the first two channels that carry data) and the
SCPI commands (`:CHANnel3…`) all go by the number of channels the scope has. The keys
**3** and **4** switch CH3 and CH4, **Ctrl 3** and **Ctrl 4** choose them as the trigger
source. A scope with two inputs looks as before.

The decoders, the software triggers, the math trace, XY, the Bode plot, the logger and
the mask test take any of the channels; where two signals are used, you choose which two.
The volts and amps of [power analysis](signal-analysis.md) are still looked for on CH1
and CH2 only.
**CH3 and CH4 have not been tried on a real scope**: the program is tested against a mock
scope of four inputs and a demo of four (`OWNOSCOPE_DEMO_CHANNELS=4`).

## Timebase

| Setting | What it does |
| --- | --- |
| Time/div | 5 ns to 100 s per division. ← → keys, or the mouse wheel over the screen |
| Trigger point | Where on the screen the trigger moment sits; also the triangle at the top of the screen. Move it left to see what happens after the trigger, right to see what led up to it |
| Acquire | How [samples are made](#sample-peak-detect-high-resolution) |
| Average | [Averaging](#averaging) over captures |
| Sample rate | Shows how many samples a second you are getting |

The sample rate follows from the time/div, up to 100 MS/s. A capture is 5000 samples
across the screen at most timebases, and this cannot be made longer. At 5 and 10 ns/div
the screen holds only 5 and 10 samples; the trace between them is reconstructed.

**Choose the timebase with the sample rate in mind.** A signal faster than half the
sample rate shows up at a wrong, lower frequency (aliasing). If a frequency looks
implausible, try a faster timebase.

## Sample, peak detect, high resolution

![One 150 ns pulse in 20 ms, at 5 ms/div. Above, sample mode misses it on most captures; below, peak detect shows it every time.](../images/peak-detect.png)

![A pulse shorter than the gap between samples under each of the three ways of making samples.](../images/acquire-modes.svg)

"Acquire", on the Timebase card, chooses how samples are made.

| Mode | How it works | Use it to |
| --- | --- | --- |
| Sample | One reading for each sample | See the signal as it is. The normal choice |
| Peak detect | The scope keeps the highest and the lowest reading of every pair of samples | Catch short spikes at slow timebases, and notice aliasing |
| High resolution | Each sample is the mean of up to 16 neighbours, or of up to 200 if you choose | Look at slow, small signals with less noise |

**Peak detect.** A pulse far shorter than the sample interval still shows (150 ns pulses
do at every timebase, roll mode included). The price: the noise's extremes show too, so
an idle input looks about twice as noisy, and the smallest signal that gets a frequency
is twice as large. Times (frequency, period, duty, widths) are read with each pair
taken as one: the pair at an edge holds the new level and a reading on the way, which
is not counted as two more edges. Averaging is off. At 5 µs/div and faster every reading is a sample
anyway, so nothing changes. The spectrum gains noise at its upper end. The demo signal
ignores this mode.

**High resolution.** Noise on a steady level falls to about a quarter, which gives
roughly 2 bits finer steps. The bandwidth falls with it, to about 1/36 of the sample
rate; the Timebase card shows it. The program does the averaging itself, so at fast
timebases, where a screen holds few samples, the mean covers fewer, and none from
500 ns/div on. It needs a little noise to work, and does not make levels more accurate.

![A noisy 1 kHz wave at 200 mV/div: above, Sample; below, High resolution.](../images/high-resolution.png)

**Mean of.** With High resolution chosen, a box under Acquire says how many samples
each mean takes: **Auto** (as many as the screen allows, up to 16) or a number from 2 to
200, picked from the list or typed. Beside it stand the effective resolution and the
rate that is left: a mean of 64 samples at 100 kS/s reads **≈ 11.0 bits at 1.56 kS/s**,
because the converter's 8 bits gain half a bit for each doubling. That holds only where
noise of about one step moves the readings: a steady, noiseless level gains nothing, and
the converter's own faults (its uneven steps) stay. The bandwidth falls to about 0.44 of
the rate left. A chosen mean is kept to a quarter of the screen's samples, so the
fastest timebases take fewer than asked; the Timebase card says how many.

Auto set looks with plain samples and then returns to your choice.

## Averaging

**Average** takes the mean of the last 2 to 64 triggered captures. What repeats stays;
noise that does not repeat fades. Use it on a steady, well triggered signal. A changing
signal gets smeared. Averaging is off in roll mode, with peak detect, with the
[alternate trigger](triggers.md#alternate) and while a
[software trigger](triggers.md#software-triggers) is on.

With the [scrollback](history-testing.md#scrollback) on, timebases from 5 ms/div to
200 ms/div are read without gaps and triggered by the program: see
[what that changes](history-testing.md#the-scopes-trigger-and-the-programs).

## Roll mode

![Roll mode at 1 s/div: the traces move in from the right as samples arrive.](../images/roll.png)

From 500 ms/div (1000 samples per second) to 100 s/div (5 per second), waiting for a
whole screen would take too long. The screen then fills while the signal is sampled: the
newest sample is at the right edge, and the trace moves left, like a chart recorder.

- A change of time/div, volts/div, position or coupling, or switching a channel on or
  off, starts the trace again, as do Stop and Run. Other controls leave it as it is.
- Readings, cursors, zoom, spectrum and decoding work on what is on screen.
- Averaging is off, and the moving trace is left out of statistics and persistence.
- In **Auto** mode the trace keeps rolling and is not triggered.
- In **Normal** and **Single** mode it rolls until the signal triggers and the screen to
  the right of the trigger point has filled; then that capture is shown. Normal keeps it
  until the next one is complete; Single stops. **Force** takes the screen as it is. A
  change of the trigger controls or the trigger point brings the moving trace back and
  looks only at what happens from then on.
- The program does this triggering itself, on the samples. All edge, pulse-width and
  slope settings and the holdoff apply, but what happens between two samples (a pulse
  shorter than 1 ms at 500 ms/div, 200 ms at 100 s/div) is not seen. Use peak detect to
  see short pulses.

## Auto set

**Auto set** (A) finds settings for whatever is on the inputs, useful as a starting
point with an unknown signal. It:

1. looks with the widest ranges and a slow timebase to see roughly where each signal is;
2. fits volts/div and position, giving each channel that is on its own part of the
   screen;
3. tries timebases from fast to slow until the signal repeats, then shows about three
   periods, with the trigger in the middle of the signal.

Going from fast to slow means a fast signal is never mistaken for a slow, aliased one.
A swing under 30 mV at the input counts as no signal, and so does
[crosstalk](#crosstalk-between-the-channels) from the other channel. A channel that
turns out to clip while the timebase is searched gets a wider range. If nothing changes
on either input, your settings are left as they were. A signal that does not repeat often enough
gets fitted ranges but no locked timebase. Auto set goes no slower than 200 ms/div.
Pressing the button again, or changing a setting while it runs, stops it.

### Crosstalk between the channels

Crosstalk is a shortcoming of the VDS1022i: a signal on one channel shows up, much
smaller, on the other one. Measured with 3.3 V square waves on one channel, the idle
channel showed brief spikes at their edges of up to 0.4 V peak to peak (probes and
their ground leads may add to this). Without precautions auto set can take these spikes
for a signal, magnify them and trigger on them.

So auto set ignores a channel's trace when **both** of these hold:

- it is **small**: under a fifth of the other channel's signal, peak to peak;
- it is **spiky**: it rests at one level nearly all the time (a duty cycle under about
  5 %, or over about 95 %).

An ignored channel gets a range of 1 V/div or coarser and is not triggered on.

This cannot tell crosstalk from a real signal that looks the same. With 3 V pulses on
one channel, the other channel carries:

| Other channel | Auto set |
| --- | --- |
| 0.8 V pulses, any duty cycle | Fitted: more than a fifth of 3 V |
| 0.5 V square wave, 50 % duty cycle | Fitted: small, but not spiky |
| 0.5 V pulses, 2 % duty cycle | **Ignored**, as if they were crosstalk |

The sizes are compared at the scope's inputs, after the probes. A 0.8 V signal through a
×10 probe beside a 3 V signal through a ×1 probe arrives as 0.08 V against 3 V, so
narrow pulses of that kind are ignored too. Overshoot and ringing count towards the
size of the large signal.

To measure small, narrow pulses beside a large signal, switch off **Settings → Run and
auto set → Ignore crosstalk on an idle channel**, or set that channel's range and the trigger
by hand: only auto set is affected. With the switch off, auto set may fit and trigger on
crosstalk. The switch also applies to auto set asked for by
[remote control](../advanced/remote-control.md) of the window; `--autoset` and `--mcp`
without a window always ignore crosstalk.

## Identify

**Identify** (next to Auto set) names what is on the inputs, for an unknown signal
where you would otherwise have to guess the decoder and its settings first. It looks at
the capture on the screen and opens a window with one card per input:

![The Identify window: one card per input with what was found and an Apply button.](../images/identify.png)

- **Flat or steady:** DC level; a single edge.
- **Two levels** (a logic signal): a **clock**, **PWM** or a **pulse train** when the
  rising edges come regularly (with the number of odd or missing pulses among them);
  otherwise serial data, but only once a decoder reads it cleanly: **CAN** (also
  **CAN FD**, with the rate its data switches to) with good CRCs, **1-Wire** (a reset
  pulse and bytes the decoder reads), **LIN** with a correct identifier, or **UART** with the stop bits where they
  belong (8N1, and 8 or 7 bits with even or odd parity, also on a line that rests low).
  A bit rate that merely fits is not enough, and one character repeated over and over is a
  pulse train, not a message. What matches nothing is called a digital signal without a
  pattern.
- **Both inputs together:** **I2C** (the clock rests high, the data changes while it is
  high only for starts and stops, and the decoder finds addresses) and **SPI** without a
  chip select (a clock that runs in bursts, data changing next to its edges; the mode
  and the word length are worked out). A bus takes both inputs; they are then not
  named again alone.
- **Analog:** **sine**, **mains** (45 to 65 Hz), **triangle**, **sawtooth** (rising or
  falling) from the sizes of the harmonics; **periodic** for another repeating shape;
  **noise** when nothing repeats.

Each card says how sure Identify is. An input that only picks up what is on the other
one (spikes at its edges, under a fifth of the other's size at the inputs, after the
probes) is called **No signal**, not noise or a pulse train; the switch of
[crosstalk](#crosstalk-between-the-channels) in Settings decides this too, and a
clean signal of its own on that input (a sine, a clock, a bus) stays what it is. Where there is something to set, **Apply** sets
the trigger (an edge on the right input, at the right level and slope; or a pulse-width
trigger where one catches the thing better: a narrow pulse or a missing one in a pulse
train, the reset of a 1-Wire line, the break of a LIN frame) and switches the
decoder on with its settings. Nothing changes until you press it, and the ranges and
the timebase stay as they are. With one or two periods on the screen the answer is
given, but with less certainty: widen the timebase for a surer one.

**Settings → Run and auto set → Auto set also identifies the signals** opens the
window by itself when auto set is done (off by default).

Limits: a signal needs at least about four samples per bit or clock period to be named,
and a record that holds only a part of a message names it less surely. Manchester, AM, FM and
video are not named; the decoders of the window still read them
when you pick them.

## Following the signal

Unlike auto set, which runs once, these keep looking while the scope runs.

### Auto range

**Auto** on each channel's card changes that channel's volts/div. It leaves the timebase
alone.

Sizes are in divisions of the screen's eight, from the signal's lowest to its highest
point.

- **Wider** when the signal is taller than 7.2 divisions, clips or is off screen, for two
  captures in a row.
- **Finer** when it has been lower than 2.5 divisions for 1.2 s and at least five
  captures.
- With a steady signal it is finished within 3 s.

A single spike changes nothing.

- **The best range** is the finest one at which the signal takes at most five divisions.
  It is picked when you switch **Auto** on, when a signal returns to a channel that had
  none, and after the range had to be widened. After that it holds, until the signal
  leaves the sizes above. The same signal gives the same range wherever it started.
- **Position.** It stays where you put it, and moves only as far as the signal needs to be
  on screen. It is not moved back afterwards.
- **No signal.** A swing under 30 mV at the input counts as none, and a signal counts as
  back above 40 mV. A channel that has had none for 1.2 s goes once to the finest range at which
  its noise or pickup stays on screen **where your position puts it**, and stays there:
  without a signal the position is never moved, so a signal comes back where it was.
- **Coarse ranges.** There the converter's steps are so large that noise can look like a
  small signal. Auto range then takes a closer look at a finer range or two first, leaving
  the position where it is, before it treats what it finds as a signal.
- **What is on screen counts.** At a fast timebase a capture of mains hum or another slow
  signal shows only part of its period, and if the trigger falls on the same part every
  time, that part is what is followed. A slower timebase shows all of it.
- **Near the limits** (a swing about 30 mV, or one that would be just five divisions) it
  may take an extra step, or once in a while more than 3 s.
- **Slow signals.** A signal is followed properly from about 1 Hz up. A slower one may be
  zoomed in and widened again: set its range by hand. In roll mode (500 ms/div and
  slower) auto range does nothing.
- **A slow scope.** One that hands over fewer than five captures a second by itself
  cannot be followed: **Auto** goes off by itself after a few
  captures, with a message. Time a slow timebase, a holdoff or waiting in Normal mode
  takes is not counted against it.
- **Your hand wins.** Setting volts/div or the position yourself, running auto set, or
  setting either by [remote control](../advanced/remote-control.md) switches that
  channel's **Auto** off.

### Keep on the signal

**Keep on the signal** (the dots of the Trigger card, Regular tab) moves the trigger level
half way between the signal's two levels once it is more than 20 % of the swing away from
there; for the slope trigger, both levels. It waits for two captures. It goes only by captures that themselves show both levels,
so a signal slow enough to look flat in one capture does not move it, and it leaves the
level alone while the signal is under half a division (or under 30 mV). Setting the level yourself, by hand, auto set or remote
control, switches it off. In Normal mode a capture is forced every two seconds while none
arrives.

Both rest during Single, a mask test and a Bode sweep.
