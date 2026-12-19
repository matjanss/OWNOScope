# Audio tests

[Manual](../README.md) › Audio tests

The **Audio tests** window (Tools menu or the tool rail) holds one tab for each test of
audio equipment. All tabs use the same window, so only one test drives a generator at a
time. The first tab is **Impedance**; more tabs come to this window later.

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
   - **Generator** to your source and where it is (for the sound output, its device);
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

Qms and Qes come from the width of the peak where the impedance is the square root of
Zmax / Re times Re, so the curve must reach well on both sides of the peak. The program
shows "—" for a result it cannot work out, and tells you what is missing under the
charts. The voice coil's inductance is not fitted: it affects the curve above the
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
