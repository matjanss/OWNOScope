<p align="center">
  <img src="assets/images/logo-wordmark.png" alt="OWNO Scope" width="640">
</p>

 OWON → OW NO → "Oh no!".

A small, native viewer for the OWON VDS1022 / VDS1022i USB oscilloscope.
No Java, no Mono: one Rust program for macOS (Apple silicon), Linux, Windows and FreeBSD.
Only on FreeBSD does it use libusb, the one that is part of the system.

<p align="center">
  <img src="docs/images/spectrum-sine.png" alt="The OWNO Scope window with a live sine on CH1, its spectrum below and the readings">
</p>

OWNO Scope turns the VDS1022 into a capable bench instrument on a modern computer: two
live channels with the usual controls, readings, decoding, a scrollback that remembers
what the scope saw, audio tests, a signal generator, and scripting. It works without a
scope too, on a built-in demo signal.

**Install:** `curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh`
(Linux and FreeBSD; [macOS, Windows and packages below](#get-it)).

## What it does

<table>
<tr>
<td width="50%"><img src="docs/images/overview.png" alt="The main window"><br><b>Scope</b><br>Two (or four) channels, edge, pulse, slope, video and alternate triggers, readings, cursors and delay. <a href="docs/overview.md">Overview</a></td>
<td width="50%"><img src="docs/images/decode-uart.png" alt="A UART message decoded on the screen"><br><b>Decoding</b><br>UART, I2C, SPI, CAN (FD), LIN, 1-Wire, K-line, USB, infrared, PS/2, Wiegand and more, with Modbus, NMEA, AT and MIDI on top. <a href="docs/features/decoding.md">Decoding</a></td>
</tr>
<tr>
<td><img src="docs/images/spectrogram.png" alt="A spectrogram"><br><b>Spectrum</b><br>FFT with distortion and noise figures, flat and 3D spectrogram, zoom FFT. <a href="docs/features/spectrum.md">Spectrum</a></td>
<td><img src="docs/images/audio-sweep.png" alt="The Audio tests window, Sweep tab"><br><b>Audio tests</b><br>Speaker impedance and Thiele-Small parameters, an exponential sweep with distortion orders, IMD and multitone. <a href="docs/features/audio-tests.md">Audio tests</a></td>
</tr>
<tr>
<td><img src="docs/images/bode.png" alt="A Bode plot"><br><b>Bode plots</b><br>Gain and phase from captures, by hand or swept with a generator. <a href="docs/features/bode.md">Bode plot</a></td>
<td><img src="docs/images/jitter.png" alt="The jitter window"><br><b>Analysis</b><br>Eye diagram, jitter and its parts, power and mains harmonics. <a href="docs/features/signal-analysis.md">Signal analysis</a></td>
</tr>
<tr>
<td><img src="docs/images/search.png" alt="The search window"><br><b>Catching faults</b><br>Always-on scrollback with search, mask test, trigger hunt, a slow logger, gapless recording and charge counting. <a href="docs/features/history-testing.md">Scrollback</a></td>
<td><img src="docs/images/theme-light.png" alt="The window in the light theme"><br><b>Native and tidy</b><br>macOS (Apple silicon), Linux, Windows and FreeBSD; English, German, French; dark or light. <a href="docs/features/display.md">The screen</a></td>
</tr>
</table>

Also: a **signal generator** card (a test board, a Siglent SDG, a JDS6600 or the computer's
sound output), **network instruments** (another OWNO Scope and the Siglent SDS1000X-E over
SCPI), files (CSV, Excel, NumPy, WAV, VCD, sigrok, test reports and OWON's own capture
files), and automation over TCP (SCPI), the command line and an
[MCP server](docs/advanced/mcp.md) for AI agents.

## Honest limits

Developed and tested on one VDS1022I. Some functions are not yet proven on real hardware
(CH3 and CH4 on four-channel scopes, USBTMC, HiSLIP, the sound output as a stimulus), and
Windows and FreeBSD are little tried: see
[what has been tested](docs/about.md#what-has-been-tested).

## Get it

On Linux and FreeBSD, one line installs or updates it:

    curl -fsSL https://github.com/matjanss/OWNOScope/releases/latest/download/install.sh | sh

FreeBSD uses `fetch -qo -` in place of `curl -fsSL`. You can
[read the script first](docs/installation.md#read-it-first).

For macOS and Windows, or to pick a package yourself (`.deb`, `.rpm`, FreeBSD `.pkg`,
`.tar.gz`, `.zip`), see the
[releases](https://github.com/matjanss/OWNOScope/releases) and
[Installation](docs/installation.md). Windows needs a USB driver set up once, as do the
unpacked `.tar.gz` packages their USB rule. The program fetches the scope's firmware
itself, after asking.

## Documentation

The **[manual](docs/README.md)** explains installation and every function:

- [I want to…](docs/tasks.md): find a glitch, read a bus, check a power supply, measure a
  speaker, record for a day
- [Installation](docs/installation.md) (also updating and removing) and
  [Overview](docs/overview.md)
- [Using the scope](docs/README.md#using-the-scope)
- [Command line, remote control and MCP](docs/README.md#advanced)
- [Glossary](docs/glossary.md), [Troubleshooting](docs/troubleshooting.md) and [Development](docs/development.md) (for contributors)

## Credits and license

Built with Claude, on the earlier work of
[FlorentBR](https://github.com/florentbr/Owon-VDS1022) and
[Elmue](https://github.com/Elmue/Oszi-Waveform-Analyzer); see [About](docs/about.md).
[MIT license](LICENSE). Not made or supported by OWON.
