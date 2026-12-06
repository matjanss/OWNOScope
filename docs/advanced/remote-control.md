# Remote control (SCPI)

[Manual](../README.md) › Remote control

Other programs can set the scope and read captures over a TCP connection, with text
commands in the style of SCPI, the language many laboratory instruments speak. Use it
for automated tests or to bring measurements into your own software.

## Switching it on

Either with the window: Preferences (the gear) → **Computer & remote** → "Listen for SCPI commands over TCP" (off
unless switched on). Or without one:

    ownoscope --scpi                # port 5025, this computer only
    ownoscope --scpi 6000 --demo    # another port, the demo signal
    ownoscope --scpi --allow-network

> **There is no password.** The program listens only to this computer unless you let
> other computers in; then anyone on the network can set the scope and read its
> captures. Do that only on a network you trust.

Commands cannot read or write files, and a setup file cannot switch remote control on.

## A first session

With `ownoscope --scpi --demo` running, connect with any tool that opens a TCP
connection, such as `nc 127.0.0.1 5025`:

    *IDN?
    :AUToset?
    :MEASure:FREQuency? CH1
    :MEASure:ALL? CH2

## Rules

- Send one line at a time; several commands may share a line with `;` between them.
- Commands take the short form (the capitals below) or the long one, in any case.
- Numbers may carry a prefix and a unit (`2ms`, `500mV`).
- A command with `?` answers with one line. If it fails, the line is empty and
  `:SYSTem:ERRor?` says why.

## Commands

### General

| Command | |
| --- | --- |
| `*IDN?` | Who it is |
| `*RST` | Default settings |
| `*OPC?` | Wait until settings are in effect |
| `:RUN` `:STOP` `:SINGle` `:FORCe` | As the buttons |
| `:AUToset`, `:AUToset?` | Auto set; with `?` it answers with what it found |
| `:SYSTem:ERRor?` | The oldest error |
| `:SYSTem:SETTings?` | All settings as JSON |
| `:SELFtest?` | The [self-test](../features/maintenance.md#self-test): the verdict, then each range, between `;` (about half a minute) |

### Channels and timebase

| Command | |
| --- | --- |
| `:CHANnel<n>:DISPlay ON\|OFF` | Channel on or off |
| `:CHANnel<n>:SCALe <per div>` | The nearest range is used |
| `:CHANnel<n>:POSition <divisions>` | Place of the 0 V line |
| `:CHANnel<n>:COUPling DC\|AC\|GND` | |
| `:CHANnel<n>:PROBe <ratio>` | |
| `:CHANnel<n>:INVert ON\|OFF` | |
| `:TIMebase:SCALe <s per div>` | |
| `:TIMebase:POSition <0 to 1>` | Where the trigger sits on screen |
| `:ACQuire:MODE SAMPle\|PEAK\|HRESolution` | |
| `:ACQuire:AVERage <n>` | |

### Trigger

| Command | |
| --- | --- |
| `:TRIGger:SOURce CH1\|CH2\|EXTernal` | With alternate on, says whose settings the commands below change |
| `:TRIGger:ALTernate ON\|OFF` | Each channel its own trigger |
| `:TRIGger:MODE AUTO\|NORMal\|SINGle` | |
| `:TRIGger:TYPE EDGE\|PULSe\|SLOPe\|VIDeo` | |
| `:TRIGger:SLOPe POSitive\|NEGative` | |
| `:TRIGger:LEVel <v>[,<v2>]` | The second value is the other level of the slope trigger |
| `:TRIGger:WHEN LONGer\|EQUal\|SHORter` | Pulse and slope |
| `:TRIGger:WIDTh <s>` | Pulse and slope |
| `:TRIGger:HOLDoff <s>` | |
| `:TRIGger:VIDeo:STANdard NTSC\|PAL\|SECam` | |
| `:TRIGger:VIDeo:SYNC LINE\|FIELd\|ODD\|EVEN\|LNUMber` | |
| `:TRIGger:VIDeo:LNUMber <n>` | |
| `:TRIGger:STATus?` | `RUN`, `WAIT` or `STOP` |
| `:MULTi:MODE TRIGger\|PFAil\|LEVel` | The [multi port](../features/triggers.md#multi-port) |
| `:MULTi:LEVel ON\|OFF` | |

### Readings and waveforms

| Command | |
| --- | --- |
| `:CAPTure? [seconds]` | Wait for a new capture and hold it; answers `1`. The queries below read that one until a setting changes or `:CAPTure:RELease` |
| `:MEASure:<reading>? [CH<n>]` | `FREQuency PERiod VPP VMAX VMIN MEAN RMS TOP BASE AMPLitude DUTY NDUTy PWIDth NWIDth RISE FALL OVERshoot PREShoot PHASe CREst PFACtor`; `9.9E37` where there is none |
| `:MEASure:ALL? [CH<n>]` | All readings as `NAME=value` |
| `:MEASure:DELay?` | Delay from CH1 rising to CH2 rising |
| `:WAVeform:SOURce CH<n>` | |
| `:WAVeform:FORMat ASCii\|REAL` | |
| `:WAVeform:PREamble? [CH<n>]` | Samples, seconds between them, time of the first, unit, triggered (0 or 1) |
| `:WAVeform:DATA? [CH<n>]` | The samples on screen: numbers with commas, or with `REAL` a definite-length block of little-endian 32-bit floats |

Without a held capture, each query waits for a new capture made with the settings as
they are (or reads the last one when stopped). **To read several values or both
channels from the same capture, send `:CAPTure?` first.**

## From Python

[examples/remote.py](../../examples/remote.py) shows both remote control and
[MCP](mcp.md), with Python's standard library only:

    python3 examples/remote.py scpi              # auto set, readings, waveforms to CSV
    python3 examples/remote.py mcp --program target/release/ownoscope --demo

## Asking another instrument

The program also speaks SCPI the other way round, as a client. `--scpi-query` sends
commands to an instrument (or to another OWNO Scope listening with `--scpi`) and
prints what comes back, for trying a connection:

    ownoscope --scpi-query 192.168.1.20 "*IDN?" ":WAV:FORM REAL" ":WAV:DATA? CH1"
    ownoscope --scpi-query /dev/ttyUSB0:9600 "*IDN?"

The address is a host (port 5025), `host:port`, a serial port with its speed (9600
without one; `COM3` on Windows) or, on Linux, a USBTMC device file such as
`/dev/usbtmc0`. Commands with a `?` wait for their answer; a block (`#…`) is shown by
its length and first bytes, a long answer cut short. At the end the instrument's error
queue (`SYST:ERR?`) is read out. A connection that drops is opened again once.
