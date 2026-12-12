# Remote test of a Siglent SDS1104X-E: plan

Matti is adding support for Siglent SDS1000X-E oscilloscopes to OWNO Scope, his
open-source oscilloscope program (https://github.com/matjanss/OWNOScope). The code was
written from manuals and from logs of other owners' scopes, and never run on a scope here.
He would like to try it on your scope over the internet. An AI assistant (Claude) runs the
tests from Matti's computer, and Matti is watching along.

This page says what we ask of you, what will be done to your scope, what we will not do,
and how to stop at any time.

## In short

- **What we do:** talk to the scope over the network with ordinary SCPI text commands (the
  same kind any lab software sends), read its state, change its settings one at a time, and
  fetch the waveforms it shows.
- **What it takes:** about 2 hours, almost all of it waiting. You need to be near the scope
  for the first 10 minutes and again at the end; in between you can leave it.
- **What can go wrong:** the scope stops answering on the network until it is switched off
  and on again. Nothing is damaged by that. Its screen will show changing settings while we
  test.
- **Stopping:** pull the network cable, close the port forward, or tell Matti. All are safe.

## What we ask you to prepare

1. **Network.** On the scope: Utility > I/O > LAN. Note its IP address and check that the
   socket server is on (port 5025). On the router: forward one TCP port from the internet to
   the scope's port 5025, **allowing only Matti's public IP address** if the router can do
   that (Matti will send it). A VPN such as Tailscale, or an SSH tunnel, is better still: then
   no port is open to the internet. SCPI has no password, so without such a limit anyone who
   finds the port could change the scope's settings.
2. **Check the forward.** From a computer outside your network, `nc <your-public-ip> <port>`
   then typing `*IDN?` and Enter should answer with `Siglent Technologies,SDS1104X-E,...`.
   Matti can do this check.
3. **Nothing else on the scope.** Close the scope's web page, EasyScope or any other program
   that uses it. Two programs at once make it busy.
4. **Your settings.** If you care about the present setup, save it to a USB stick (Save/Recall)
   or note it. We put the main settings back at the end, but a saved copy is safer.
5. **A signal.** Connect a probe from CH1 to the scope's own probe compensation terminal
   (the 1 kHz square wave near the screen). Set the probe's switch to x10 and the scope's
   channel probe setting to match (the default). Send us the scope's firmware version
   (Utility > System > System Info).
6. **Later (optional, step 7):** a second probe for CH2, CH3 and CH4, moved from one channel
   to the next when we ask.

## What we will do, in order

Each step is tried alone and its answer checked before the next one starts. Everything sent
and received is written to a log file, which Matti can show you.

**1. Connect and identify (nothing is changed).** Open the connection, ask `*IDN?`, and read
the model, firmware and the number of channels. Ask the scope which command set it knows.

**2. Read its present state (nothing is changed).** Ask for each channel's on/off, volts per
division, offset, coupling and probe setting, the timebase and its delay, the trigger and
its mode, and the memory depth and sample rate. This checks that we read numbers correctly.

**3. Look at the screen's waveform (nothing is changed).** Fetch the waveform of CH1 and
check it against what the scope itself measures: a 1 kHz square wave of the known size, the
right scale in volts, the right time per sample, and the right number of samples.

**4. Change settings, one at a time, reading each back.** Channel on and off, volts per
division, offset, coupling (DC and AC; GND is left alone), probe factor, invert, timebase
(several steps), memory depth, trigger source, slope, mode and level. After each change we
ask the scope what it now has and compare it with what we sent. Anything it does not accept
is noted, not repeated.

**5. Captures and triggers.** Run, stop and single captures; auto, normal and single trigger
modes; a forced trigger; the trigger level inside the screen; trigger delay in both
directions (to find which sign is which); a capture at slow timebases. This is what stalled
on the earlier logs, so it is tried with the most care: one command at a time, waiting for
the scope's answer each time. We never send a second single-trigger request while it waits,
and nothing the scope does not document.

**6. The program's own functions.** With the scope as its source, OWNO Scope's window or
command line runs: auto set, the trace display, the measurements, and a stretch of
continuous captures to see that it keeps up over the internet.

**7. Four channels (optional).** Switch on CH2, CH3 and CH4 in turn with the probe on each,
and check every channel's waveform and scale. This is the first test of the new four-channel
code on a real scope.

**8. Finish.** Put channels, scales, offsets, timebase and trigger back to what they were in
step 2, set the scope running again, make sure the front panel is not locked, and close the
connection.

## How the tests are run and judged

- **Tools.** Only OWNO Scope's own command line, run on Matti's computer, over the raw socket
  (`scpi:tcp:<address>:<port>`): `--probe` to connect and read, `--scpi-log` to write down
  every command and answer with its time, `--autoset` and the window (with
  `OWNOSCOPE_LIVE=1` and `OWNOSCOPE_SOURCE=<address>`) for step 6, and `--screenshot` for
  pictures of the program's window. No other software touches the scope.
- **One command at a time.** The program waits for each answer (with a long timeout, because
  of the internet's delay) before the next, and asks the scope's error queue after setting
  changes. A command that gets no answer is not repeated: the test stops and Matti is told.
- **Pass or fail.** A setting passes when the scope reads back what was sent (to the
  precision it keeps). A waveform passes when its scale, frequency and size agree with the
  probe compensation signal and with the scope's own measurement of it.
- **Where the scope's screen is needed.** The assistant cannot see it. Two checks need a
  look: which way the trigger delay moves the trace, and that the settings shown match what
  we sent. We will ask for a photo or a description at those moments, and you can answer
  later. Nothing waits on it.
- **Afterwards.** The log is cleaned (address and serial number removed) and kept as a test
  file in the project, so that later versions of the program are checked against this scope's
  real answers without needing it. Matti will show you the file before it is published.

## What we will not do

- No calibration (`CAL`), no factory reset (`*RST`), no firmware update.
- No change to the network settings, no saved or recalled setups, no files written to or
  read from the scope's storage.
- No commands outside the scope's manual for this model (apart from those listed above
  under the program's own functions).
- Nothing that needs an input signal above the scope's limits. The only signals are the
  probe compensation output and whatever you connect for step 7.

## What we need back from you

- The address and port (sent privately to Matti, not published).
- The firmware version, and anything on the screen that looks unusual: a changed setup, an
  error message, or the scope locking up.
- When you can be at the scope. It does not have to be a long time, but a power switch within
  reach for the first and last minutes helps.

If the scope stops answering, switch it off and on again. Tell Matti, so that he can note what
caused it. A log of the traffic up to that point is the most useful thing that can come out of
the test.

Thank you!
