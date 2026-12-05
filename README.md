<p align="center">
  <img src="assets/images/logo-wordmark.png" alt="OWNO Scope" width="640">
</p>

 OWON → OW NO → "Oh no!".

A small, native viewer for the OWON VDS1022 / VDS1022i USB oscilloscope.
No Java, no Mono: one Rust program for macOS (Apple silicon), Linux, Windows and FreeBSD.
Only on FreeBSD does it use libusb, the one that is part of the system.

<p align="center">
  <img src="assets/images/screenshot.png" alt="The OWNO Scope window with two live channels and their FFT, and the spectrogram and jitter analysis in windows of their own">
</p>

OWNO Scope turns the VDS1022 into a capable bench instrument on a modern computer. It
shows two live channels with the usual controls, measures and decodes what it sees,
keeps and searches past captures, and can be driven by scripts and AI agents. It works
without a scope too, on a built-in demo signal.

## Highlights

- **Native on four systems:** macOS (Apple silicon), Linux, Windows and FreeBSD, in
  English, German or French, dark or light
- **Triggers:** edge, pulse width, slope and alternate, plus software triggers for runts,
  timeouts, patterns, zones and decoded values
- **Measurements:** some twenty readings with statistics and trends, cursors, delay,
  frequency counter, math formulas and reference traces
- **Spectrum and response:** FFT with distortion and noise figures, spectrogram and Bode
  plots, also swept with a signal generator
- **Protocol decoding:** UART, I2C, SPI, CAN (FD), LIN, 1-Wire, K-line, smartcard, USB,
  infrared, magnetic stripe, PS/2, Wiegand and quadrature encoders; Modbus, NMEA, AT and
  MIDI messages on top of UART
- **Catching faults:** always-on scrollback, capture history, search, mask test, logger, gapless recording and charge counting
- **Files:** CSV, Excel, NumPy, WAV, VCD and sigrok export, test reports, and OWON's own capture files
- **Automation:** remote control over TCP (SCPI), command line tools and an
  [MCP server](docs/advanced/mcp.md) for AI agents

Some functions are not yet proven on real hardware, and Windows and FreeBSD are little
tried: see [what has been tested](docs/about.md#what-has-been-tested).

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

- [Installation](docs/installation.md) (also updating and removing) and
  [Overview](docs/overview.md)
- [Using the scope](docs/README.md#using-the-scope)
- [Command line, remote control and MCP](docs/README.md#advanced)
- [Troubleshooting](docs/troubleshooting.md) and [Development](docs/development.md)

## Credits and license

Built with Claude, on the earlier work of
[FlorentBR](https://github.com/florentbr/Owon-VDS1022) and
[Elmue](https://github.com/Elmue/Oszi-Waveform-Analyzer); see [About](docs/about.md).
[MIT license](LICENSE). Not made or supported by OWON.
