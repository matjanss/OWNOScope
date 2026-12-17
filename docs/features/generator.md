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

**Only the test generator has been tried.** The Siglent SDG and the JDS6600 have not,
and neither has the sound output through this card.

## The signal

- **Sine** or **Square**. The sound output makes sines only.
- **Frequency**: drag it or type it, with k or M. **1 kHz** and **A440** (concert pitch)
  set the reference tones. Where the generator says it puts out something else, the card
  says so: the test generator's sine is coarse.
- **Level**: in the unit of the source. The test generator's square wave is always 3.3 Vpp;
  its sine can only be halved, in up to three steps.
- **Preset**: type a name and press Enter to keep the waveform, frequency and level under
  it; pick a name from the list to set them again, or remove it with **×**. A preset does
  not say which generator or port.
- **Output** switches the signal on and off. Changes apply at once while it is on.

## When the output goes off

The output is never on when the program starts. It goes off when the program is closed,
the settings panel is hidden or another source is chosen. Folding the card leaves it on.

A device has one user at a time: switching the output on stops a
[Bode sweep](bode.md#sweep) running on the same generator, and starting a sweep switches
the card off. Either says why. Two different devices can run at once.
