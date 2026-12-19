# Scopes on the network

Besides the VDS1022 on USB, the window can open a scope that is reached by SCPI
messages: over the LAN (a raw socket, VXI-11 or HiSLIP), a serial line or USBTMC. Each
make needs a driver in the program: the VDS1022 (USB), [another OWNO Scope with
one](#another-computers-vds1022), the [Siglent SDS1000X-E](#siglent-sds1000x-e)
below and the program's own mock SCPI scope (for development). An instrument without a
driver is reached and asked what it is, and the status says that it is not supported yet.

![How the program reaches a network instrument: four ways in, one question (*IDN?), the driver that claims the answer.](../images/network-instruments.svg)

## Scopes of other makes

> **Not yet verified:** USBTMC has only been tried against a simulated instrument, HiSLIP and
> VXI-11 only against small test servers, and finding instruments on a LAN against none. See
> [what has been tested](../about.md#functions-not-fully-proven).

Versions up to 0.6.5 had drivers for Siglent, Rigol DS1000Z and Hameg HMO scopes, written
from the makers' programming guides. They stalled on the Siglents they were tried on, and
were removed. New drivers are written one scope at a time, from what a real one is seen to
do: the [Siglent SDS1000X-E](#siglent-sds1000x-e) is the first. Any other scope is asked what
it is, and the status says that it is not supported yet.

## Siglent SDS1000X-E

**SDS1104X-E, SDS1204X-E** (four channels), **SDS1102X-E, SDS1202X-E** (two channels).

> **For testing only: tried on a real SDS1104X-E in short sessions, and on none of the
> others.** The driver is written from the recorded answers of an SDS1104X-E (firmware
> 8.1.6.1.35R2). Siglent's programming guide gives the other three models the same commands,
> so they are taken too, with as many channels as their name says. Other firmwares are taken
> too. Please [report](#reporting-a-scope-that-does-not-work) how it goes.

Type its address with the port, `192.168.1.20:5025`. Only this raw socket is used so far;
VXI-11, HiSLIP and USB are not. Close other programs that talk to the scope.

| | |
| --- | --- |
| Channels | Four or two, by the model, with volts/div, position, coupling (DC, AC, GND) and, behind the card's dots, the scope's own 20 MHz **Bandwidth limit** |
| Timebase | 5 ns to 20 s per division |
| Trigger | Edge on any channel: level, slope, position, holdoff. Auto, Normal and Single. The program's own [software triggers](../features/triggers.md) work on what is captured |
| Record | 70K or 7K samples, chosen in **Settings → Scope connection → Record length**: 50,000 or 5000 points across the screen, fewer at the fast timebases (the scope samples at 500 MS/s at most). The memory depths of the two-channel models are taken to be as the SDS1104X-E's: not seen |
| Not there | Other trigger types of the scope, peak detect, roll mode, gapless recording. The scrollback holds the captures, with the gaps between them |

- **The probe factor is the scope's.** On connecting, the program takes over the factors set
  on the scope; a change in the program changes them there.
- On connecting, the program's other settings are sent to the scope. A range, position or
  timebase changed on the scope's own panel is followed at the next capture.
- **Captures come at most twice a second.** The scope was seen to hang, so that it had to be
  switched off, when waveforms were read quickly one after another. **Settings → Scope
  connection → Pause between waveforms** (0.5 s) can be lowered at your own risk.
- **Record length** (70K): longer records show more detail when zoomed in, decode faster
  serial buses and give the spectrum more to work on. With long records the scope was also
  seen to hang more readily: if it does, choose 7K. The scrollback then holds about ten
  times as many captures.
- Each channel is read by itself, with the same pause. **With several channels on in Auto or
  Normal, they can come from different triggers.** Use **Single** where the channels must
  belong together: it reads them all from one capture.
- If the status says that the scope stopped answering, switch it off and on: nothing sent
  over the network brings it back. The program then connects again by itself.

## Reporting a scope that does not work

The first time one of these scopes is connected, the program asks whether to log what is
said to it. **Log it** switches the log on and connects again, so that it holds
everything. Later, switch on **Settings → Scope connection → Log what is said to network
instruments** (or start with `--scpi-log file.txt`), connect, change a setting or two, let it capture
for a few seconds, and send the file with your report: the maker, model and firmware,
what you did, and what the program and the scope's screen showed. The file's path is
shown under the switch.

The log holds every command and answer, and the first few waveforms after each change of
settings in full. It also holds the scope's **serial number and network address**:
remove them first if you would rather not send them. It stops growing at 20 MB, and
starts afresh each time the program starts.

## Another computer's VDS1022

The scope plugged into one computer can be worked from another.

1. On the computer with the scope, switch on remote control that lets other computers
   in: Settings → **Computer & remote**, or `ownoscope --scpi --allow-network`.
2. On the other computer, type the first one's address into the box (below).

Both need version 0.6.2 or later. From then on:

- Ranges, positions, coupling, timebase, trigger (every kind), Run, Single and Force
  act on the scope there. A change made there shows here within a second.
- The probe factor, inversion, current display, filters, averaging, math, readings and
  decoders are each computer's own: samples cross the network as the inputs saw them.
- **Stop** only stops this side; the scope there is left running.
- There is no roll mode, gapless recording or scrollback, frequency counter, multi port
  or calibration over the network, and captures come as fast as the network carries
  them.

> There is no password: do this only on a network you trust.

## Choosing it

**Settings → Scope connection → Scope only.** The box below it says which scope to
open. Type into it and press Enter, or pick from the list behind its arrow:

| Typed | Opens |
| --- | --- |
| `192.168.1.20`, `scope.lan` | That host, by whichever way it answers: HiSLIP, VXI-11, then a raw socket on port 5025 or 5555 (all are asked at once; a Rigol's raw socket comes first, as its VXI-11 stalls; saved as `scpi:lan:192.168.1.20`) |
| `192.168.1.20:5555` | A raw socket on that port |
| `scpi:hislip:192.168.1.20`, `scpi:vxi11:192.168.1.20`, `TCPIP0::192.168.1.20::inst0::INSTR` | Exactly this transport; every address of [Asking another instrument](remote-control.md#asking-another-instrument) is taken |
| `/dev/ttyUSB0:115200`, `COM3` | A serial line |
| empty | Any scope |

The setting is saved as a connection string, so the program opens the same instrument
again when it starts.

**Search the LAN** looks for three seconds for instruments that announce themselves
(mDNS, the VXI-11 broadcast, their LXI page; see
[Finding instruments on the LAN](remote-control.md#finding-instruments-on-the-lan)).
What it finds goes into the box's list, below a line, those with a driver first; the
others are marked "no driver". An instrument that does not announce itself is still
opened by typing its address.

USBTMC instruments plugged in (SCPI over USB, see
[USB instruments](remote-control.md#usb-instruments)) are in the list by themselves, below
the same line, by maker and model: each is asked `*IDN?` once when it is plugged in, and
marked "no driver" where the program has none for it. Where the system's own driver or
another program holds the instrument, it is not taken from them just to ask: it is
listed by the name it gives on the USB bus, and asked when it is chosen. Neither the
instrument that is open nor the one chosen is asked behind its back.

## What the status says

| Status | Meaning |
| --- | --- |
| Connecting to scpi:lan:192.168.1.20… | It is being asked what it is (`*IDN?`). This can take a few seconds; the window works on meanwhile, and choosing another source or quitting does not wait |
| … no such host on the network | The name is not known: check the spelling, or type its number |
| … did not answer: wrong address, switched off, or a firewall in the way | Nothing answered within 3 s |
| … refused the connection / is there, but takes none of HiSLIP (4880), VXI-11 or a raw socket (5025, 5555): give its port | The host is there, but nothing listens on those ports: type the address with its port or transport |
| … is a *maker model*, which is not supported yet: the program has no driver for it | It answered, but the program cannot drive it |
| … stopped answering … | A Siglent that hangs: [switch it off and on](#siglent-sds1000x-e) |
| Mock SCPI scope 2.000 MS/s … slow: 2.4 s per capture | Connected; over a slow network or line each capture takes this long (shown in Auto mode, where the wait is not for a trigger) |

An address that failed is asked again every 1.5 s, so a scope that is switched on
later is found by itself. **Reconnect** closes the connection and opens it again.

## The rate and the record

A scope may round the sample rate asked for to one of its own: the status shows the
rate it took, and times and frequencies go by it. Where its record is shorter than the
screen at the timebase chosen, the screen says how much of it the record fills
("The scope's record fills 25 % of the screen"); the rest stays empty. Record lengths
and the timebase list from the scope itself are planned.

## Trying it without an instrument

A development build has a mock SCPI scope (`cargo build --release --features mock`,
see [Development](../development.md#the-mock-scpi-scope-and-its-reference-driver)):

    ownoscope --mock-scpi-scope --allow-network --delay 400

On another computer, type the first one's address into the box. `--delay` makes it a
slow instrument.
