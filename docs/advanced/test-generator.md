# Test signal generator

[Manual](../README.md) › Test signal generator

An ESP32 development board can serve as a source of known signals: square waves, sines,
pulses, and serial protocols (UART, I2C, SPI, CAN, LIN, 1-Wire). It is useful to learn
the program, to drive a [Bode sweep](../features/bode.md#sweep), and the program uses
it to test itself.

## What you need

- An ESP32-WROVER development board (38 pins, CP2102 USB-serial chip was used)
- Three wires and the scope's probes

![Wiring of the test signal generator: GPIO25 to CH1, GPIO26 to CH2, grounds joined.](../images/generator-wiring.svg)

| ESP32 | Scope |
| --- | --- |
| GPIO25 | CH1 probe tip (×1) |
| GPIO26 | CH2 probe tip (×1) |
| GND | Both ground clips |

Signals are 0 to 3.3 V.

The firmware is in `tools/siggen`; its
[README](../../tools/siggen/README.md) tells how to build and upload it (with
pioarduino / PlatformIO) and lists all its commands.

## Setting a signal

![What `ownoscope --siggen "clear; uart 1 9600 8N1 48 65 6c 6c 6f 21; run"` looks like on the scope with the UART decoder on.](../images/decode-uart.png)

    ownoscope --siggen "square 1 1k"                        # 1 kHz on CH1
    ownoscope --siggen "pair 10k delay=2us"                 # both, CH2 later
    ownoscope --siggen "clear; uart 1 9600 8N1 48 69; run"  # serial text
    ownoscope --siggen off

Commands are separated by `;`. The port is found by itself on Linux; on macOS, Windows
and FreeBSD (`/dev/cuaU0`, for example) name it with `--port`.

## Bench tests

With the generator wired as above, the program tests itself against the known signals:

    ownoscope --bench                 # all tests, some minutes
    ownoscope --bench uart            # those with "uart" in their name

They cover levels, square waves and their readings, delay and phase, sine, spectrum,
the protocol decoders, history, search, logger, mask test, cursor gating, reference
comparison, spectrum quality, channel power, frequency counter, probe correction,
gapless recording, `--capture`, the Bode plot, math formulas, filters, XY phase, probe
compensation, spectrogram, zoom FFT, eye diagram, jitter and power readings, the
triggers, auto set, roll mode, software triggers, auto range, remote control, the MCP
tools, the signal generator card's signals and the self-test.

Captures of failed tests are saved in `shots/bench/`. Close the OWNO Scope window
first, as only one program can use the scope.
