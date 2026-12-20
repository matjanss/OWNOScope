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

### Probes with several screws

Fast probes (100 MHz and up) have a screw at the plug for the flat top and others at the
probe's head or box for the knee and the first edge. Choose **Several** under *Trimmers*
and set the screws in order, one at a time (the numbers 1, 2, 3):

| Screw | Acts on | Turn until |
| --- | --- | --- |
| 1, low frequency (at the plug) | The top after the edge | It is flat, without slope or sag |
| 2, mid (the knee) | The bend after the edge | It is round, without bump or lag |
| 3, high frequency (head or box) | The first edge | It is sharp, without overshoot or ringing |

The names differ between makers, so go by what the screw does to the wave. Screws 2 and 3
are judged from the **odd harmonics** of the 1 kHz square (1st, 3rd, 5th …): a square
wave has them at 1/n of the first, and the part of the response a screw changes shows as
the harmonics of its band being too weak (rounded) or too strong (peaked). Each screw has
its verdict, "better or worse", and a picture of the edge with the ideal one in grey.

The scope must be able to see it. A scope that samples below 500 MS/s (the VDS1022 at
100 MS/s) offers screw 1 only, and the window says so. The timebase must also show enough
samples across the edge of the screw being set: choose a faster one if the window asks.
The square wave should be about 50 % duty (the probe output is).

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
2. **Tools** → **Calibration…** (also under **Settings → Scope connection**), then **Zero line**. It takes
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
