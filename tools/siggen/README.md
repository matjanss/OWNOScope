# Test signal generator

A signal generator for testing [OWNO Scope](../../README.md), on an ESP32-WROVER development
board (38 pins, CP2102 USB-serial). The computer sends text commands over USB; known
signals come out, and the scope software is checked against them.

`ownoscope --bench` (in the main program) runs the tests, and
`ownoscope --siggen "square 1 1k"` sends commands without a serial monitor.

## Wiring

| ESP32 | Scope |
| --- | --- |
| GPIO25 | CH1 probe tip (×1) |
| GPIO26 | CH2 probe tip (×1) |
| GND | both ground clips |

Signals are 0 to 3.3 V.

## Build, test, upload

In this folder (it needs pioarduino / PlatformIO):

    pio test -e native      # waveforms and commands, on the PC
    pio run                 # build the firmware
    pio run -t upload       # put it on the board
    pio device monitor      # type commands by hand

## Commands

115200 baud, one command per line. Every command gets one answer line starting with
`OK` or `ERR` (`help` prints the list before its `OK`). After a reset the board says
`READY owonscope-siggen 1` (the boot ROM prints a few lines before that) and both
outputs are low.

### Steady and periodic signals

These act at once. Each ends a running pattern.

| Command | Output |
| --- | --- |
| `id` | name and version |
| `off` | both outputs low |
| `level <ch> <0\|1>` | steady low or high |
| `dc <ch> <volts>` | 0 to 3.3 V from the 8-bit DAC (not a voltage reference) |
| `square <ch> <hz> [duty=50]` | square wave, 1 Hz to 20 MHz; each channel its own |
| `pair <hz> [duty=50] [delay=0ns]` | both channels, CH2 later than CH1 by `delay` |
| `sine <ch> <hz> [atten=0] [phase=0]` | DAC cosine, 130 Hz to 100 kHz, `atten` 0/6/12/18 dB, `phase` 0/180; one frequency for both |

The answer gives the frequency, duty and delay actually set. Measured on the scope,
those are good to 0.03 % or better. The sine generator is coarse and runs from an
internal oscillator (891 Hz for 1000), and DAC levels are off by up to 0.1 V.

### Waves of a chosen size

Made sample by sample through the DAC and put out by DMA, 400,000 samples a second on
each channel. They act at once and stop a running pattern.

| Command | Output |
| --- | --- |
| `wave <ch> <square\|sine\|flat\|triangle\|up\|down> <hz> <vpp> [offset=1.65]` | 0.05 Hz to 50 kHz, `vpp` volts from lowest to highest around `offset`. Options `duty=50` (square), `phase=0` (degrees ahead of the other channel at the same frequency), `noise=<volts either way>`, `pink=<the same, most of it low>`, `hum=<vpp>` with `humhz=50` (1 Hz to 50 kHz: a second sine, so two tones for an intermodulation test: `wave 1 sine 250 2 hum=0.5 humhz=8000` is a DIN pair, 4 to 1), `spike=<volts>` (50 µs long) with `every=1s` |
| `ramp <ch> <vpp> [time=0ms]` | change a running wave's size, at once or evenly over `time` |
| `float <ch>` | the pin neither driven nor pulled: the nearest to a probe pulled off |
| `fire` | on both channels at once: start a `once` burst, or make a `step`'s next edge |

**Bursts and edges** (options of `wave`): `burst=<n>` puts out n periods, `gate=<time>`
the wave for that long, each every `period=<time>` (10 µs to 60 s), or once after each
`fire` with `once=1`; between bursts the output holds the middle. The shape `step` (any
frequency) holds the low end of `vpp` and goes to the other at each `fire`.

**Sequences**: `seq clear`, then `seq add <hz> <vpp> <time>` for each step (64 at most,
1 ms to 600 s), then `wave … seq=loop` or `seq=once` (the last step is then held). The
generator keeps the time and the phase runs on from step to step.

**Modulation** (options of `wave`): `mod=am|fm|fsk|psk|ask` with `rate=<hz>` (10), and
`depth=<percent>` (AM, 50; `vpp` is the peak), `dev=<hz>` (FM, 100), `to=<hz>` (FSK,
2k) or `shift=<degrees>` (PSK, 180). AM and FM follow a sine; FSK, PSK and ASK switch in
the second half of each period of `rate`. A burst or modulation, not both.

