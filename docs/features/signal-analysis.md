# Signal analysis

[Manual](../README.md) › Signal analysis

Three tools that open from the tool rail or the Tools menu and look deeper into one kind of
question: [is this serial signal clean](#eye-diagram), [how steady is its
timing](#jitter), and [what is happening to the power](#power).

All work on what is on screen.

## Eye diagram

![The eye of a 100 kbit/s serial line, with bit rate, eye height and width, and jitter.](../images/eye.png)

"Eye diagram…" lays the bits of a serial signal on top of each other. In a good signal
an open "eye" appears in the middle: there is a clear moment and level at which every
bit can be read. Noise narrows the eye from top and bottom, timing variation from the
sides.

**How to use it:** show some tens of bits on the screen, with at least 6 samples to a
bit (so signals up to some megabits per second), and open the window. It collects over
every capture until the ranges, timebase, channel or rate change; "Clear" starts again.

The program finds the bit clock from the edges: the shortest time between two edges is
taken as one bit, and the whole numbers of bits between the others refine it. Switch on
"Bit rate" to give it yourself, which is needed if the shortest pulse on screen is two or
more bits long. After more than 12 bits without an edge the clock takes a new phase, so
asynchronous links such as UART work.

| Reading | Meaning |
| --- | --- |
| Bit rate | As found or given |
| Eye height | Clear room between the two levels |
| Eye width | Clear time within a bit |
| Jitter (RMS, peak to peak) | How far edges stray from the clock |
| Levels | The two signal levels |
| Q | Distance between the levels against their noise: higher is better |

## Jitter

![Jitter of a 20 kHz square wave: statistics of period, cycle to cycle and widths, and the histogram.](../images/jitter.png)

"Jitter…" times the edges of one signal over many captures, to show how steady a clock
or pulse train is.

| Measured | Meaning |
| --- | --- |
| Periods | Time from edge to edge |
| Period to period | Change from one period to the next |
| Time interval error | Each edge against a steady clock fitted to its capture |
| High and low widths | Length of the pulses and gaps |

Each has mean, RMS and peak-to-peak jitter and a histogram. Choose rising or falling
edges; "Save values…" writes all of them as CSV. The line "Frequency" is the
[frequency counter](measurements.md#frequency-counter) of the same channel, over a gate
of 1 s.

Edges are placed between samples, but for an edge faster than the sample spacing this is
only good to about a sample, and noise on a slow edge adds jitter too. **Measure a clean
source first to learn the floor**, and compare with that.

## Power

![Ripple and harmonics at 50 Hz.](../images/power.png)

"Power…" reads the capture on screen. Overloaded captures give wrong readings, and the
window warns.

### Ripple

For each channel: mean, RMS of the rest, and peak to peak. For small ripple on a high
level, use AC coupling and a finer range; the mean then reads about zero.

### Harmonics

RMS and percentage of each harmonic up to the 40th, with total harmonic distortion (THD)
and a bar chart. The **Fundamental** box says which frequency counts: **Mains** (looked
for between 45 and 65 Hz), or 50, 60 or 400 Hz from its list, or any frequency typed into
it. Show at least one period, better ten (20 ms/div for the mains).
"Save harmonics…" writes them as CSV. No limits of any standard are applied.

### Real and apparent power

Needs voltage on one channel and current on the other (that channel set to
[show Amps](acquisition.md#measuring-current)), both on, and not the alternate trigger.

| Reading | Meaning |
| --- | --- |
| Real | The power actually used (W) |
| Apparent | RMS voltage times RMS current (VA) |
| Reactive | The part that flows back and forth |
| Power factor | Real over apparent |
| Cos φ | Cosine of the angle between the two fundamentals |

The values are taken over whole periods where there is a fundamental.

> **Never connect the probes to the mains directly.** The channel grounds of the scope
> are joined, and may be joined to your computer. Use an isolated current probe or
> current transformer, and a differential probe or a low-voltage transformer.
