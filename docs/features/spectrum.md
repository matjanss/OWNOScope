# Spectrum

[Manual](../README.md) › Spectrum

The spectrum shows which **frequencies** a signal is made of. The screen shows a signal
against time; the spectrum shows the strength of each frequency in it. Use it to find
the source of noise, to judge the distortion of an amplifier, or to see the harmonics
of a switching supply.

Switch on **Spectrum (FFT)** with its icon on the tool rail or in the **Tools** menu. It
appears under the screen. FFT (fast Fourier transform) is the method that computes it.

![The spectrum of a 1 kHz square wave: the fundamental and its numbered harmonics, with the 8-bit limit line](../images/spectrum.png)

## Choose the timebase first

The spectrum is computed from the capture on screen, so the timebase sets what it can
show:

| You want | Choose |
| --- | --- |
| Higher frequencies | A faster timebase: the spectrum reaches half the sample rate |
| Finer detail, to separate close frequencies | A slower timebase: the step between frequencies is about one divided by the length of the record |

Fill the screen vertically too: the converter's own noise stays the same, so a small
signal leaves less distance above it. Frequencies above half the sample rate fold back
and show up where they do not belong.

## Controls

The levels are written inside the graph along its left edge, the frequencies along its
bottom.

The sliders button in the top left corner of the spectrum opens its settings. A click
beside them, the button again or Esc closes them. Source and window are shared with the
[spectrogram](#spectrogram).

![The spectrum's settings, opened from its corner.](../images/spectrum-settings.png)

| Setting | What it does |
| --- | --- |
| Source | What the spectrum is of: a channel, or [the math trace](#spectrum-of-the-math-trace) |
| Window | How the ends of the record are treated, see below |
| Scale | **dB** (logarithmic, to see weak and strong together) or **Linear** RMS volts or amps |
| Unit | **dBV** (against 1 V RMS), **dBm** (power into 50 Ω; voltages only) or **dBu** (against 0.775 V; voltages only) |
| Top of scale | The reference level: follows the signal, or **Fixed** |
| Span | How wide a stretch of frequencies is shown: type it, pick a usual one from the list, or turn the wheel over the spectrum |
| Starts at | Where that stretch begins; or drag the spectrum sideways |
| Finer steps in a narrow span | [Zoom FFT](#zoom-fft) |

### Windows

A record rarely holds a whole number of periods, which smears each frequency over its
neighbours. A window softens the ends to limit that, trading sharpness against leakage.

| Window | Use it for |
| --- | --- |
| Hann | General use |
| Flat top | Accurate levels; wide peaks |
| Kaiser | Anything between: a higher β leaks less and widens the peaks |
| Hamming, Blackman-Harris | Alternatives with narrower, or much lower-leaking, peaks |
| Rectangular | Bursts that start and end at zero, or signals that fit the record exactly |

## Spectrum of the math trace

While a [math trace](measurements.md#math-trace) is on, **Math** is a third source, for the spectrum
and the spectrogram alike. **CH1 − CH2** gives the spectrum of the difference between the
two probes, **CH1 + CH2** of what they have in common, and **CH1 × CH2** of instantaneous
power.

- A product, a quotient or a logic operation makes frequencies that neither channel
  holds (sums and differences, harmonics of sharp edges). They are real parts of the
  computed trace, and easy to mistake for noise.
- Where a quotient has no value (the divisor is at zero), the mean of the rest stands in.
- The quality readings are THD, SNR, SINAD and SFDR. ENOB, the share of the range and
  the 8-bit limit line belong to the converter and are left out.

## Reading the spectrum

- The **pointer** reads frequency and level.
- **Marker**: "Peak" goes to the strongest, "◀ peak" and "peak ▶" to the next peak lower
  and higher in frequency (with no marker yet, to the strongest), or click on the plot.
  **Δ** keeps this place ("R") and compares the marker ("M") with it; click **Δ** again
  to stop. **Off** takes the marker away.
- **Cursors**: two frequency cursors that you drag; they read the two frequencies and
  the differences. "Put on screen" fetches them back.
- **8-bit limit line** (named for the converter's bits: 16-bit for the sound input): a
  dashed line 45 dB below the strongest frequency on an 8-bit scope, 6 dB further for each
  bit more (an estimate from the ideal converter, not measured on a wider one). What lies
  below it may be made by the converter itself; do not trust it.
- **Noise floor line**: a dotted line at the level of a frequency that holds only noise,
  in the spectrum shown (the middle of all its levels), with that level written on it.
  Off by default. It moves with the window, the record's length and the averaging; a
  peak only a few dB above it may be noise.
- **Logarithmic frequency axis**: every decade the same width, from the first
  frequency above zero, with lines at 1, 2 and 5 of each decade. Off by default. The
  wheel and dragging work on it too, in the logarithm.
- **Wheel and drag**: the wheel over the spectrum narrows (turned away from you) and
  widens the span about the pointer, so that the frequency under it stays put, down to a
  few bins; drag the picture sideways to move through the band and pick out peaks. The span
  is kept in hertz, so it stays when the timebase changes. Zoomed in, a bar under the spectrum shows where in the whole band the view lies (in the logarithm on a logarithmic axis); drag its handle, or click beside it, to move along.
- **Phase of each frequency**: drawn below the spectrum, for the capture on screen. 0° is
  a cosine at its peak at the trigger; a sine rising there reads −90°.

### Frequency list

**Frequency list** opens a table of the separate frequencies found: frequency, level,
level against the strongest, harmonic number and phase. "A peak must rise" sets how far
a peak must stand above the dips beside it to be listed and marked. **Copy** puts the
table on the clipboard as tab-separated text.

## Over many captures

![Peak hold while the generator steps through 500 Hz to 8 kHz: each tone leaves its peak.](../images/spectrum-peakhold.png)

**Trace** chooses what is drawn:

| Trace | Shows | Use it to |
| --- | --- | --- |
| Live | The capture on screen | See changes at once |
| Average | The mean power of each frequency | Pull steady tones out of noise; measure noise |
| Peak hold | The highest seen | Catch something that appears now and then, or record a frequency sweep |
| Min hold | The lowest seen | See what is always there |

The number of captures is shown; **Reset** starts again.

### Tune, sweep and track with a generator

The popup's **Generator** rows join the spectrum to the Signal generator card:

- **Tune to marker or peak** sets the card to the marker's frequency (or the strongest peak
  without a marker) and switches it on. Click a peak to put the marker on it first.
- **Sweep this span in Bode** takes the frequencies on screen as the range of the Bode window's
  sweep and opens it. With a narrow, zoomed span this is the fine sweep around one frequency.
- **Track this span** steps the card's source across the span (the number of steps and of
  captures at each are the boxes beside it) while the trace is on Peak hold. What the thing
  under test does at each drive frequency stays on the spectrum: its response, and the
  harmonics and spurs the drive makes. The Trace stays on Peak hold afterwards; **Reset**
  clears it. The card's frequency is put back. It stops if the card is touched or switched off, the
  spectrum is closed, or no captures come. It needs the scope running and a steady, repeating
  signal on the card. It measures no gain: for that, and for phase, use the Bode window.

## Quality readings

![A 891 Hz sine from the test generator with THD, SNR and the other quality readings.](../images/spectrum-sine.png)

Switch on **Quality: THD, SNR, SINAD, SFDR, ENOB** to judge the strongest tone in the capture
on screen. Where its box hides something, drag it elsewhere, like the other
[boxes of text](display.md#moving-the-boxes-of-text); a double click on it puts it back.

| Reading | Meaning |
| --- | --- |
| THD | Total harmonic distortion: the harmonics against the tone |
| SNR | Tone against noise, harmonics left out |
| SINAD | Tone against noise and distortion together |
| SFDR | Tone against the strongest other frequency |
| ENOB | Effective number of bits that SINAD amounts to |

The program also states what an ideal converter of the source's depth (8 bits on the
VDS1022, 16 on the sound input) would give at that signal size. The analysis itself
stops at about 90 dB (the window's leakage): a perfect 16-bit sine reads some 14.5 ENOB.
**Compare with that**: values close to it show the scope's limit, not your circuit's.
Show several periods and fill the screen; the program says when the signal is too small
or has too few periods to judge.

## Channel power

Switch on **Channel power and bandwidth** to measure how much power lies in a band, as for a
radio or audio channel. Give the **Centre** and **Width** of the channel and the
**Spacing** to its neighbours ("Centre on the marker or peak" helps). It shows:

- the power in the channel;
- the channels one spacing below and above, in dB against it (dBc);
- the **occupied bandwidth**: the stretch that holds 99 % (or another part) of the power
  between the edges of the view, with half the rest on either side and 0 Hz left out.

For noise-like signals set the trace to Average. The rectangular window leaks too much
for the bandwidth to mean anything.

## Zoom FFT

![A narrow span drawn in finer steps with the zoom FFT.](../images/spectrum-zoom.png)

With a narrow span, **Finer steps in a narrow span** (on by default) computes the span
itself at every pixel (a chirp-Z transform), so a peak's frequency and level read
between the steps of the whole transform. It does **not** separate frequencies better:
that takes a longer record, which means a slower timebase. Held spectra (average, peak
and min hold) are drawn as before.

## Spectrogram

![The spectrogram while a sine steps from 500 Hz to 1, 2, 4 and 8 kHz and back to 2 kHz; time runs upwards.](../images/spectrogram.png)

"Spectrogram…" draws spectra over time as colours: frequency across, time downwards
("Flat"), or as a [surface in three dimensions](#in-three-dimensions) ("3D").
Use it to see how a signal's frequencies change: a drifting oscillator, a motor spinning
up, a burst.

Above the picture are **Flat** or **3D**, the channel (or math) it is of, **Window**
(the window function of the transform), **Colours over** (the range of levels the
colours cover) and, in 3D, **Height** (of the surface). The channel and the window
function are the spectrogram's own, apart from the [spectrum view](#controls)'s.
Everything else is under the settings icon in the picture's top left corner:

| Setting | What it does |
| --- | --- |
| Rows | **Over captures** or **Within the capture** ([below](#what-a-row-is)) |
| Segment | Within the capture: how long each row's stretch is |
| Span, Starts at | The frequencies across the picture, separately from the spectrum view; dragging the picture sideways moves it, and the wheel over it narrows or widens it |
| Clear, Save values… | Start again; write every row as CSV |
| Colours | Fire (dark blue through red to light yellow), Viridis, Rainbow, Green, Grey |
| Frequencies | Linear, or logarithmic over at most three decades |

Point at the picture to read frequency, level and time.

### What a row is

| Rows | A row is | Notes |
| --- | --- | --- |
| Over captures | One capture, the newest at the bottom, up to 400 | A change of ranges, timebase, channel or window starts again. Time between captures is not to scale |
| Within the capture | A stretch of the capture on screen (128 to 2048 samples, overlapping by three quarters) | Shows changes within one record. Longer stretches give finer frequencies and coarser times |

### In three dimensions

![The spectrogram as a surface while the demo tone steps in frequency: frequency across, time in depth with the newest in front, level upwards.](../images/spectrogram-3d.png)

"3D" draws the same spectra as a surface: frequency across, time in depth, level upwards
and also shown by colour, with a scale beside it. Over captures the newest is at the
front. Within the capture, its end is.

| To | Do this |
| --- | --- |
| Turn the view, or look from higher or lower | Drag |
| Move it | Shift-drag, or drag with the right or middle button |
| Zoom in on what is under the pointer | Turn the wheel, or pinch |
| Go back to the usual view | Double click |
| Read frequency, level and time | Point at the surface: lines along both axes show the place |
| Keep that cursor | Click; click again to let it go. It keeps its frequency and how many captures back it is |

The settings icon also has:

| Setting | Meaning |
| --- | --- |
| Draw as | Surface; Mesh (the surface with lines along both axes); Lines (one line per spectrum, the nearer hiding those behind) |
| Reset view | The usual angle, size and height |

The surface has 220 places across: where the span holds more frequency steps than that,
each place shows the strongest of its steps. It is worked out on the processor, so it
needs no graphics features beyond what the rest of the window uses.

---

Unfamiliar word? See the [glossary](../glossary.md).