The DAC steps in 13 mV and its output stays within 0 to 3.3 V, so a wave cannot swing
around 0 V: give it an offset of at least half its size.

One DMA stream takes both DACs: `dc` is a flat wave in it, and a `sine` asked for while
the other channel has a wave (or a wave beside a running `sine`) is made the same way,
up to 50 kHz. Starting or ending a wave sets the stream up anew, so the other channel
pauses for a moment. The chip converts twice as fast as the driver is told, which
`src/waves.cpp` allows for.

A block of samples lasts 640 µs; with everything on for both channels it takes about
570 µs to make, so keep the passes in `lib/siggen/wave.cpp` lean.

Measured on the scope: frequencies of 1 to 50 kHz exact, sizes within a few percent, the
middle up to 0.1 V out, and the lowest the DAC goes is about 0.08 V. Both channels with
noise, pink noise, hum and spikes keep up at 400,000 samples a second (not at
500,000). A floating pin with the probe on it looks like one held low (about 5 mV of
noise, no pickup: the probe holds it down). For something like pickup use
`wave <ch> flat 1 0 hum=0.05 offset=0.5` and AC coupling.

### Patterns

Build a pattern, then play it over and over. Channel 1 is 0 s at the start of each
repetition.

| Command | Adds |
| --- | --- |
| `clear` | empties the pattern |
| `uart <ch> <baud> <format> <hex>...` | serial words; format such as `8N1`, `7E2`, `9O1`. Options `order=msb`, `idle=low`, `gap=<bits>`, `fault=parity\|stop`, `word=<n>` |
| `i2c <address> <w\|r> <hex>...` | one transfer, SCL on CH1, SDA on CH2. Options `rate=100k`, `stop=0` (next one is a repeated start), `nack=<byte>` (0 is the address) |
| `spi <hex>...` | clock on CH1, data on CH2. Options `rate=100k`, `mode=0..3`, `bits=4..16`, `order=lsb`, `pause=<time>` after each word |
| `can <ch> <hex id> [hex]...` | one classic CAN frame as a receive line shows it (high at rest). Options `rate=500k`, `ext=1` (29-bit identifier), `remote=1` with `length=<n>`, `ack=0`, `fault=crc\|error` |
| `lin <ch> <hex id> [hex]...` | one LIN frame; without data only the header. Options `baud=19200`, `checksum=enhanced\|classic`, `break=13` (bits), `fault=checksum\|parity` |
| `onewire <ch> [hex]...` | a 1-Wire reset, presence pulse and bytes. Option `presence=0` |
| `pulse <ch> <width> <gap> [count=1]` | high pulses |
| `run [period=<time>]` | play; the rest between repetitions is at least 1 ms |
| `stop` | stop, outputs low |

All waveform commands take `at=<time>` as the earliest start; otherwise each follows
what its channel already holds. Times carry units: `150ns`, `20us`, `5ms`, `1s`.

Example, two serial lines at once:

    clear
    uart 1 9600 8N1 48 65 6c 6c 6f
    uart 2 9600 8N1 4f 4b at=2ms
    run period=20ms

Limits: changes at least 150 ns apart, 4000 changes, 4 s. Baud 50 to 2M, I2C up to
1 MHz, SPI up to 2 MHz (the checks refuse what cannot be played).

### Timing

Patterns are timed by the CPU cycle counter on the second core. Up to 50 ms long
they play with interrupts off; longer ones can jitter by a few microseconds. The
rest between repetitions is only good to about a millisecond. Pulses measured 25 to
50 ns longer than asked for.

## A signal for the digital phosphor

`phosphor.py` makes a pulse train that is mostly steady, with long and short pulses now
and then and a rare glitch, the same on both channels, repeating every 9 ms. From the
repository's root:

    ownoscope --siggen "$(tools/siggen/phosphor.py)"
    ownoscope --siggen off      # stop

On the scope: 5 µs/div, both channels 1 V/div DC ×1, CH1 at +1 and CH2 at −3 divisions,
CH2 low-pass 100 kHz, trigger CH1 rising at 1.6 V (Auto); digital phosphor on,
Temperature, decay 2 s (raise brightness or decay if the glitch is too faint).

## Layout

- `lib/siggen/` waveform encoders and command parsing (portable, tested on the PC)
- `src/player.cpp` plays patterns; `src/outputs.cpp` timers, DAC, levels;
  `src/main.cpp` serial commands
