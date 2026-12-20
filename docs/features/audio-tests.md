# Audio tests

[Manual](../README.md) › Audio tests

The **Audio tests** window (Tools menu or the tool rail) holds one tab for each test of
audio equipment. All tabs use the same window, so only one test drives a generator at a
time. The tabs are **Impedance**, **Sweep** and **Multitone**.

## The input

At the top of the window, **Input** says what the tests record with: the **Scope**, or the
**Sound card** (the computer's sound input). A sound card's converter has 16 bits or more
against the scope's 8, and is the better one at the low frequencies audio is about. Choosing
it makes the sound input the program's source (it is the same as **Sound input** in
Settings; the program shows it while a test runs) and shows **Device** and **Sample rate**
for it. Left is CH1 and right CH2. A sample at full scale reads as 1 V, so levels are
fractions of full scale and 0 dBFS is 1 V: feed it a line level, never a loudspeaker's
output. Choosing **Scope** goes back to the source the program had.

The tests record every sample at the card's own rate: they pick its own timebase. The
sound output and the input may be one card or two; if the output is wired into the input
the test measures the card, not the equipment.

## Impedance

The Impedance tab measures how a loudspeaker driver (or any coil, filter or other two-wire
device) resists an alternating current at each frequency, and from the curve of a driver
it works out its **Thiele-Small parameters**: Re, Fs, Qms, Qes, Qts and, with a second
measurement, Vas.

