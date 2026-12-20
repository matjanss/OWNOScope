# Bode plot

[Manual](../README.md) › Bode plot

A Bode plot shows what a circuit does to signals of different frequencies: its **gain**
(output size against input size, in dB) and its **phase** (how far the output is shifted
in time, in degrees). Use it to check a filter's cut-off, an amplifier's bandwidth or
the stability of a feedback loop.

## Connections

Connect **CH1 to the input** of the thing under test (together with the signal source)
and **CH2 to its output**. Use equal probes. Both channels must be on. Then open
"Bode plot…" in the tool rail or the Tools menu.

![Connections for a Bode plot: CH1 at the input of the device, CH2 at its output.](../images/bode-wiring.svg)

On a scope with four channels any two can be used: choose them as **Input** and **Output**
in the plot's settings. This page says CH1 and CH2, the usual choice.

## Settings

The source (**From captures**, **Sweep** or **By hand**) and the Sweep, Stop, Clear and
Reset buttons are above the graphs. Everything about how the points are made (points per
decade, least coherence, the generator and where it is, the frequency range, the wave and
the levels) is under the settings icon in the gain chart's top left corner; during a
sweep it is greyed out.

## Three ways to get the points

| Way | You need | Good for |
| --- | --- | --- |
| [From captures](#from-captures) | Any source with many frequencies at once | A quick look, any signal source |
| [Sweep](#sweep) | A generator the program can control | The most complete and hands-off |
| [By hand](#by-hand) | Any generator you can set | Generators the program cannot control |

### From captures

Put a signal with many frequencies on CH1: noise, a chirp or a square wave. Set the
scope so that CH1 fills a good part of its range. The response is collected over all
captures (only between the cursors, if "Measure between them" is on) until the ranges or
timebase change or you press Reset.

- A square wave gives its odd harmonics only.
- **Coherence** says how much of CH2 follows from CH1 (1 means all of it). Points below
  "Least coherence" are hidden. It needs at least two captures. Noise from the same
  source on both channels cannot be told apart from signal.
- Between points that lie far apart, the phase is drawn the shortest way round, so with
  long delays and few points it can be off by whole turns.

### Sweep

The program sets the generator to one frequency after another between **From** and
**to**, with the chosen **Points per decade**. For each it chooses timebase and ranges,
averages four captures, and puts your settings back at the end. Both channels are set to
AC coupling. Touching a control stops the sweep.

A frequency that cannot be measured is left out, and the end note says why: also when
the ranges do not settle, as with an unrelated signal on CH2. If CH2 shows no more than
noise and crosstalk at **every** frequency, the sweep ends with "no signal on CH2" and
no plot. A stopband beside a passband is plotted as usual.

To try a sweep without anything to test, wire the test generator's two outputs to CH1
and CH2 and turn on **Self-test on both outputs**: it should read 0 dB and 0°.

- **Square** measures the fundamental of a square wave: any frequency, exactly. The test
  generator gives 3.3 V.
- **Sine** uses the generator's own sine. The test generator makes it with its
  converter up to 50 kHz, above that with its coarse cosine generator up to 100 kHz.

### By hand

Set any generator yourself. Once five captures in a row agree, the reading becomes a
point; measuring a frequency again replaces its point. At least 2.5 periods must be on
screen (five or more are better).

## Reading the result

![A Bode plot made from captures: a square wave on both channels, with the software low-pass at 3 kHz on CH2. The filter is zero-phase, so the phase stays flat.](../images/bode.png)

Phase is negative where CH2 lags. Under the plot the program states the margins of an
open loop, where the points allow:

- **Phase margin**: the phase left to −180° where the gain falls through 0 dB;
- **Gain margin**: the gain left to 0 dB where the phase passes −180°.

"Copy" and "Save CSV…" take the points elsewhere. Probes at ×1 on both channels limit
what can be trusted above a few MHz.

## Sweep generators

| Generator | **Where** (typed, or picked with the arrow) | Frequencies | Level |
| --- | --- | --- | --- |
| [Test generator (ESP32)](../advanced/test-generator.md) | Serial port; found by itself on Linux | 5 Hz to 10 MHz square, up to 100 kHz sine | Sine only: peak to peak; above 50 kHz halved in up to three steps |
| Siglent SDG | Network address (port 5025), or on Linux `/dev/usbtmc0` | 5 Hz to 10 MHz | Peak to peak volts |
| JDS6600 | Serial port, 115200 baud | 5 Hz to 10 MHz | Peak to peak volts |
| Sound output | **Device** and **Sample rate** ([more](generator.md#the-sound-output)) | 20 Hz to five twelfths of the rate, square or sine | Percent of full scale |

A sweep and the [signal generator card](generator.md) take turns on one generator:
starting a sweep switches the card's output off, and the other way round.

**Only the test generator has been tried.** The Siglent and JDS6600 commands follow the
published descriptions of their protocols; the sound output was tried only into a device
that discards it. Channel 1 of the generator drives the input; the program switches it
off when the sweep ends.

**Sound output** is for audio circuits: connect the headphone or line output (both sides
alike) to the input and to CH1. The device and its sample rate are chosen in the
plot's settings. The system volume applies on
top. Before a sweep, unplug the speakers and check what your circuit, and your ears, can
take.

### Options

- **Levels by frequency**: "Another from…" sets a different level from some frequency up,
  for a circuit whose gain would overload at some frequencies or bury the output in noise
  at others. The gain shown does not depend on it.
- **Capture on its sync**: wire the generator's sync output (3.3 or 5 V logic, nothing
  higher) to the multi port. The sweep then takes only captures the sync started. Not
  tried with a sync signal; with nothing wired the sweep gives up and says so.

## Probe and cable correction

A measured curve can be **taken out** of a channel, so that the readings show the signal
as it was before a probe, cable or adapter changed it.

1. Measure a Bode plot with CH1 on the signal itself and CH2 behind the probe or cable,
   over the frequencies that matter.
2. Press "Correct CH2 by this" (or CH1) for the channel the probe or cable will be used
   on. Or save the CSV, and later "Load…" it next to **Correction**, behind the dots of the channel card.
3. "Off" forgets it.

- The gain at the lowest frequency measured counts as right: setting the probe ratio is
  still up to you.
- Below the lowest point the correction fades to nothing at 0 Hz; above the highest it
  stays as at that point, which says little about frequencies never measured.
- No frequency is raised or lowered by more than 30 dB. Raising raises the noise too.
- Captures are corrected as they arrive, so readings, spectrum, decoding, saved files,
  and `--capture` with a setup file see the corrected signal. The first and last samples
  of a record are less exact. Opened files are left as they are.
- Remove the correction before measuring a new curve.

---

Unfamiliar word? See the [glossary](../glossary.md).
