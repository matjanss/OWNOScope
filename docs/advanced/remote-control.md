# Remote control (SCPI)

[Manual](../README.md) › Remote control

Other programs can set the scope and read captures over a TCP connection, with text
commands in the style of SCPI, the language many laboratory instruments speak. Use it
for automated tests or to bring measurements into your own software.

## Switching it on

Either with the window: Settings (the gear) → **Computer & remote** → "Listen for SCPI commands over TCP" (off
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
- A scale takes the nearest the scope has. What it has not got (a kind of trigger, a
  coupling, peak detect, the multi port) is refused with an error.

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
| `:CHANnel<n>:DISPlay ON\|OFF` | Channel on or off; `<n>` is 1 to the number of channels the scope has (four on some scopes of other makes) |
| `:CHANnel<n>:SCALe <per div>` | The nearest range is used |
| `:CHANnel<n>:POSition <divisions>` | Place of the 0 V line |
| `:CHANnel<n>:COUPling DC\|AC\|GND` | |
| `:CHANnel<n>:PROBe <ratio>` | |
| `:CHANnel<n>:INVert ON\|OFF` | |
| `:TIMebase:SCALe <s per div>` | |
| `:TIMebase:POSition <0 to 1>` | Where the trigger sits on screen |
| `:ACQuire:MODE SAMPle\|PEAK\|HRESolution` | |
| `:ACQuire:AVERage <n>` | |
| `:ACQuire:HRESolution <n>` | Samples in High resolution's mean: 0 for automatic (up to 16), or 2 to 200 |

### Trigger

| Command | |
| --- | --- |
| `:TRIGger:SOURce CH1\|CH2\|CH3\|CH4\|EXTernal` | With alternate on, says whose settings the commands below change |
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
| `:CAPTure:NEXT? <number>` | For [another OWNO Scope](network-instruments.md#another-computers-vds1022): the newest capture unless it is that number, as one block with all the channels (empty otherwise; up to 0.6.4 the block held two); does not wait |
| `:SETup?`, `:SETup <setup>` | For the same: the scope's whole setup as one word, in volts at the input |

Without a held capture, each query waits for a new capture made with the settings as
they are (or reads the last one when stopped). **To read several values or both
channels from the same capture, send `:CAPTure?` first.**

### Signal generator

The [signal sources](../features/generator.md) can be driven over the same connection. The
source belongs to the connection that chose it (another connection has its own, and a
source the window holds is busy there: one device, one user). Nothing is read from or
written to files, so a sweep takes no [calibration](../features/generator.md) of the source.
The output stays as it is when the connection ends.

| Command | |
| --- | --- |
| `:GENerator:SOURce TEST\|SIGlent\|JDS6600\|SOUNd[,"<port>"]` | Choose the source and where it is (an empty port finds it); its level goes back to the source's usual one. Opened when first needed |
| `:GENerator:SOURce?` | Kind, port and `open` or `closed` |
| `:GENerator:SHAPe SINe\|SQUare\|PULSe\|TRIangle\|RAMP\|RDOWn\|DC\|NOISe\|PINK` | An error where the source has no such shape |
| `:GENerator:FREQuency <hz>`, `:LEVel <v>`, `:OFFSet <v>`, `:DUTY <percent>` | The level is in the source's own unit (volts peak to peak; percent of full scale for the sound output); with the output on, the change goes out at once. Each has a query |
| `:GENerator:OUTPut ON\|OFF` | Put the signal out, or switch the source off; `?` says which. A failed start leaves it off |
| `:GENerator:FIRe` | Start the burst that waits, or make the edge |
| `:GENerator:SWEep:RUN from,to,per decade[,CH<a>,CH<b>]` | A stepped [Bode sweep](../features/bode.md#sweep) with the source's signal (sine unless the shape is square): CH1 to CH2 unless named. It waits until the sweep is over (from seconds to minutes: use a client that waits that long), puts the scope's settings back and switches the source off. With `?` it answers how it went |
| `:GENerator:SWEep:DATA?` | The points of the last sweep: `hz,gain dB,phase degrees` separated by `;` |
| `:GENerator:SWEep:POINts?`, `:GENerator:SWEep:STATus?` | How many points, and how it went |
| `:GENerator:IMPedance:RUN rref,from,to,per decade[,CH<a>,CH<b>]` | The [impedance sweep](../features/audio-tests.md#impedance): a sweep like the one above through the reference resistor `rref` (ohms), CH<a> at the source's side of it (CH1 unless named), CH<b> across the device (CH2). With `?` it answers how it went, ending with the driver parameters (`Re=…,Fs=…,Zmax=…,Qms=…,Qes=…,Qts=…`) or that there is no resonance peak to read them from |
| `:GENerator:IMPedance:DATA?` | The points of the last impedance sweep: `hz,ohms,phase degrees` separated by `;` |
| `:GENerator:IMPedance:RESult?` | The parameters of that curve as a driver in free air, or `none` |
| `:GENerator:ESS:RUN from,to,seconds[,gate ms[,highest harmonic[,CH<input>]]]` | An [exponential sine sweep](../features/audio-tests.md#sweep): the sound output (`:GENerator:SOURce SOUNd`; any other source is refused) plays it once at the held level and the scope records it on one channel (CH1 unless named). It waits until it is over (about the sweep's length plus ten seconds), puts the scope's settings back and switches the source off. With `?` it answers the delay and the response and THD at 1 kHz. The recording passes through a file of the temporary folder, removed after |
| `:GENerator:ESS:DATA?` | The last sweep's rows separated by `;`: `hz,response dB,H2 dB,H3 dB,…,THD per cent` (the harmonics are in dB against the fundamental; empty where there is none) |
| `:GENerator:TONes:RUN kind[,seconds[,CH<input>[,from,to[,count[,spacing]]]]]` | A [distortion test signal](../features/audio-tests.md#multitone) played once by the sound output (`:GENerator:SOURce SOUNd`) and recorded on one channel, as the sweep is. `kind` is SMPTE, DIN, CCIF, SWEPT, MULTITONE or NOISE; `from,to` is the band of the multitone and the noise or the pair's middle of the swept test; `count` is tones (multitone) or steps (swept) an octave, or the noise's crest factor in dB; `spacing` the swept pair's. With `?` it answers the figures (IMD, crest factors, flatness) |
| `:GENerator:TONes:STAT?` | The last test's figures, or `none` |
| `:GENerator:TONes:DATA?` | The last test's rows separated by `;`: `series,hz,value` (the spectrum, tones and products in dB, then `product …` and `figure …` rows) |
| `:GENerator:ESS:STATus?` | The summary of the last sweep, or `none` |

### Pass or fail (the mask test)

| Command | |
| --- | --- |
| `:MASK:CREate CH<n>[,<time>,<level>]` | Limits around a new capture of that channel, with room to either side and above and below in divisions (0.2 and 0.4 unless given), in place of that channel's limits. A mask made in the [mask test](../features/history-testing.md#mask-test) window counts the same |
| `:MASK:STATe ON\|OFF` | Judge captures, counted afresh; an error when there is no mask |
| `:MASK:STATe?` | `1` while captures are judged |
| `:MASK:RESult?` | `PASS` or `FAIL` for the last capture judged, `NONE` before one |
| `:MASK:COUNt?` | Passed and failed captures, as `12,0` |
| `:MASK:CLEar` | Counts back to zero |

Only triggered captures are judged. For go/no-go testing of one board at a time:

    :MASK:STATe ON
    :SINGle
    :CAPTure? 5
    :MASK:RESult?

With `:MULTi:MODE PFAil` the multi port goes high on a failure too. On fast edges that
ring, give the mask more room above and below (`:MASK:CREate CH1,0.2,1`): the overshoot
falls on a sample in some captures and between samples in others, and a tight mask then
fails good boards now and then.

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
    ownoscope --scpi-query scpi:hislip:192.168.1.20 "*IDN?"
    ownoscope --scpi-query TCPIP0::192.168.1.20::inst0::INSTR "*IDN?"
    ownoscope --scpi-query /dev/ttyUSB0:9600 "*IDN?"
    ownoscope --scpi-query USB0::0x1AB1::0x04CE::DS1ZA0000000::INSTR "*IDN?"

The address is one of these:

| Address | How |
| --- | --- |
| `192.168.1.20`, `scope.lan:5555`, `scpi:tcp:192.168.1.20:5025` | A raw socket (port 5025 unless another is given) |
| `scpi:vxi11:192.168.1.20` (device `inst0`), `scpi:vxi11:192.168.1.20:gpib0,5`; `scpi:vxi11:192.168.1.20:1111:inst0` where its port mapper is not on port 111 | VXI-11 |
| `scpi:hislip:192.168.1.20` (device `hislip0`, port 4880), `scpi:hislip:host:4881:hislip0` | HiSLIP |
| `/dev/ttyUSB0:9600`, `COM3` | A serial port with its speed (9600 without one) |
| `scpi:usbtmc:1ab1:04ce` (any with these USB ids), `scpi:usbtmc:1ab1:04ce:DS1ZA0000000` (with its serial number) | An instrument plugged in by USB (USBTMC); see [USB instruments](#usb-instruments) |
| `/dev/usbtmc0` | On Linux, a USBTMC device file of the kernel's own driver |

VISA resource names, as instruments show them on their LAN page or screen, are taken
too: `TCPIP0::192.168.1.20::inst0::INSTR` (VXI-11),
`TCPIP0::192.168.1.20::hislip0::INSTR` (HiSLIP), `TCPIP0::192.168.1.20::5025::SOCKET`
(raw socket), `ASRL/dev/ttyUSB0::INSTR` (serial),
`USB0::0x1AB1::0x04CE::DS1ZA0000000::INSTR` (USBTMC). An IPv6 address stands in brackets:
`[fe80::1]:5025`, `scpi:vxi11:[fe80::1]`.

## USB instruments

> **Not yet verified:** USBTMC has only been tried against a simulated instrument, on no real
> one. See [what has been tested](../about.md#functions-not-fully-proven).

Instruments that take SCPI over USB use the USB Test and Measurement Class (USBTMC).
`ownoscope --list-devices` lists those plugged in, with their connection strings:

    scpi:usbtmc:1ab1:04ce:DS1ZA0000000  Rigol Technologies DS1000Z Series (USB488)

The program talks to them itself, on every system; no VISA library is needed. What each
system asks for first is in [Installation](../installation.md#usb-instruments-usbtmc):
on Linux a udev rule for the instrument (the kernel's own `usbtmc` driver is set aside
while the program holds it; `/dev/usbtmc0` still works as an address of its own, through
that driver), on Windows the WinUSB driver.

USBTMC has been tried only against a simulated instrument in the automated tests, not
yet against a real one.

## Finding instruments on the LAN

    ownoscope --list-devices --network

lists the scopes on this computer, then searches the LAN for three seconds: instruments
that announce themselves over mDNS (`_scpi-raw._tcp`, `_hislip._tcp`, `_lxi._tcp`, as
LXI instruments do) and those whose port mapper answers the VXI-11 broadcast. Maker and
model come from the announcement, the instrument's LXI identification page (which also
lists its other addresses) or `*IDN?`. Each line gives a connection string for
`--scpi-query`:

    scpi:hislip:192.168.1.20:hislip0  Rigol DS1104Z DS1ZA0000000 (LXI page)
    scpi:vxi11:192.168.1.20:inst0  Rigol DS1104Z DS1ZA0000000 (VXI-11 broadcast)

A firewall on this computer may block the answers (UDP from port 111 and 5353). The
broadcast reaches only the instrument's own network segment; a router does not pass it
on. Commands with a `?` wait for their answer; a block (`#…`) is shown by
its length and first bytes, a long answer cut short. At the end the instrument's error
queue (`SYST:ERR?`) is read out. A connection that drops is opened again once.
