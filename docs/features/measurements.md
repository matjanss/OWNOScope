# Measurements and math

[Manual](../README.md) › Measurements and math

## Readings

![Readings with statistics: mean, minimum, maximum and deviation of each reading, and the phase between the channels.](../images/readings.png)

The table under the screen shows values computed from each capture, a row per channel
and one for the math trace. The sliders button at the table's top left opens the settings of the
measurements: the chips under **Show** pick which are shown; "Standard set" returns to the usual ones. With many readings in a narrow window the
table scrolls sideways. "Gated" under the table means that only the stretch between the cursors is read.

Readings are made from **the part of the capture on screen** (or between the cursors,
see below).

| Reading | Meaning |
| --- | --- |
| Frequency, Period | From the rising edges through the middle of the signal, averaged over the screen; only where the signal [repeats steadily](#when-there-is-no-frequency) |
| Vpp | Highest minus lowest value (peak to peak) |
| Max, Min | The extremes |
| Mean | Average value: the DC part |
| RMS | Root mean square, including the DC part: the value that heats a resistor |
| Top, Base | The flat high and low levels of a pulse; for shapes without flat parts, the extremes |
| Amplitude | Top minus base |
| +Duty, −Duty | Share of a period spent high, or low |
| +Width, −Width | Length of the high and low parts |
| Rise, Fall | Time from 10 % to 90 % of the amplitude, and back, for the first whole edge |
| Overshoot, Preshoot | How far the signal goes above the top, or below the base, as a share of the amplitude |
| Phase 1→2 | How far CH2 lags CH1, −180° to 180°; both need the same frequency (shown on the CH2 row) |
| Crest factor | Largest excursion from zero divided by the RMS value: 1.41 for a sine |
| Power factor | Real over apparent power, with one channel in volts and the other in [amps](acquisition.md#measuring-current); over whole periods of the voltage, on the CH2 row |

### Getting good readings

- **Fill the screen vertically.** A signal needs a swing of at least about a third of a
  division (two thirds with peak detect) before it gets a frequency, duty cycle or edge
  times.
- **Show the right number of periods.** Frequency and period need at least two rising
  edges on screen; a few periods give good values. With hundreds, edge times become
  coarse, because the samples are far apart compared with an edge. With less than a
  period on screen, the frequency is the one the scope counts itself.
- **Rise and fall times** need a timebase fast enough that the edge spans several
  samples.
- **Watch for OVERLOAD.** A clipped signal gives wrong readings.
- For a frequency with more digits, use the
  [frequency counter](#frequency-counter).

### When there is no frequency

With three or more rising edges on screen, the longest time from one to the next must
not exceed 1.3 times the shortest (a sample more is allowed). Otherwise there is no
frequency or period, and so no duty cycle, phase or power factor either: noise, two
tones of similar size, bursts and serial data have no one period, and an average of
their gaps would only look like one. A single glitch or a missing pulse in a square
wave does the same. The +Width and −Width readings stay.

[Auto set](acquisition.md#auto-set) still picks a timebase for such signals, from the average
time between edges.

## Statistics

Switch on **Statistics** in the measurements settings (the sliders button) to collect the mean, minimum, maximum and standard deviation (σ) of
every reading over the triggered captures. This shows how much a value varies, which a
single capture cannot. **Reset** (on the delay line) clears all statistics. Overloaded captures and a moving
roll-mode trace are not counted.

## Trend

![The trend of CH1's frequency while the generator is stepped between 1.1 and 1.3 kHz.](../images/trend.png)

**Trend** (in the tool rail or the Tools menu) draws one reading (or the delay) against time, with a histogram of how often
each value came. Use it to see drift, steps and outliers: for instance whether a supply
voltage sags now and then. Point at the chart to read single values. "Save values…" and
"Save histogram…" write CSV files. The most recent 10 000 values are kept. For a
channel's reading the line "Frequency" gives the frequency counter of that channel, over
a gate of 1 s.

For recording over hours, use the [logger](recording.md#slow-logger).

## Cursors

![Time cursors: the distance and its reciprocal frequency are written at the bottom.](../images/cursors.png)

Cursors are two lines you place yourself. Choose them in **Math & cursors** (the **ƒ**
button in the screen's top left corner), or cycle with the C key.

- **Time** cursors are vertical: they read two times, the difference between them and
  its inverse (the frequency of one period that long).
- **Level** cursors are horizontal: two levels and their difference, for CH1, CH2 or the
  math trace.

Drag the lines (also in the [zoom window](display.md#zoom)), or move them with Ctrl (⌘) and the arrow keys (first cursor) or Alt and
the arrows (second); Shift with Ctrl goes ten times as far. "Put cursors on screen"
fetches them back when they are out of view.

With time cursors, two more options appear:

- **Repeat across the screen** draws numbered lines at the cursors' distance. Set the
  cursors around one bit of a serial signal and count the bits.
- **Measure between them** limits readings, statistics, delay and spectrum to that
  stretch of the signal; the rest of the screen is dimmed. Use it to measure one pulse,
  or to leave out a part that disturbs a reading.

The same cursors mark the stretch for [editing a capture](files.md#editing-a-capture).

## Delay measurement

Measures the time from an edge on one channel to the next edge on the other (or the
same) channel, both taken half way up the signal: the delay through a gate or filter,
the time between a command and its answer.

The **Delay measurement** switch in the measurements settings turns it on and off. Off, there is no delay line and no marks on the screen, and
nothing is added to its statistics, unless the Trend window charts the delay.

With it on, choose in the measurements settings **From** (channel, rising or falling) and **To
next** (channel, rising or falling). The edge nearest the trigger point is the starting
one. The result appears on a line under the table: the latest delay, its recent course, and
the mean, σ, number of captures, minimum and maximum, as many as fit (point at one to see
all). "Trend" there shows a chart and histogram. Trigger on the starting edge for a
steady result.

## Frequency counter

![The frequency counter on a 12.5 kHz square wave.](../images/counter.png)

"Counter…" opens a counter that reads much finer than the table. It fits a straight
line through the times of all rising and falling edges of a capture, and takes the mean
over the captures of the **gate** time (0.1 to 100 s).

All channels are counted at the same time, each with its own reading; the switch beside a
channel's name leaves it out. The gate and "Reset" count for all of them.

- More periods on screen and a longer gate give more digits.
- "±" is the scatter of what was measured. The accuracy is that of the scope's clock
  (a few tens of parts in a million against the test generator's).
- The edges must be evenly spaced, and the signal slower than half the sample rate.
- It does not work in roll mode.

## Math trace

![CH1 minus CH2 as a math trace (pink).](../images/math.png)

A third trace computed from the channels. Choose it under **Math & cursors** (**ƒ**) →
**Math trace**: A + B, A − B, A × B, A ÷ B, inverted A or B, or a formula. **Channel A** and
**Channel B** below it choose which channels those are (CH1 and CH2 unless changed).
It has its own readings, statistics and level cursors.

Typical uses:

- **CH1 − CH2**: the voltage between two points, neither of them ground. Use equal probes
  and the same range on both.
- **CH1 × CH2**: power, with voltage on one channel and current on the other.

### Formulas

Choose "Formula". Type an expression into the **Formula** box and press Enter, or start
from one in the list behind its arrow.

| | |
| --- | --- |
| Values | `ch1` to `ch4` (in volts or amps), `t` (seconds from the trigger), `pi`, numbers such as `2.5`, `1e-3`, `10k`, `4u` |
| Arithmetic | `+ - * / ^`, brackets; `×` and `÷` work too |
| Functions | `abs`, `sqrt`, `exp`, `ln`, `log10`, `min(a, b)`, `max(a, b)`, `mean(x)` (of the whole record) |
| Calculus | `diff(x)` per second, `int(x)` from the first sample of the record, `smooth(x, samples)` |
| Logic | `x > y`, `x < y`, `and` (`&`), `or` (`\|`), `xor`, `not`; results are 0 and 1 |

Examples:

| Formula | Gives |
| --- | --- |
| `ch1 * 100 - 2.5` | A sensor's output turned into its own quantity: factor and offset. The channel itself stays as it is |
| `diff(smooth(ch1, 9))` | The slope. A derivative of 8-bit samples is noisy, so smooth first |
| `int(ch1 - mean(ch1))` | An integral that does not drift when the record does not hold whole periods |
| `int(ch1 * ch2)` | Energy, from voltage and current |
| `ch1 and ch2` | When both logic signals are high |

- `and`, `or`, `xor`, `not` and `logic(x)` turn a signal into levels with a threshold
  half way up its swing; `logic(x, 1.4)` sets it. A line that hardly changes is compared
  with 1.5.
- The unit follows from the operations (`ch1 * ch2` of volts and amps is W, `diff` V/s,
  `int` Vs) and is left out where there is none to give.
- The scale fits the values unless you switch on **Fixed** and set it. Division by zero leaves
  a gap.
