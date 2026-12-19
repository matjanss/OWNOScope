# Command line

[Manual](../README.md) › Command line

The program opens its window when started without options. With options it can also do
a job without the window, for scripts and test benches. `ownoscope --help` lists them and
`ownoscope --version` (or `-V`) prints the version. An argument the window does not know
is refused (exit code 2).

On macOS the program sits inside the app:
`"OWNO Scope.app/Contents/MacOS/ownoscope"`. When built from source it is
`target/release/ownoscope`.

Only one program can use the scope at a time: close the window before using a command
that talks to the scope.

## Starting the window

| Option | Effect |
| --- | --- |
| `--setup <file.json>` | Start with a setup saved from the window |
| `--open <file>` | Start by showing a saved capture |
| `--screenshot <file.png>` | Draw some frames, save a picture of the window and exit. It uses the demo signal unless the environment variable `OWNOSCOPE_LIVE=1` is set. The screen must not be blanked or locked |

## Without the window

| Option | Effect |
| --- | --- |
| `--list-devices` | The scopes found, each with its connection string (`owon-vds:usb` for any VDS1022; add `:<serial>` for one of them), and `demo` and `sound`. With `--network` also the SCPI instruments [found on the LAN](remote-control.md#finding-instruments-on-the-lan) |
| `--probe [connection]` | Open the scope (the first found, or the one the connection string names, or `demo`) as the window would, load its firmware, take one capture and print it with the conversation with the device. Add `--download-firmware` to fetch the firmware if it is missing. Fails with exit code 1 |
| `--capture <file.csv>` | [Capture and print readings](#capture) |
| `--record <file> --seconds <n>` | Write [every sample](../features/recording.md#recording-every-sample) to CSV or WAV; takes `--setup` and `--demo` |
| `--log-decoded <file>` | Follow a serial line and write its [messages](../features/recording.md#decoded-log) to a file, for `--seconds <n>` or until interrupted; takes `--channel`, `--baud`, `--data-bits`, `--parity`, `--stop-bits`, `--inverted`, `--read-as`, `--format`, `--setup` and `--demo` |
| `--autoset` | Run auto set and print the result; takes `--demo` |
| `--scpi [port]` | [Remote control](remote-control.md) over TCP |
| `--mcp` | Tools for an [AI agent](mcp.md) |
| `--selftest` | [Check zero and noise](../features/maintenance.md#self-test) of every range, with nothing on the inputs; takes `--demo`. Exit code 1 on failure |
| `--trigger-check` | With a signal on CH1: test the trigger at every timebase |
| `--calibrate` | With nothing on the inputs: [calibrate the zero line](../features/maintenance.md#self-calibration). With `--factory`: go back to the factory values |
| `--calibrate-gain <1\|2> <volts>` | With a known steady voltage on that channel: [set its amplification](../features/maintenance.md#amplification-from-a-known-voltage) |
| `--calibrate-source <test\|siglent\|jds6600\|sound>` | With that source's output on CH1: [measure what it really puts out](../features/generator.md#calibrating-a-source); `--port` names it, `--both` as in a sweep |
| `--scpi-query <address> <command>…` | Send SCPI commands to an instrument and print the answers, then its error queue ([details](remote-control.md#asking-another-instrument)) |
| `--bench [name]` | Run the [bench tests](test-generator.md#bench-tests) |
| `--siggen "<commands>"` | Send commands to the [test generator](test-generator.md), separated by `;` |
| `--port <port>` | The test generator's serial port, for `--bench` and `--siggen` |

`--calibrate` and `--calibrate-gain` change the calibration kept on your computer.

## Capture

Takes captures without the window and prints their readings:

    ownoscope --capture out.csv                          # one capture
    ownoscope --capture out.csv --autoset                # auto set first
    ownoscope --capture out.csv --setup bench.json --count 20 --json > readings.json

| Option | Effect |
| --- | --- |
| `--setup <file.json>` | Settings, and which readings to list. Without it the defaults are used, not the settings the window remembers |
| `--autoset` | Run auto set first |
| `--count <n>` | Several captures, written to the file as a series. A Single trigger then counts as Normal |
| `--timeout <seconds>` | How long to wait for each capture (15), which matters with a Normal trigger |
| `--json` | Readings as JSON |
| `--demo` | Use the demo signal |

Captures go to the file, readings to standard output, messages to standard error. The
exit code is 1 when anything fails. JSON values are in volts, amps, seconds and hertz,
ratios such as the duty cycle from 0 to 1; a reading that a capture lacks is `null`.

### Example: log a value from a script

    ownoscope --capture now.csv --setup bench.json --json > now.json || echo "no capture"

Set up the measurement once in the window, save it with **Save and export** → Save setup, and use that
file here.
