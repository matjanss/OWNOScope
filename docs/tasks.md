# I want to…

Start from the job, then follow the links to the page that explains each step.

## Find a glitch that comes rarely

1. Set the trigger to **Normal** and an edge near the glitch, or use a
   [pulse-width trigger](features/triggers.md#pulse) for a pulse that is too short or too long.
2. A glitch that is gone before it can be seen is caught by
   [peak detect](features/acquisition.md) (it keeps the highest and lowest sample of every pair).
3. Not at the screen? [Trigger hunt](features/triggers.md#trigger-hunt) tries levels and
   holdoffs for you.
4. Look back afterwards: the [scrollback](features/history-testing.md#scrollback) keeps what
   the scope saw, and [search](features/history-testing.md#search) finds the odd capture.
5. For a good-or-bad judgement on every capture use the
   [mask test](features/history-testing.md#mask-test).

## Read a serial bus

1. Not sure what is on the wire? **Identify** in the top bar
   ([more](features/acquisition.md#identify)) names the signal and suggests settings.
2. Open [Serial decode](features/decoding.md) from the icon at the top left of the screen and
   pick UART, I2C, SPI, CAN, LIN and so on.
3. For a long conversation, the [decoded log](features/recording.md#decoded-log) reads one line
   without gaps and writes the messages to a file.
4. Messages are wrong sometimes? Search the scrollback for a decoded frame.

## Check a power supply

1. Ripple and noise: AC coupling, 20 mV/div or less, the [readings](features/measurements.md)
   Vpp and RMS. A [spectrum](features/spectrum.md) shows what frequency the ripple is.
2. Does it sag when the load switches on? Single trigger on the load's edge, with a
   pre-trigger.
3. Current: put a [shunt](features/recording.md#charge-counting) in the negative lead and set
   the channel's sensitivity in mV/A. [Power](features/signal-analysis.md#power) shows real and
   apparent power and the mains harmonics.
4. Loop stability: a [Bode plot](features/bode.md) of the supply's feedback, swept with a
   generator.

## Measure a speaker or an audio circuit

- A loudspeaker driver's impedance and Thiele-Small parameters:
  [Audio tests, Impedance](features/audio-tests.md#impedance) (a reference resistor, the
  computer's sound output or a generator).
- Frequency response and harmonic distortion in one sweep:
  [Audio tests, Sweep](features/audio-tests.md#sweep).
- Intermodulation and multitone: [Audio tests, Multitone](features/audio-tests.md#multitone).
- Gain and phase of an amplifier or filter: [Bode plot](features/bode.md).

## Record slowly, for a day or more

- Readings (frequency, Vpp, mean…) every second, minute or hour into a file: the
  [slow logger](features/recording.md#slow-logger).
- Every sample without gaps, down to 500 S/s: [recording](features/recording.md#recording-every-sample).
- How much charge a battery gave: [charge counting](features/recording.md#charge-counting).
- Slow trends of one reading: [Trend](features/measurements.md).

## Compare a good unit with a faulty one

Keep the good unit's trace as a [reference](features/display.md#reference-traces) and watch
the faulty one in front of it; or test every capture against a
[mask](features/history-testing.md#mask-test).

## Get a signal to test with

[The test signal generator](advanced/test-generator.md) (an ESP32 board), a
[signal generator](features/generator.md) on the network, or the computer's sound output.
The probe compensation output on the scope's front is a 1 kHz square wave, always there.

## Use the scope from a script

[Remote control (SCPI)](advanced/remote-control.md), the [command line](advanced/command-line.md)
and [MCP](advanced/mcp.md) for an AI agent.

## Something is wrong

[Troubleshooting](troubleshooting.md).
