# Calibration and checks

[Manual](../README.md) › Calibration and checks

| Task | When |
| --- | --- |
| [Probe compensation](#probe-compensation) | With every new probe, or when moving a probe to another scope or channel |
| [Self-test](#self-test) | To check the scope's inputs |
| [Self-calibration](#self-calibration) | When the 0 V line sits off its place |
| [Amplification](#amplification-from-a-known-voltage) | When voltages read wrong against a good meter |

## Probe compensation

![The probe compensation window, with a square wave from the test generator standing in for the probe output.](../images/probe-compensation.png)

A ×10 probe has a small adjustment that must match the scope's input. Set wrong, it
rounds or exaggerates the edges and makes high frequencies read wrong.

1. Open **Probe compensation…** in the tool rail or the Tools menu.
2. Set the probe and its channel to ×10, and clip the probe to the scope's probe output
   (about 1 kHz).
3. Show a few periods ("Auto set" does).
4. Turn the small screw on the probe or its plug a little either way and watch.

The helper reads the level shortly after each edge against the level just before the
next one:

| It says | Corners look |
| --- | --- |
| Under-compensated | Rounded |
| Over-compensated | Peaked |
| Compensated | Square, within 1 % of the step |

It also says whether your last turn made things better or worse. Which way to turn
differs between probes.

## Self-test

With **nothing connected** to the inputs, or both held at 0 V: **Tools** → **Self-test…**,
`ownoscope --selftest` or the remote command `:SELFtest?`. It takes about half a minute
and puts your settings back; it changes nothing.

For every range of both channels (DC, ×1) it reads where 0 V appears and how much noise
there is. A range **fails** if its zero is more than 3 converter counts off (25 counts
are a division), or its noise is above 2 counts RMS (or 1.5 mV RMS where that is more:
at 5 and 10 mV/div the noise of whatever holds the input shows). A zero that is off is
mended by self-calibration.

## Self-calibration

Sets where **0 V** appears, for every range of both channels and wherever the trace is
moved.

1. **Disconnect everything** from both inputs, and let the scope warm up.
2. **Tools** → **Calibration…** (also under **Preferences → Scope connection**), then **Zero line**. It takes
   under a minute.

A signal on an input, or a result far from the factory's, stops it, and nothing is
changed.

The result is kept in your user folder (`calibration-<serial number>.json`) and used for
that scope from then on, **on this computer only**. The scope's own memory is never
written. **Use factory values** deletes your calibration (also the amplification values
below).

From the command line: `ownoscope --calibrate`, and `--calibrate --factory` to go back.

## Amplification, from a known voltage

Sets how much a channel amplifies, so that a known voltage reads right. You need a good
meter; without one, leave this alone.

1. Put a **steady** voltage that you have measured straight on one input, with no ×10
   probe.
2. **Tools** → **Calibration…**, enter the voltage and press **Set amplification** (or
   `ownoscope --calibrate-gain <1|2> <volts>`).
3. The program switches the input to ground and back and adjusts the scope's
   amplification until the voltage reads right, within about 0.5 %, on each range where
   it fills between 1.5 and 4.6 divisions (3.3 V: 1 and 2 V/div).
4. Repeat with other voltages to cover other ranges (together they can cover 7.5 mV to
   23 V).
5. Run the zero line calibration again.

The result says how far the furthest-off of those ranges was before and after; the
**Device log** has a line for each range.

A reading more than 15 % off to begin with is refused. The values are kept in your user
folder (`gain-calibration-<serial number>.json`); nothing is written to the scope.

**Tried on the scope without saving, against its own reading; not yet against a meter.**
Stay within the input's voltage limit.
