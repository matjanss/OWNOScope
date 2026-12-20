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

![How an eye is made: the trace cut into bits at the clock ticks, the pieces laid on top of each other, and what the eye's height, width and the jitter are.](../images/eye-folding.svg)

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
or pulse train is. The window has two tabs: **Timing** (how much the times vary) and
[**Breakdown**](#what-the-jitter-is-made-of) (what kind of jitter it is).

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

### What the jitter is made of

![The breakdown of a 250 kHz clock whose edges swing back and forth 40 000 times a second: the tone is named and its size given.](../images/jitter-breakdown.png)

The "Breakdown" tab takes the **time error** of every edge (how early or late it is
against a steady clock) and looks for causes in it.

![The four parts the Breakdown tab looks for, each shown as the time error of edge after edge: a tone, duty-cycle distortion, data-dependent jitter and the random rest.](../images/jitter-parts.svg)

First say what the signal is:

- **Clock** — a clock or pulse train. "Intended duty" is how much of each period the
  signal should be high: 50 % for a square wave, or type your PWM's value (or pick one).
- **Data** — a serial signal. "Bit rate" is found from the edges, or type or pick it.

| Part | What it is | Often caused by |
| --- | --- | --- |
| Tone | The edges swing early and late at a steady rate | Interference, for example from a switching power supply |
| Duty-cycle distortion | High pulses are longer or shorter than they should be | Unequal rise and fall, a threshold off the middle |
| Data-dependent | An edge's place depends on how many equal bits came before it (data only) | Too little bandwidth, reflections |
| Rest | Everything else | Noise: random jitter, and anything the tests above do not catch |

The line at the top says which part is the largest, in words. Below it, "Total" is the
spread of all time errors from the earliest to the latest edge, "Rest" an RMS value, and
the parts are given from end to end. **These do not add up**: an RMS value and
end-to-end values are different measures, and the total grows with the number of edges
when there is random jitter.

Four charts show the same errors: a **histogram** with a line for what the parts found
would give (if the bars and the line differ, something is not accounted for), each edge
of the newest capture **over time**, the **spectrum** of the errors, and rising against
falling edges (**by edge**, with a table by run length for data). "Save values…" writes
every edge's time error as CSV.

#### What is claimed, and what is not

A part is only named when it stands clearly above the scatter it was measured in and
above what sampling alone can fake. Otherwise it reads "none found", which means *not
detected here*, not *not there*.

| The window says | Meaning |
| --- | --- |
| Collecting | Not yet 8 captures and 1000 edges |
| Cannot tell | Nothing found, but too few edges in a capture to look for tones, or (data) too few run lengths to compare. Show more edges |
| Little jitter | All of it is at or near the sample spacing's limit |
| Not explained | The histogram's shape does not fit the parts found. A tone that is not a smooth swing can do this |
| may be sampling: not counted | A small tone at a rate where the sampling itself makes one |

Keep these limits in mind:

- **Show many edges.** Tones need at least 16 edges in a capture. The line "looked from …
  to …" gives the range of rates searched; a longer time base reaches slower tones.
- **Slow jitter is invisible.** The steady clock is fitted to each capture, so anything
  slower than about three swings per capture is taken for the clock.
- **Sample often enough.** When the edges are faster than the sample spacing, the window
  warns: part of the "Rest" is then only where the samples happened to fall.
- **The scope's own noise is in the figures.** Measure a clean source first.
- **A repeating pattern caught at the same place each time** shows its fixed
  irregularities as tones, because they come back in every capture.
- **Duty-cycle distortion depends on the threshold**, which is the middle between the
  signal's two levels. A probe that is not compensated moves it.

There is no "total jitter at a bit error rate" and no bathtub curve: extrapolating that
far from the edges this scope collects would give exact-looking numbers without ground.
For the same reason the parts are measured directly, not by the "dual-Dirac" fit to the
histogram's tails that larger instruments use.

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

---

Unfamiliar word? See the [glossary](../glossary.md).
