# Signal generator

The **Signal generator** card, under the Trigger card at the right, sets a signal by
hand on a generator the program can control, or on the computer's sound output. It is
folded to one line at first; click its name to open it. The word at its top right says
whether the output is **On** or **Off**.

![The card](../images/generator-card.png)

## Choosing the source

**⋯** on the card holds the generator and where it is: the
[same choices as for a Bode sweep](bode.md#sweep-generators). The program has **one
generator**, and this is where it is kept: the Bode window and the Impedance, Sweep and
Multitone tabs of the audio tests show it as a line (**Generator**, with its name and
place) whose arrow opens the same list, and changing it there changes it here. A window's
levels were set in the unit of the generator it had; another kind puts them back to the
usual. The Sweep tab plays a wave and so needs the sound output: with another generator
it says so and offers **Use the sound output**. With the Test generator (ESP32), **Same on CH2** puts the signal
on its second output too.

**Where** is typed into, or picked from the list behind its arrow: the serial ports
with their USB names, the test generator's kind of adapter (CP210x) first; for the
Siglent its USB device files, and **Search the network** (takes a few seconds; then open
the list again). Opening the list opens no port and sends nothing. The test generator's
box left at *find it* looks for it by itself (Linux).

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
| Arbitrary (a wave from a file) | not yet | yes | yes | yes |
| Floating (as a probe pulled off) | yes | no | no | no |

- **File** (Arbitrary): a sound file (WAV), an `.oszi` file or a capture of this program
  (CSV). The first channel it has, all of it, is one period; its size is scaled to fill
  the **Level**, about the **Offset**, and **Frequency** is how often a second it is played
  (it starts at one over the file's length, so the file plays at its own speed). The SDG
  takes 8192 points, the JDS6600 2048: a longer file is thinned. The SDG's and the
  JDS6600's commands for it are from their descriptions and not tried on a device.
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

## Mode

With the test generator and the sound output, **Mode** says what is done with the shape
(or, as **Pattern**, that it is a pattern); only that mode's rows are shown. The Siglent SDG and the JDS6600 do not have it here.

### Pattern

A digital pattern, played over and over: **Protocol** (UART, I2C, SPI, pulses, and on the
test generator CAN, LIN and 1-Wire), its rate, its **Bytes** in hex and the rows its
protocol has (a serial **Format** such as 8N1, an I2C or CAN **Address**, **SPI mode**,
the pulses' **Width**, **Rest** and **Count**). **Fault** puts in a mistake for a decoder
to find: wrong parity, a missing stop bit, no acknowledge, a wrong CRC or checksum.
**Every** is the time from one repetition to the next.

- The **test generator** plays it from its own commands (the lines are in
  `tools/siggen/README.md`, "Patterns"): CH1 and CH2 as that page says (I2C and SPI: clock
  left, data right), 0 to 3.3 V.
- The **sound output** plays the first four as samples, clock or the one serial line on
  the left and data on the right, at 48 kHz: UART up to about 9600 baud, I2C and SPI up to
  about 2 kHz clock. It is for trying a decoder: the line's level drifts back to 0 V and
  a real receiver would need a comparator. A pattern too long for **Every** is refused.

### Steady

The signal as set above.

### Modulated

A periodic shape changed by a second, slower signal. **Rate** is how often a second that
one goes round (0.05 Hz to 10 kHz).

| Type | What changes | Its value |
| --- | --- | --- |
| AM | The size follows a sine; **Level** is the largest | **Depth**, 0 to 100 % |
| FM | The frequency follows a sine | **Deviation** either way, in hertz |
| FSK | Switches to another frequency in the second half of each round | **Other** |
| PSK | Jumps in phase in the second half | **Shift**, in degrees |
| ASK | Off in the second half | |

### Burst

| Burst | What comes out |
| --- | --- |
| Cycles | So many periods of the signal, **Every** so often; the middle of the signal in between |
| Gate | The signal for the time it is **Open**, every so often |
| Single edge | One edge each time the button under **Output** is pressed, rising and falling in turn |

**Only when fired** puts out one burst at each press of **Fire** instead of one every
period. With the scope on **Single** or **Normal**, that gives one capture of it.

### Sequence

Steps of frequency, level and time, one after the other; the shape and offset are the
card's. **Steps · Edit…** opens the window where they are changed (64 at most; the step
being put out is marked). **Repeat** starts over after the last; else the last is held.

**Timed by** says who keeps the time:

- **This program** sets each step as its time comes: 0.1 s at least, late by the time a
  command takes (some milliseconds), and the card says which step it is at.
- **Generator**: the list is sent once, and the test generator or the sound output counts
  its own samples: 1 ms to 600 s a step, with the phase running on from one to the next.
  The test generator makes every step with its converter, so 50 kHz at most.

A preset keeps the signal and its modulation or burst, not the steps.

## The test generator

A square or pulse of 3.3 V about 1.65 V comes from the pin itself: 5 Hz to 10 MHz with
sharp edges. Every other signal is made sample by sample by its 8-bit converter,
400,000 samples a second, up to 50 kHz (8 samples a period) and within 0 to 3.3 V. A
sine above 50 kHz, to 100 kHz, comes from its coarse cosine generator, whose size can
only be halved. Changing one output can make the other pause for a moment.

## The sound output

> **Not yet verified:** the sound output has never been measured on a scope; it has only been
> tried with silent devices. See [what has been tested](../about.md#functions-not-fully-proven).

**Device** is typed into or picked from the list; on Linux these are ALSA's names.
**Sample rate** offers what the device takes; the highest frequency is five twelfths of
it (20 kHz at 48 kHz, 80 kHz at 192 kHz). A mixer in between (PipeWire, `plughw`) may
convert to another rate without saying: on Linux the card then says what the hardware
runs at. To get the rate asked for, pick the device's own `hw:` or `plughw:` name while
nothing else plays.

A sound output is AC coupled: it swings about 0 V by a volt or so, the edges of a square
ring and its flat tops sag, and slow signals are lost below about 20 Hz. Turn the
system's volume to a level the circuit can take.

## Calibrating a source

A source puts out a little less or more than it is asked for. The **Calibrate** button on the
card (a row under the output switch) measures the source the card has chosen with the scope that
is open: connect its first output to CH1 (the test generator's GPIO25). It switches the card's
output off, sets the scope up for itself, shows how far it has got, and puts the scope's settings
back at the end or when you touch a control; **Stop** ends it. The line under the button says
how old the calibration is and what it found, and calls it **stale** after 30 days or when the
connection to the source failed since. The same procedure runs from the command line:
`ownoscope
--calibrate-source <test|siglent|jds6600|sound> [--port <port>]` measures it with the
scope that is open: connect the source's first output to CH1, then it sets eight frequencies
across the source's range, reads each with the frequency counter and the size of the
signal, and keeps the result in the data folder, per source and port. The sound output also
gets its delay from command to signal (a rough figure, to a capture or so).

The [Bode sweep](bode.md#sweep) uses it: it asks the source for the frequency that gives the
one wanted, and for the size that gives the level wanted (within a factor of two), and, for the test generator's coarse sine, takes the measured table in place of
the wide tolerance it has otherwise. A sweep says so when it does. A stale calibration is
not used, and the Bode window says how old the one it has is. A point whose capture the counter cannot read (the test generator's DAC sine
around 30 kHz has too few steps a period) is left out and the others are kept. Calibrate
again after changing the wiring or the port.

## When the output goes off

The output is never on when the program starts. It goes off when the program is closed,
the settings panel is hidden or another source is chosen. Folding the card leaves it on.

The generator has one user at a time: whatever starts (the card's output, a Bode or
Impedance sweep, an audio test, a calibration) ends what else was using it, and the one
that was ended says by whom.
