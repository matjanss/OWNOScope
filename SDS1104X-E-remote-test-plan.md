# Remote survey of a Siglent SDS1104X-E: plan

Matti is adding support for Siglent oscilloscopes to OWNO Scope, his open-source
oscilloscope program (https://github.com/matjanss/OWNOScope). The support that exists was
written from manuals and from logs of other owners' scopes, and it has not worked well. This
time the plan is to **record what your scope really does first, and write the driver from
that**. An AI assistant (Claude) runs the survey from Matti's computer over the internet,
and Matti is watching along.

This page says what we ask of you, what will be done to your scope, what we will not do,
and how to stop at any time.

## In short

- **Several sessions, on different days.** Session 0, a first look: 15 to 30 minutes with you at
  the scope. Session 1, the survey: about 2 to 3 hours, almost all of it waiting; you need to
  be near the scope for the first 10 minutes and again at the end. Then short sessions of
  about 30 minutes, now and then over some weeks, to try the driver as it is built and to ask
  what the survey left open.
- **What we do:** talk to the scope over the network with ordinary SCPI text commands (the
  kind any lab software sends), read its state, change its settings one at a time, and fetch
  waveforms, writing down every answer and how long it took.
- **What can go wrong:** the scope stops answering on the network until it is switched off
  and on again. Nothing is damaged by that. Its screen shows changing settings while we
  work.
- **Stopping:** pull the network cable, close the port forward, or tell Matti. All are safe.

## Where we are (2026-12-13)

Session 0 and most of session 1 were done without you, with the scope as you left it (the
probe on CH1's calibration output): steps 1 to 7 above, every command taken from Siglent's
programming guide, nothing repeated after a silence. The scope never stalled; the settings
were put back afterwards (a few details are in the notes we will send). What is left, and
needs you at the scope:

- **Step 8, the other channels:** the probe moved to CH2, then CH3, then CH4 (about 5 minutes
  each; we tell you when).
- **The screen:** one photo or a description of which way the trace moves for a trigger delay
  of +250 µs and of −250 µs (the data already says which way; this only confirms it), and
  whether the screen shows what we sent (for example 1 ms/div and the trigger level).
- Whether you want the notes and logs (with your address and serial number removed) before
  they are kept.

## What we ask you to prepare (both sessions)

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
   (the square wave near the screen). Set the probe's switch to x10 and the scope's channel
   probe setting to match (the default). Send us the scope's firmware version (Utility >
   System > System Info).
6. **For the four channels (end of the survey):** a probe that can be moved from CH1 to CH2,
   CH3 and CH4 in turn when we ask, or a probe on each.

## Session 0: a first look

The assistant types a few commands by hand (with the plain `nc` program, no OWNO Scope
software): who the scope is, a few questions that only read, and one waveform. We look at how
the scope answers, line by line. Then one setting is sent with the value it already has, and
read back. If anything is odd we stop here.

## Session 1: the survey

The assistant runs a script that sends a long list of commands, one at a time, **from the
least to the most risky**. It waits for each answer, writes everything down with the time,
and **stops at the first command that gets no answer** (nothing is repeated). If the scope
then has to be switched off and on again, the script picks up where it stopped.

**1. Identity (nothing is changed).** `*IDN?`, the options installed, the model, firmware and
number of channels.

**2. Everything the scope will tell (nothing is changed).** Every documented query that only
reads: the channels, volts per division, offset, coupling, probe, timebase, trigger, memory
depth, sample rate, the state it is in. This gives a full picture of its present state.

**3. One waveform (nothing is changed).** Fetch CH1 as it is and keep the raw bytes, with the
queries that describe it. Checked against the signal: a square wave of a known frequency and
size.

**4. What each setting allows.** Each channel's on/off, volts per division, offset, coupling
(DC and AC; GND is left alone), probe factor, invert, every timebase step, the memory depths,
and the trigger's source, slope, mode and level. Each is changed alone, read back, and the
scope's error queue is asked. We record what it accepts, what it rounds, and how long it
takes to settle.

**5. How a capture works.** Run, stop, single, auto and normal, with and without a trigger.
Between steps the scope's state is polled and timed, to see how a new capture is told from an
old one. Raw waveforms are kept at several timebases and memory depths. This is where the
earlier tries stalled, so it is done slowly, and we never send a second single-trigger
request while the scope waits.

**6. The trigger.** Where the trigger level lands in the samples, what the trigger delay does
in both directions (**which way is which**), holdoff, and what a forced trigger does.

**7. Timing.** How long each command takes over the internet, and how many captures a second
the scope gives at each setting.

**8. Four channels.** The same checks with CH2, CH3 and CH4 in turn, with the probe moved to
each.

**9. Finish.** Put channels, scales, offsets, timebase and trigger back to what they were in
step 2, set the scope running, make sure the front panel is not locked, and close the
connection.

Two checks need a look at the scope's screen: which way the trigger delay moves the trace,
and that the settings shown match what we sent. The assistant cannot see it. We will ask for a
photo or a description, and you can answer later. Nothing waits on it.

## Between the sessions

Matti and the assistant study the recording and, where it leaves gaps, ask for a second short
session. Then they write the driver for the SDS1104X-E from the recorded answers, and test it
against a pretend scope made from your scope's recording. The scope is not used then.

## The check sessions

Short sessions to try the driver on your scope, as it grows, and a last one when it is finished: a few settings, triggered captures,
the four channels, and OWNO Scope's own window showing the signal. Anything the survey left
unclear is settled here.

## How the work is done and judged

- **Tools.** For the survey only `nc` and a small stand-alone script, run on Matti's computer,
  over the raw socket. Later, OWNO Scope itself (`scpi:tcp:<address>:<port>`). Every command and answer is written to a log
  file with its time. No other software touches the scope.
- **Pass or fail (the check sessions).** A setting passes when the scope reads back what was sent. A
  waveform passes when its scale, frequency and size agree with the probe compensation signal
  and with what the scope itself measures.
- **Afterwards.** The log is cleaned (address and serial number removed) and kept as a test
  file in the project, so that later versions of the program are checked against your scope's
  real answers without needing it. Matti will show you the file before it is published.

## What we will not do

- No calibration (`CAL`), no factory reset (`*RST`), no firmware update.
- No change to the network settings, no saved or recalled setups, no files written to or
  read from the scope's storage.
- No commands outside the scope's manual for this model.
- Nothing that needs an input signal above the scope's limits. The only signals are the
  probe compensation output and whatever you connect for the four channels.
- No deliberately wrong values that could hang the scope.

## What we need back from you

- The address and port (sent privately to Matti, not published).
- The firmware version, and anything on the screen that looks unusual: a changed setup, an
  error message, or the scope locking up.
- When you can be at the scope. It does not have to be for long, but a power switch within
  reach for the first and last minutes helps.

If the scope stops answering, switch it off and on again and tell Matti. The log up to that
point is the most useful thing that can come out of a hang.

Thank you!
