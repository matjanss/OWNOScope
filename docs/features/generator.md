# Signal generator

The **Signal generator** card, under the Trigger card at the right, sets a signal by
hand on a generator the program can control, or on the computer's sound output. It is
folded to one line at first; click its name to open it. The word at its top right says
whether the output is **On** or **Off**.

![The card](../images/generator-card.png)

## Choosing the source

**⋯** on the card holds the generator and where it is: the
[same choices as for a Bode sweep](bode.md#sweep-generators), though the card and the
Bode plot each keep their own. With the Test generator (ESP32), **Same on CH2** puts the signal
on its second output too.

**Only the test generator has been tried on the bench.** The Siglent SDG and the
JDS6600 commands come from their makers' descriptions and have not met a device. The
sound output has not been measured on the scope.

## The signal

**Shape** lists what the chosen source has:

| Shape | Test generator (ESP32) | Siglent SDG | JDS6600 | Sound output |
| --- | --- | --- | --- | --- |
| Sine, square (with **Duty**), pulse (with **Width**), triangle | yes | yes | yes | yes |
| Ramp up, ramp down | yes | yes | no | yes |
| DC (a steady **Voltage**) | yes | yes | yes | no |
| White noise | yes | yes | yes | yes |
| Pink noise | yes | no (white) | no (white) | yes |
| Floating (as a probe pulled off) | yes | no | no | no |

- **Frequency**: drag it or type it, with k or M. **1 kHz** and **A440** (concert pitch)
  set the reference tones. Where the generator puts out something else, the card says so.
- **Level**: peak to peak in volts; for the sound output, in percent of the loudest the
  program can play.
- **Offset**: the voltage in the middle of the signal (not on the sound output, which
  cannot hold a voltage).
- **Rise** and **Fall** of a pulse: the Siglent only.
- **Phase**: how far the second output is ahead of the first, when there is one.
- **Added**: noise, mains hum and spikes on top of the shape (test generator and sound
  output).
- **Glide**: the time a change of level takes (test generator and sound output).
- **Preset**: type a name and press Enter to keep the signal under it; pick a name from
  the list to set it again, or remove it with **×**. A preset does not say which source.
- **Output** switches the signal on and off. Changes apply at once while it is on.

**⋯** also has **Same on CH2**, which puts the signal on a generator's second output.
The sound output always plays on both sides, left and right.

## The test generator

A square or pulse of 3.3 V about 1.65 V comes from the pin itself: 5 Hz to 10 MHz with
sharp edges. Every other signal is made sample by sample by its 8-bit converter,
400,000 samples a second, up to 50 kHz (8 samples a period) and within 0 to 3.3 V. A
sine above 50 kHz, to 100 kHz, comes from its coarse cosine generator, whose size can
only be halved. Changing one output can make the other pause for a moment.

## The sound output

**Device** is typed into or picked from the list; on Linux these are ALSA's names.
**Sample rate** offers what the device takes; the highest frequency is five twelfths of
it (20 kHz at 48 kHz, 80 kHz at 192 kHz). A mixer in between (PipeWire, `plughw`) may
convert to another rate without saying: on Linux the card then says what the hardware
runs at. To get the rate asked for, pick the device's own `hw:` or `plughw:` name while
nothing else plays.

A sound output is AC coupled: it swings about 0 V by a volt or so, the edges of a square
ring and its flat tops sag, and slow signals are lost below about 20 Hz. Turn the
system's volume to a level the circuit can take.

## When the output goes off

The output is never on when the program starts. It goes off when the program is closed,
the settings panel is hidden or another source is chosen. Folding the card leaves it on.

A device has one user at a time: switching the output on stops a
[Bode sweep](bode.md#sweep) running on the same generator, and starting a sweep switches
the card off. Either says why. Two different devices can run at once.