![The Impedance tab after a free-air sweep and a sweep in a box: the impedance rises to a peak at the driver's resonance and the phase turns through zero there. The picture was made from a simulated driver, not from a measurement.](../images/audio-impedance.png)

*The picture was made from a simulated driver with Re 6.4 Ω, Fs 45 Hz, Qms 4, Qes 0.5 and
Vas 60 l; the program found 6.40 Ω, 45.1 Hz, 4.00, 0.50 and, from the box, 58.8 l.*

### How it measures

The scope cannot read a current, so the device is put **in series with a resistor** of
known size, the **reference resistor** R ref, and a source drives the pair. Two channels
measure two voltages:

- **CH1** the voltage across the resistor and the device together (point A);
- **CH2** the voltage across the device alone (point B).

The current through both is the difference of the two, divided by R ref, so the
impedance of the device is R ref · CH2 / (CH1 − CH2), as a complex number: its size
(in ohms) and phase come from the same two-channel reading the
[Bode plot](bode.md) makes. The program sweeps the source through the frequencies
between **From** and **To** and plots both.

### What you need

- The scope with two probes, **both at ×1** (set the same on both channels).
- A **reference resistor** of about **10 Ω** for a loudspeaker driver, 1 W or more (it
  carries the same current as the driver). For another device, one near its impedance
  at the frequencies of interest: the measurement is the most precise where the device
  and the resistor are alike.
- A **signal source**: the sound output of the computer, a Siglent SDG, a JDS6600 or the
  test generator ([choices as for a Bode sweep](bode.md#sweep-generators)).
- **A power amplifier for a loudspeaker.** A driver of 4 to 8 Ω takes far more current
  than any of those sources can give; **never connect a driver straight to the test
  generator's pin** (a pin gives some tens of milliamperes at most and can be damaged).
  A small audio amplifier, or a headphone amplifier for a small driver, between the
  source and the resistor does it. Without a driver, a resistor of a few hundred ohms or
  more as the device can be driven from the test generator (see
  [Check the setup with a resistor](#check-the-setup-with-a-resistor)).

### Connections

![Wiring: the signal source drives an amplifier, whose output goes through the reference resistor R ref to the device and back to the common ground. CH1's probe tip is at the junction of the amplifier and the resistor (A), CH2's at the junction of the resistor and the device (B). Both probe grounds go to the common ground.](../images/impedance-wiring.svg)

1. Connect the **amplifier's output** to one end of **R ref** (point A).
2. Connect the other end of R ref (point B) to **one terminal of the driver**.
3. Connect the **other terminal of the driver** to the amplifier's **ground**
   (the common ground in the drawing).
4. Put the **CH1 probe's tip on A** and the **CH2 probe's tip on B**.
5. Clip **both probe grounds to the common ground**. The two grounds of the scope are
   joined inside it, so both must go to the same point: the amplifier's ground, at
   the bottom end of the driver.

Cautions:

- The amplifier must have a **ground it shares with its output**: an amplifier that
  drives the speaker between two live terminals (a "bridged" or BTL output, found in
  many car and class-D amplifiers) has no such ground, and the probe grounds would
  short one of its outputs. Use one with a single-ended output, or ask the amplifier's
  data sheet.
- Set the **volume low** to begin with: a driver sweeping through its resonance can be
  loud, and a sweep that starts at 10 Hz moves the cone a long way at a high level.
  A few hundred millivolts across the driver is enough; the program sets the scope's
  ranges for itself.
- **Hold the driver still** in free air, face up on a soft cloth (or hang it), clear of
  walls and anything that rattles, and keep the leads from moving.
- Keep the computer's sound output **at a fixed system volume** during the measurement
  (the program does not change it).

### Check the setup with a resistor

Before the first measurement with a driver, put an ordinary **resistor of about 10 Ω in
place of the driver** and sweep it. The impedance curve must come out flat at the
resistor's value (within a few percent) and the phase near 0°. If it does not:

| You see | Probably |
| --- | --- |
| A curve at half or twice the value | the probes are swapped, or R ref differs from what is typed in **Resistor** |
| A flat line at the wrong size | the typed **Resistor** is not the one in the circuit |
| Noise and no curve | both probes on the same point, a probe ground not connected, or too low a level |
| The impedance rises steadily with frequency | the lead and amplifier add inductance: keep leads short and twisted |

With the **test generator** and no amplifier use a resistor of at least 100 Ω as the
device, and type about 100 Ω into **Resistor** too.

### Measuring a driver, step by step

1. Wire it as above, with the driver in free air.
2. Open **Audio tests** and the **Impedance** tab. Under **Setup**, set:
   - **Source side** to the channel at A and **Device** to the channel at B (CH1 and CH2
     in the picture);
   - **Resistor** to the value of R ref (use a meter for it);
   - **Generator**: the program's one generator ([generator.md](generator.md#choosing-the-source));
     the arrow opens its list, with the device for the sound output;
   - **From** a few times lower than the driver's resonance (10 to 20 Hz for a
     woofer; the sound output cannot go below about 20 Hz) and **To** at about 2 kHz;
   - **Level**: low to begin with; raise it if the curve is noisy.
3. Press **▶ Free air**. The sweep runs from low to high, the curve builds up on both
   charts and the progress bar shows how far it is. It ends by itself; **■ Stop sweep**
   ends it earlier. Touching a scope control also stops it.
4. When it has ended, the results show **Re, Fs, Zmax, Qms, Qes and Qts**. The curve should
   rise to one clear peak (the resonance, Fs) and fall away on both sides.

Hover a point in a chart to read its frequency and value. "Save CSV…" saves the curve
(frequency, size, phase, resistance and reactance), "Copy" puts the same on the clipboard.

### What the results mean

| Result | Means |
| --- | --- |
| **Re** | The voice coil's resistance (DC), read from the lowest resistance the curve shows |
| **Fs** | The resonance: the frequency of the impedance peak |
| **Zmax** | The impedance at the peak |
| **Qms**, **Qes**, **Qts** | The driver's damping: mechanical, electrical and the two together |
| **Vas** | The volume of air that is as stiff as the driver's suspension (needs the second measurement) |
| **Mms** | The moving mass, when Vas is measured with an added mass |

Qms and Qes come from the width of the peak, measured where the impedance has fallen to
Re times the square root of Zmax / Re, so the curve must reach well on both sides of the
peak. The program shows "—" for a result it cannot work out. The voice coil's inductance is not fitted: it affects the curve above the
resonance, not the figures.

### Vas: the second measurement

Vas needs the driver's suspension to be changed by a known amount. Choose **Second
measurement**:

- **In a box**: mount the driver in a **sealed** box of known inner volume (type it in
  **Box volume**, in litres), with the baffle sealed so no air leaks. Press **▶ Loaded**
  and sweep again. Vas follows from how far the box raises the resonance.
- **Added mass**: fix a known mass (modelling clay, coins) evenly round the middle of the
  cone, type its weight in **Added mass** (grams) and the cone's effective diameter in
  **Cone diameter** (centimetres, from the middle of the surround on one side to the
  middle on the other). Press **▶ Loaded** and sweep again. The program gives Vas and
  the moving mass **Mms**.

**▶ Loaded** is available once a free-air sweep has given its parameters. When both
curves exist, **Free air** and **Loaded** above the charts switch which one is shown.
**Clear** removes both. Changing the **Resistor** value re-reads the curves taken.

### Limits

- The result is only as good as the numbers typed in: the resistor, the box volume, the
  added mass and the cone diameter.
- It does not measure Xmax, BL or Cms directly, and it assumes the driver is a simple
  mass on a spring (a woofer or a full-range driver; not a horn or a passive radiator).
- A sweep through the resonance at a higher level makes the driver non-linear: the peak
  gets lower and wider. Use the lowest level that gives a clean curve.
- Another sweep (a Bode plot) cannot run at the same time; starting one ends the other.
- **Not yet tried with a real driver**: the program has been checked on simulated curves
  of known drivers, and the picture above is simulated. See the table in
  [About](../about.md).

## Sweep

The Sweep tab plays an **exponential sine sweep** once and records it, and from the
recording works out what a system does to a signal: its **frequency response**, its
**harmonic distortion order by order** and its **impulse response**. It is the way
audio measurements are made when one pass should show everything (Farina's method).

![The Sweep tab after a sweep of a simulated amplifier (a high-pass at 60 Hz, a roll-off from 12 kHz, 0.3 % second harmonic): the response view. The picture was made from a simulation, not a measurement.](../images/audio-sweep.png)

### How it measures

The sweep is a tone that climbs from **From** to **To** so that each octave takes the same
time. The **sound output** of this computer plays it, once, through whatever is to be
tested (an amplifier, a filter, a loudspeaker with a microphone amplifier); the scope
records **every sample** of one channel without gaps, the same way as the
[recorder](recording.md#recording-every-sample) does, at the highest rate it can hand out so (100 kS/s on the
VDS1022). The recording is then convolved with the sweep's inverse filter. A system that
does nothing gives a single sharp pulse; the system's own response follows the pulse, and
the harmonics the system makes come out **ahead** of it: the k-th harmonic arrives
L ln k seconds early, where L is the duration over the number of natural octaves
(ln(To / From)). Each order is therefore found in a window of its own, and its level is
read against the fundamental it comes from.

### Using it

1. Connect the sound output's left channel to the system under test and the system's
   output to the scope. Take the output of the system, not the sound card: the sweep
   measures what is between the two. A system whose input is the sound card's own
   output, wired straight to the scope, reads the sound card.
2. Choose the input channel (**Input**) and set its **voltage range** in the settings
   panel first: the Sweep keeps the range the channel has, and takes AC coupling. The
   scope's other channels are switched off while it records.
3. Check that **Generator** is the sound output (the tab says so and offers a button if not; the
   arrow opens its device and sample rate) and set **Level**. The level is a share of the
   loudest the program plays; the system's volume comes on top.
4. **From**, **To** and **Duration**: sweep from one octave under to one octave over the
   band of interest, because the response is less reliable within an octave of the ends.
   A longer sweep rises further above the noise: 5 to 10 seconds is usual (the most is
   10). **To** is at most 0.45 of the sound output's sample rate.
5. **▶ Sweep**. The scope is set up, the sound output is armed with the sweep, the
   recording starts and the sweep is fired. After the sweep and a second of silence,
   the recording is read (a few seconds) and the charts appear. **■ Stop** ends it at any
   time; the scope's settings are put back at the end.

The recording goes through a file in the computer's temporary folder, which is removed
as soon as it has been read. Touching a setting of the scope while it records stops the
sweep.

### The results

- **Response** shows the level in dB against frequency, 0 dB being a system that passes
  the signal on unchanged. It is the sound output's signal at the scope's input that is
  compared, so the sound output's own response and the system's are in it together.
- **Distortion** shows, for each harmonic from the second to the **Highest harmonic**,
  its level in dB **against the fundamental that makes it** (at the fundamental's
  frequency, so the second harmonic at 1 kHz is the 2 kHz tone a 1 kHz tone makes), and
  the sum of them all as **THD**. A harmonic is shown only where it is within the swept
  band and clear of the lowest end: sweep higher to see harmonics of the upper
  frequencies.
- **Impulse response** is the system's response to a single pulse, gated to the length
  set under **Impulse response**. A shorter gate leaves out what comes late (the
  reflections of a room when a microphone is used) and gives a coarser response.

**Save CSV…** writes the frequency, the response, each harmonic and THD. The line under
the buttons says how long the signal took to come through and the response and THD at
1 kHz.

### Limits

- Never tried on the scope. The sweep, the deconvolution and the harmonic windows are
  checked by automated tests on simulated systems (a gain, a filter, and systems that
  add known second and third harmonics); the sound output's playing of the sweep sample
  for sample is also tested. **No sweep has been recorded on the scope.**
- The sound output's own response, its noise and its limits (about 20 Hz to 20 kHz at
  48,000 samples a second) are in the measurement. The VDS1022's input is 8 bits: the
  distortion it can show stops at about -50 dB (a 16-bit input, the sound card, shows far
  more, to about -90 dB where the spectrum's window leaks); a system that distorts less reads as the
  scope's own floor.
- The record holds at most the sweep's length plus the gate and some seconds, and the
  recording is kept in memory while it is read: a 10 second sweep takes a few hundred
  megabytes for a moment.
- DC in the output of the system (it is AC coupled on the scope) is taken out, but a
  system whose distortion shifts its DC level makes a small click-like smear of the
  response at the start and the end of the sweep.
- Another sweep (a Bode plot) cannot run at the same time; starting one ends the other.
- Remote control: [`:GENerator:ESS:RUN`](../advanced/remote-control.md) and the MCP tool
  `generator_sine_sweep`.

## Multitone

The Multitone tab plays a **distortion test signal** once and records it, the same way
the Sweep does (the sound output plays, the scope records every sample of one channel,
the recording is read after). Choose the **Test**:

- **SMPTE IMD**: 60 Hz and 7 kHz, the low one four times the size of the high one. The
  result is the **IMD** in per cent: the sidebands of the 7 kHz tone, at 7 kHz ± 1 to
  4 times 60 Hz, added as a root of squares and set against the 7 kHz tone.
- **DIN IMD**: the same with 250 Hz and 8 kHz.
- **CCIF twin tone**: 19 kHz and 20 kHz of equal size. **d2** is the difference tone
  (1 kHz) and **d3** the products at 18 kHz and 21 kHz, each in per cent of the two
  tones' sum; **IMD** is the two together. It needs a sound output of 48 kHz or more.
- **Swept twin tone**: a pair of tones a set **Spacing** apart (1 kHz) held for half a
  second each and moved up in steps (**Steps an octave**) from **From** to **To**, the
  middle of the pair. Each step is read for its difference tone and third-order products:
  the **Products** view shows both against the middle of the pair, the **Spectrum** view
  the worst step. It shows where in the band a system makes intermodulation, which the
  fixed pairs cannot.
- **Multitone**: tones **an octave** apart at a set number, between **From** and **To**,
  each as strong as the others. The **Tones** view shows each tone's level against their
  mean (the response, read at all tones at once); **noise and distortion** is what is
  found between the tones, in per cent and dB of what is in them, and the strongest
  thing there is listed. The phases are chosen to keep the peaks down, but tones this far
  apart cannot be made low in crest factor: about 10 dB is what it comes to.
- **Noise**: noise with a flat spectrum from **From** to **To** and the **Crest factor** you
  ask for (4 to 12 dB; plain noise has about 12 dB). It is made by cutting the peaks and
  putting the spectrum back, many times over. It shows the spectrum against its mean level
  (**flat within** says how far it strays), and the crest factor going in and coming out:
  an amplifier that clips takes it down, and a lower one in the signal is a way of
  giving it the same power with fewer peaks.

![The Multitone tab after an SMPTE test of a simulated amplifier (0.8 % second and 1.5 % third order distortion): the spectrum against the 7 kHz tone, with the 60 Hz tone 12 dB above and the sidebands on both sides of 7 kHz. The picture was made from a simulation, not a measurement.](../images/audio-tones.png)

Using it is as for the Sweep: connect the output of the system under test to the input
channel (AC coupled, range set first), check **Generator**, set **Level** and **Duration**, and
press **▶ Play and read**. **Save CSV…** writes the spectrum, tones, curves, products
and figures as `series,frequency_hz,value`.

### Limits

- **Never recorded on the scope.** The signals and their reading are checked by automated
  tests on simulated systems whose distortion was worked out by hand (the sidebands of a
  second and third order curve, the difference tone, a cubic system in the swept pair,
  noise through a clipper), and the window is drawn headless.
- The VDS1022's converter has 8 bits, which puts its own floor near 0.3 to 0.5 % of the
  largest signal: an amplifier with less intermodulation than that reads as the scope.
  The sound output's own distortion is in the measurement.
- The sound output plays every test. The **test generator (ESP32)** plays the three fixed
  pairs (SMPTE, DIN, CCIF) only: it puts out the low tone as a sine and the high one as its
  second sine (`hum=` with `humhz=`, which takes up to 50 kHz since this run, so the
  generator needs the firmware of run 97), the two together as large as the **Level**
  (volts from lowest to highest point, at most 3.3). It keeps the pair on for the whole
  recording. Its DAC has 8 bits (13 mV a step), which puts a floor of its own under the
  IMD it can show. Not tried on the generator. The swept pair, the multitone and the noise
  need arbitrary waves, which neither the ESP32 nor the Siglent SDG and JDS6600 are given
  from here: not built. Remote control plays only on the sound output.
- Another sweep or test cannot run at the same time; starting one ends the other.
- Remote control: [`:GENerator:TONes:RUN`](../advanced/remote-control.md) and the MCP
  tool `generator_tone_test`.

---

Unfamiliar word? See the [glossary](../glossary.md).
