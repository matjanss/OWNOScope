# OWNO Scope manual

OWNO Scope is a viewer for the OWON VDS1022 and VDS1022i USB oscilloscopes. This
manual explains how to install it, how to find your way around it, and what each
function does and when to use it.

New to the program? Read [Installation](installation.md), then
[Overview](overview.md). The rest can be read in any order.

New here, with a job to do? [I want to…](tasks.md) starts from the task. Unknown word?
See the [glossary](glossary.md).

## Getting started

| Page | What is in it |
| --- | --- |
| [About](about.md) | Why the program exists, credits, license, what has been tested |
| [I want to…](tasks.md) | Find a glitch, read a bus, check a supply, measure a speaker, record for a day |
| [Installation](installation.md) | Install script and packages, updating and removing, USB access, firmware, building |
| [Overview](overview.md) | A first measurement, the window, mouse and keyboard |

## Using the scope

| Page | What is in it |
| --- | --- |
| [Channels and acquisition](features/acquisition.md) | Volts/div, time/div, probes, filters, averaging, peak detect, roll mode, auto set |
| [Following the signal](features/following-the-signal.md) | Auto range and keep on the signal: range, position and level that follow it |
| [Triggers](features/triggers.md) | Edge, pulse, slope, video, external, alternate and software triggers, multi port |
| [The screen and its views](features/display.md) | Zoom, split screen, persistence, XY, phosphor screen, reference traces, colours and languages |
| [Measurements and math](features/measurements.md) | Readings, statistics, cursors, delay, trend, frequency counter, math traces |
| [Spectrum](features/spectrum.md) | FFT, held spectra, quality readings, channel power, zoom FFT, spectrogram (flat and 3D) |
| [Bode plot](features/bode.md) | Gain and phase over frequency, sweep generators, probe and cable correction |
| [Audio tests](features/audio-tests.md) | Impedance and Thiele-Small parameters of a loudspeaker driver, with a reference resistor; response and harmonic distortion from an exponential sine sweep; two-tone IMD, multitone and crest-factor noise |
| [Signal generator](features/generator.md) | A test signal set by hand: sine or square, frequency, level, presets |
| [Signal analysis](features/signal-analysis.md) | Eye diagram, jitter, power and mains harmonics |
| [Protocol decoding](features/decoding.md) | UART, I2C, SPI, CAN, LIN and more |
| [Scrollback, search and mask test](features/history-testing.md) | Scrolling back in time, looking at captures, finding events, pass/fail testing |
| [Logging and recording](features/recording.md) | Readings over hours, every sample without gaps, charge counting |
| [Files, export and reports](features/files.md) | Saving, opening, exporting, editing captures, sound files |
| [Calibration and checks](features/maintenance.md) | Self-calibration, self-test, probe compensation |

## Advanced

| Page | What is in it |
| --- | --- |
| [Command line](advanced/command-line.md) | Every option, and working without the window |
| [Remote control (SCPI)](advanced/remote-control.md) | Driving the scope from your own programs |
| [Scopes on the network](advanced/network-instruments.md) | Opening a scope by its address on the LAN, a serial line or USBTMC; what the status says |
| [AI agents (MCP)](advanced/mcp.md) | Letting an AI agent use the scope |
| [Test signal generator](advanced/test-generator.md) | An ESP32 as a signal source, and the bench tests |

## Help and development

| Page | What is in it |
| --- | --- |
| [Troubleshooting](troubleshooting.md) | The scope is not found, is busy, or reads strangely |
| [Glossary](glossary.md) | Holdoff, coherence, crest factor, IMD, Vas and other words |
| [Development](development.md) | For contributors: building, source layout, tests, translations, releases |
