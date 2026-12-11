# Information on scopes on the LAN

A first, simple script that gathers what is needed to write a driver for an oscilloscope
on the network (the first one wanted: a Siglent SDS2104X). It has questions for Siglent,
Rigol, Keysight/Agilent, Tektronix, Rohde & Schwarz/Hameg and LeCroy; an instrument of
another maker gets a few that tell which kind of commands it knows. Run it on a computer in the
same network as the scope and send back the text file it writes.

It uses OWNO Scope 0.6.2 or later and what Linux or Windows has already. It **only asks
questions**, except in the second round below: no setting of the instrument is changed. A scope may show a remote-control
mark or a note about an unknown command while it runs.

## Before you start

- Switch the scope on, with its network cable in.
- Look up its IP address on the scope (Utility menu, I/O or LAN) and note it.
- Have OWNO Scope 0.6.2 or later. The script finds it if it is installed, or if the program
  (`ownoscope`, `ownoscope.exe`) is in the folder with the script. The script still works
  without it, with less to tell.
- Close other programs that talk to the scope (EasyScopeX, a web page of the scope).

## Linux

    bash scope-info.sh 192.168.1.50

## Windows

In PowerShell, in the folder with the script:

    powershell -ExecutionPolicy Bypass -File .\scope-info.ps1 192.168.1.50

If Windows asks whether `ownoscope` may use the network, allow it for private networks:
without that the search finds nothing.

Put your scope's address in place of `192.168.1.50`. Without an address the script only
searches the network, and many scopes do not announce themselves. It takes a few
minutes: each question the scope does not know is waited for.

## Second round: a known signal

This one **changes settings**, and puts back every one it changed, also when stopped with
Ctrl-C. A setting whose value it cannot read is left alone. Written for Siglent, Rigol
and Hameg / Rohde & Schwarz; not tried on a real instrument yet.

**This is the round that helps most now** (script version 4, said at the top of the
report). It asks what the scope says it is doing while it is armed, forced and stopped,
once with no trigger and once with one. Besides that:

- **Siglent**: whether it multiplies the trigger level by the probe factor, and whether it
  lets both channels be off. Two logs showed how an SDS1104X-E and an SDS1204X-E stalled.
- **Rigol**: whether it takes a trigger on a channel that is hidden, and what it sends of a
  screen that was only partly filled (at 200 ms/div). It is not asked for its errors: a
  DS1104Z stopped answering after that.
- **Hameg / Rohde & Schwarz**: what `STOP`, `COMPlete` and `BREak` stand for, and which way
  the offset counts. No program of ours has had a capture from one yet.

Expect the trace to stop, start and go blank for a moment. It takes a few minutes.

Connect CH1's probe, switched to 10X, to the scope's probe compensation output (on a
Hameg, also set CH1's probe factor to 10X), then:

    bash scope-info.sh --signal 192.168.1.50

or on Windows

    powershell -ExecutionPolicy Bypass -File .\scope-info.ps1 -Signal 192.168.1.50

It waits for Enter before it touches anything.

Before you start it:

- **Save your setup** on the scope (its Save / Recall menu), so that you can recall it
  afterwards. The script puts settings back itself, but it has never run on a real
  instrument, and a lost connection or a closed window stops it from doing so.
- **Save any trace you want to keep.** New captures replace what is on the screen, also
  when the scope was stopped, and that is not put back.

It changes CH1 (on, DC, 1 V/div, probe factor 10X on Siglent and Rigol, offset), the
timebase and delay, an edge trigger on CH1, and how samples are sent. CH2 is also switched
off and on, and is the trigger's source for a moment on a Rigol or Hameg; on a Siglent its
coupling is set. The other channels are not set, but the
timebase and trigger are theirs too. A Siglent is left running in Auto, whatever it did
before.

## Options

| Linux | Windows | |
|---|---|---|
| `--ownoscope PATH` | `-Ownoscope PATH` | where the program is |
| `--out FILE` | `-Out FILE` | the report's name (default `scope-info-<date>-<time>.txt`) |
| `--waveform` | `-Waveform` | also fetch CH1's samples; run this once too, with a signal on CH1 |
| `--sweep` | `-Sweep` | also try ports 111, 5025, 5555, 4000 and 3000 of every address in this computer's /24 networks; only on your own network or with its owner's permission |
| `--signal` | `-Signal` | the second round above |
| `--all` | `-All` | ask every maker's questions, whatever the instrument says it is (slow; not on a Rigol, whose network port can hang after a question it does not know) |

The questions of the first round have been answered by six owners' scopes (Siglent, Rigol,
Hameg); the second round by none yet. The Windows script
was tried with PowerShell 7 on Linux, not with the 5.1 that comes with Windows: if it stops with an error, send that too. An instrument that is not a scope (a generator, a meter) is asked too and
leaves most of them unanswered.

## What is in the report

Plain text: this computer's system and IPv4 addresses, what the search found, and for
each instrument its address, MAC address, open ports, `*IDN?` answer over each transport,
LXI identification page, the answers to the questions for its maker, and where there is
one the start of the waveform's description. It holds **IP and MAC addresses and serial
numbers**: read it before sending it on, and send it directly rather than posting it.
