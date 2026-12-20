# About

[Manual](README.md) › About

OWNO Scope is a native viewer for the OWON VDS1022 and VDS1022i, two-channel USB
oscilloscopes with a 100 MS/s sample rate and an 8-bit converter. It is one program,
written in Rust, for macOS (Apple silicon), Linux, Windows and FreeBSD. It needs no
Java or Mono, and only on FreeBSD does it use libusb, the one that is part of the system.

The name: OWON → OW NO → "Oh no!".

## Why it exists

I needed to use the VDS1022i on my Mac, and did not like the original app much.
ngscopeclient does not support OWON devices, and the project does not accept work made
with an LLM. So I (re)created an app for the VDS1022i and compatible devices with
Claude (yes, shoot me, I don't care).

A lot of work is still to be done. The interface is one part: it kind of sucks right
now. Planned work is listed in [TODO.md](../TODO.md).

## Credits

This work would not have been possible without work done earlier by others:

- [FlorentBR](https://github.com/florentbr/Owon-VDS1022), with an unofficial release of
  the original software and documentation of how the scope is spoken to.
- [Elmue](https://github.com/Elmue/Oszi-Waveform-Analyzer), with the Oszi Waveform
  Analyzer. Its sample captures were used to check several decoders, and its author's
  work showed how OWON's files are laid out. None of its code or samples is in this
  program.

## Protocol sources

USB commands, calibration and data layout follow FlorentBR's documentation of the
scope (the Python API) and were cross-checked with the protocol notes in
[ismi9/owon-vds-c2](https://github.com/ismi9/owon-vds-c2). Some facts there turned out
different on a real VDS1022; where they did, this program follows the scope.

## License

OWNO Scope is under the [MIT license](../LICENSE). That license does not cover:

- OWON's FPGA images, which are downloaded separately (see
  [Installation](installation.md#fpga-firmware)) and are not part of this repository;
- the Inter font built into the program, which is under the
  [SIL Open Font License](../assets/fonts/Inter-OFL.txt).

OWNO Scope is not made, approved or supported by OWON.

## What has been tested

The program was developed against one scope: a VDS1022I, board V5.0.1. "Tested" below
means tried on that scope, with signals from the
[test generator](advanced/test-generator.md) unless noted.

### Systems

| System | State |
| --- | --- |
| Linux (x86-64) | Developed and tested here. The `.deb` was installed on Ubuntu 26.04 and the `.rpm` on Fedora 44 (virtual machines, both with the scope). The [install script](installation.md#linux-and-freebsd-in-one-line) installed, updated and removed it on both, and from release 0.5.0 itself installed it, ran it again and removed it on both. Menu entry and icons **not yet seen on a desktop** with a package. openSUSE not tried |
| Updating from the program (runs 104, 104b) | Tried: the checks, the checked download against a local server, `--update-check` against GitHub, replacing files and bundles and the roll-back in temporary folders. **Not tried:** a real update on any system (no newer release existed), whether macOS asks again for the new app, Windows, the password dialog (`pkexec`), the restart |
| Linux (64-bit ARM, Raspberry Pi) | Builds and passes its automated tests; the packages are made. **Not run on a Raspberry Pi** |
| macOS (Apple silicon) | Release 0.1.0 confirmed working with a scope |
| Windows | Builds and passes its automated tests. **Not tried with a scope** |
| FreeBSD 15 | Tried in a virtual machine with the scope passed through. The `.pkg` installs there, lets an ordinary user open the scope, and the program draws its window on a virtual screen. The install script works there too (tried with files from before release 0.5.0). **Not used on a real desktop** |

### Functions not fully proven

Each of these is built, but has not been tried against the real thing. If you try one,
reports are welcome in the [issue tracker](https://github.com/matjanss/OWNOScope/issues).

| Function | What is missing |
| --- | --- |
| [Choosing the scope](overview.md#the-status-pill) | One scope picked by its connection string opened, and another serial number refused. Noticing a scope being plugged in **not yet tried by unplugging it**; never tried with two scopes |
| [Scrollback](features/history-testing.md#scrollback) | Reading without gaps checked with the test generator at 5, 20 and 200 ms/div and 1 s/div. Dragging the strip tried with simulated input only, and not run long enough to fill its memory with the scope |
| [What the scrollback keeps](features/history-testing.md#what-is-kept) (everything, captures only, nothing) | Checked by automated tests (also that nothing is put on the timeline at all); the scrollback and roll bench cases passed with the scope keeping everything |
| [Moving about the scrollback](features/history-testing.md#moving-about) with the keys (Shift+PgUp/PgDn, End, Home) | Checked by automated tests on the demo signal; not yet tried by hand |
| [Parts of the window hidden](overview.md#showing-less) | The window checked by automated tests with every part hidden; the settings window looked at in a picture |
| [Moving the boxes of text](features/display.md#moving-the-boxes-of-text), cursors in the zoom window | Checked by automated tests with simulated dragging; not yet tried by hand |
| [Looking along the signal](features/display.md#looking-along-the-signal) | Automated tests with simulated mouse and wheel on a running, stopped, scrollback, recorded and opened capture of the demo signal; not tried on a scope, nor with a real mouse |
| [The mouse wheel with Shift and Ctrl](overview.md#mouse) | Checked by automated tests with simulated wheel events; not yet with a real mouse or touchpad |
| [Panels of the main window](features/display.md): one width, the × on each, the spectrum's numbers inside the graph | Checked by automated tests and seen in pictures with the demo signal; not yet tried on the scope |
| [Always on top](overview.md#windows-of-their-own) | Checked by automated tests (the pin's switch). **Not seen working**: this computer runs Wayland, where it cannot work. Not tried on macOS, Windows or X11. The pin's place at the top right of a view's own window not yet looked at (pictures show the views inside the main window) |
| [Run starting in Auto](features/triggers.md#basics) | Checked by automated tests (also switched off, and that Single is not affected); not yet tried by hand with the scope |
| [An icon rail of your own](overview.md#the-icon-rail) | Automated tests (entries added, removed, moved with the arrows and by dragging, saved in a layout); the tab looked at in a picture. Not tried by hand |
| [The rail's strip and measurements icons](overview.md#showing-less) | Seen in a picture of the window; the switches are those of Settings, checked by automated tests |
| ["% seen" in the status pill](overview.md#the-status-pill) | Checked by an automated test; with the scope and the strip hidden it read as the strip does (6.9 % at 200 µs/div). With the scrollback keeping nothing, not compared on the scope |
| [Zooming the scrollback strip on a stretch](features/history-testing.md#scrollback) | Checked by automated tests; picking the stretch by dragging not yet tried by hand |
| [Search over the scrollback](features/history-testing.md#search) | Checked by automated tests; not yet searched by hand over a long recording with the scope |
| [Searching decoded frames](features/history-testing.md#decoded-frames) | With the scope and the test generator: a UART byte over a continuous recording and an I2C address in captures. The other decoders over stretches by automated tests of the protocol trigger and UART only |
| [Decoded log](features/recording.md#decoded-log) | With the scope and the test generator: NMEA sentences at 9600 baud, 10 in 5 s, in all four formats. Not tried with a real GPS, over hours, or with other protocols than by automated tests |
| [Charge counting](features/recording.md#charge-counting) | Checked against the test generator's voltages (165 mA through an imagined 10 Ω, within 1 %). Not tried with a real shunt, battery or meter, nor over hours |
| [Linear traces and sample marks](features/display.md#sinxx-linear-and-dots) | Seen with the scope and the test generator on fast edges |
| [Split screen](features/display.md#split-screen) | Seen with the scope and the test generator. Dragging in the panes tried with simulated mouse input only |
| [3D spectrogram](features/spectrum.md#in-three-dimensions) | Seen with the demo signal and tried with simulated mouse input. Not yet with the scope, nor by hand |
| [Updating](installation.md#updating) | Not yet from one real release to the next |
| [Bit depth](features/acquisition.md#bit-depth): the quality figures, the limit line and the High resolution bits following the source's depth | Automated tests with simulated 12 and 16-bit converters, and the sound input's 16 bits. **No scope wider than 8 bits has been tried**; the limit line's 6 dB a bit is an estimate |
| [Auto range](features/following-the-signal.md): the range, position and trigger level following the signal | Tested with a simulated converter, and on the scope with the signal generator (eight bench cases, 20 times in a row). Switching it off when a range, position or level is set by hand, or when a scope is too slow, is checked by automated tests only. **Not yet tried by hand** with a real source or a probe pulled off |
| [No frequency of an unsteady signal](features/measurements.md#when-there-is-no-frequency) | Automated tests; serial data with the scope and the test generator. Not yet with a noisy signal from a real circuit |
| [Auto set's crosstalk switch](features/acquisition.md#crosstalk-between-the-channels) | Switching it off was checked by automated tests only |
| [Identify](features/acquisition.md#identify): naming the signals on the inputs | Checked by automated tests on simulated signals (clock, PWM, pulse train, UART, CAN, I2C, SPI, sine, triangle, sawtooth, mains, noise) and on the demo signal; with the scope and the test generator a 1 kHz square (clock, 50 %) and a sine (892 Hz, as the scope's own reading). The pulse-width triggers, 1-Wire and CAN FD only on simulated lines. Not yet on real buses, nor the generator's UART, I2C, CAN or LIN |
| [Modbus, NMEA, AT and MIDI messages](features/decoding.md#messages-modbus-nmea-at-midi) | Checked by automated tests; not yet captured with the scope, nor with a real device |
| [Automatic thresholds](features/decoding.md#thresholds) with spikes | Checked on simulated signals only |
| [Quadrature](features/decoding.md#quadrature-encoder), [PS/2](features/decoding.md#ps2), [Wiegand](features/decoding.md#wiegand) | Checked by automated tests (PS/2 and Wiegand also against sigrok's decoders, on made-up signals); not yet captured with the scope, nor with a real device. PS/2 from the computer to the device only by our own tests |
| [VCD and sigrok export](features/files.md#export) | `.sr` read by `sigrok-cli` 0.7.2; neither opened in PulseView or GTKWave |
| [Trigger hunt](features/triggers.md#trigger-hunt) | With the scope and the test generator: a 1 V spike once a second on a steady 1 V is not found above 2.4 V and is caught at 1.5 V on the first step. Not left running for hours on a real fault |
| [Video trigger](features/triggers.md#video) | Never tried with a video signal; imitation sync pulses did not trigger it |
| [External trigger](features/triggers.md#external) | Not tried with a signal on the multi port |
| [Multi port outputs](features/triggers.md#multi-port) "Pass / fail" and "Level" | Output voltages not measured |
| [Amplification calibration](features/maintenance.md#amplification-from-a-known-voltage) | Not checked against a meter |
| [Burst, modulation and sequences](features/generator.md#mode) | With the test generator: each read back on both channels (bench cases "bursts", "modulations", "sequences"); not used by hand. On the sound output by automated tests only |
| [Signal generator card](features/generator.md) | With the test generator: square, sine, triangle, ramp and pulse read back on both channels (bench case "generator card"); added noise, hum and spikes, pink noise and the phase checked at the generator's firmware. DC, floating, glide and sine above 50 kHz through the card not; the card **not yet used by hand** |
| [Audio tests: Impedance](features/audio-tests.md#impedance) | The maths (impedance from the two channels, the fit of Re, Fs, Qms, Qes, Qts and Vas from a box or an added mass) checked by automated tests on simulated drivers and the window drawn headless and as a picture of a simulated driver. **Never measured on the scope, with a resistor or with a real driver** |
| [Audio tests: Sweep](features/audio-tests.md#sweep) | The deconvolution (response, delay, harmonics by order, THD) checked by automated tests on simulated systems (a gain, a filter, added second and third harmonics) and the sound output's playing of the sweep once, sample for sample; the run's steps on a simulated recording and the window drawn headless. **Never recorded on the scope; the sound output through the system under test not tried** |
| [Audio tests: Multitone](features/audio-tests.md#multitone) | SMPTE, DIN and CCIF IMD, the swept pair, the multitone and the crest-factor noise read on simulated systems with distortion worked out by hand, and the run's steps; the window drawn headless. **Never recorded on the scope; not tried through a system under test** |
| [Sweep generators](features/bode.md#sweep-generators) Siglent SDG, JDS6600, sound output | Not tried with the devices; only the test generator is proven. The sound output: opened through PipeWire and ALSA's null device, **never measured on the scope** |
| [SCPI client](advanced/remote-control.md#asking-another-instrument): raw socket, VXI-11, HiSLIP, [USBTMC](advanced/remote-control.md#usb-instruments); [finding instruments on the LAN](advanced/remote-control.md#finding-instruments-on-the-lan) | The raw socket tried against our own server, here and from a virtual machine; the raw socket and VXI-11 against a mock scope over a virtual machine's network, both ways (waveform blocks included). VXI-11, HiSLIP, the VXI-11 broadcast and the LXI page only against small servers in the automated tests, mDNS against an announcement on this computer; USBTMC only against a simulated instrument in the automated tests (its listing in the source picker only from made-up answers); **no real VXI-11, HiSLIP or USBTMC instrument tried** |
| [Another computer's VDS1022](advanced/network-instruments.md#another-computers-vds1022) | With the demo signal behind the server, here and from a virtual machine. **Not tried with a real scope on the server, nor between two real computers** |
| [Scopes of other makes](advanced/network-instruments.md#scopes-of-other-makes) | The Siglent, Rigol and Hameg drivers of versions up to 0.6.5 were removed |
| [Siglent SDS1000X-E](advanced/network-instruments.md#siglent-sds1000x-e): SDS1104X-E, SDS1204X-E, SDS1102X-E, SDS1202X-E | Against an imitation made from a real SDS1104X-E's recorded answers, on this computer, with four channels and with two. A real SDS1104X-E in short sessions, records of 70K included; **no long stretch of use, and no other of the four models tried** |
| CH3 and CH4 in the decoders, software triggers, math, XY, Bode, logger, decoded log, identify and `.oszi` / WAV files; choosing any two channels for these | Automated tests and the demo with four channels; **no real scope with four channels** |
| [Keys](overview.md#keyboard): holding a number with ↑↓ for that channel's volts/div | Automated tests only |
| FFT of the math trace | Automated tests and the demo signal; not with a real signal |
| [Scopes on the network](advanced/network-instruments.md): the address box, the LAN search, the status | The mock SCPI scope opened from the window by its host alone (raw socket found after HiSLIP and VXI-11 refused), here and over a virtual machine's network both ways; a slow one (400 ms per answer) shown as slow; a host that does not answer, an unknown name and a refused port reported. Frequencies from the rate the scope took. **The LAN search from the window not tried against a real instrument** (none here answers) |
| [Trigger keys](overview.md#keyboard), [slider speed](features/display.md#appearance-and-language), [logarithmic spectrum axis](features/spectrum.md#reading-the-spectrum) | Keys by automated tests, the axis seen in a picture with the demo signal; not yet tried by hand on the scope |
| [Capture on the generator's sync](features/bode.md#options) | Not tried with a sync signal |
| [CAN FD](features/decoding.md#can-and-can-fd) | Checked on a recorded capture of a real bus, not captured with this scope |
| [USB full speed](features/decoding.md#usb) | Checked on a recorded capture of a real bus, not captured with this scope |
| [Magnetic stripe](features/decoding.md#magnetic-stripe) read head | Checked on recordings and the test generator, not with a head on this scope |
| [One-wire link split](features/decoding.md#one-wire-links-read-from-both-ends) | Tried with two separate signals, not with a real shared wire |
| [Sound input and sound output](features/files.md#sound-input) | Tried only with silent devices |
