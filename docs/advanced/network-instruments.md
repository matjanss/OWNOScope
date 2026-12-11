# Scopes on the network

Besides the VDS1022 on USB, the window can open a scope that is reached by SCPI
messages: over the LAN (a raw socket, VXI-11 or HiSLIP), a serial line or USBTMC. Each
make needs a driver in the program: the VDS1022 (USB), [another OWNO Scope with
one](#another-computers-vds1022), the [scopes of other makes](#scopes-of-other-makes)
below and the program's own mock SCPI scope (for development). An instrument without a
driver is reached and asked what it is, and the status says that there is no driver for
it.

## Scopes of other makes

> **Experimental, and not yet tried on a single real scope.** The drivers are written
> from the makers' programming guides and from what owners' scopes answered. Expect
> something to be wrong, and do not trust a reading before you have compared it with
> the scope's own screen.
>
> **The program overwrites the scope's settings** with its own when it connects. Save
> your setup on the scope first.

| Scope | Heard from an owner | Notes |
| --- | --- | --- |
| Siglent SDS1000X-E (SDS1104X-E, SDS1202X-E, …) | SDS1104X-E | |
| Siglent SDS2000X without "Plus" or "HD" (SDS2104X, …) | none | Taken to speak as the SDS1000X-E does, which is a guess |
| Siglent SDS2000X Plus | SDS2504X Plus | A capture takes about a second: these lose commands sent faster |
| Siglent SDS800X HD | SDS814X HD (no waveform in the report) | 8 of its 12 bits are fetched |
| Siglent SDS1000X HD, SDS2000X HD, SDS3000X HD, SDS5000X, SDS6000, SDS7000 | none | By the programming guide only |
| Rigol DS1000Z and MSO1000Z (DS1104Z, DS1054Z, …) | DS1104Z | A raw socket is on port 5555; VXI-11 works too |
| Hameg / Rohde & Schwarz HMO (HMO3054, …) | HMO3054 | Which way the trigger position counts is a guess from the manual |

**None of these has been tried with the program.** "Heard from" means that an owner sent
what the scope answers to questions.

What the drivers do: CH1 and CH2 with the program's volts per division and timebases
(down to 5 µs/div), DC, AC and ground coupling, the edge trigger, Auto, Normal, Single
and Force. Not yet: CH3 and CH4, other triggers, holdoff, peak detect (set the
acquisition to Sample), roll mode, recording, and changes made on the scope's own panel.
A setting the driver has not got is named in the status; choose another and it goes on.

On the newer Siglents (the rows from SDS2000X Plus to SDS7000) the program also sets the
**memory depth** to 10k points, so that a screen is quickly fetched, switches sequence
mode and channel inversion off and the units to volts. Where a model has no 10k depth,
it keeps its own and the program takes every so many points of it. If the trigger
position moves the wrong way there, report it: which way it counts is a guess.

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
| `192.168.1.20`, `scope.lan` | That host, by whichever way it answers: HiSLIP, VXI-11, then a raw socket on port 5025 (all three are asked at once; saved as `scpi:lan:192.168.1.20`) |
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
| … refused the connection / is there, but takes none of HiSLIP (4880), VXI-11 or a raw socket (5025): give its port | The host is there, but nothing listens on those ports: type the address with its port or transport |
| … is a *maker model*, which this program has no driver for | It answered, but the program cannot drive it |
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
