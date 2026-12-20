# Triggers

[Manual](../README.md) › Triggers

A scope draws one capture after another. Without a trigger each would start at a random
moment and a repeating signal would jump about. The trigger picks a moment in the
signal, such as "CH1 rising through 1.5 V", and places it at the same spot on the
screen every time (the **trigger point**, marked by the triangle above the screen).

## Basics

In the **Regular** tab of the Trigger card. Holdoff, the width of a pulse, the time of a
slope and the video settings are behind its three dots ("Trigger on a pulse whose width
is" or "Trigger on an edge whose time is", then the comparison and the time):

![Where the level, the trigger point, the pre- and post-trigger parts of the record and the holdoff are.](../images/trigger-anatomy.svg)

| Setting | Meaning |
| --- | --- |
| Source | Which signal is watched: a channel (CH1, CH2, and CH3, CH4 where the scope has them) or [Ext/Multi](#external) (a channel that is off is greyed); for both at once see [Alternate](#alternate) |
| Mode | **Auto**, **Normal** or **Single**, see below |
| Type | What to look for: Edge, Pulse, Slope or Video |
| Level | The voltage the signal has to cross, up to five divisions from the centre; the ways of setting it are [below](#setting-the-level) |
| Holdoff | How long to ignore further triggers after one |

| Mode | What happens | Use it for |
| --- | --- | --- |
| Auto | Always shows something, triggered when it can | Everyday work, finding a signal |
| Normal | Updates only when the trigger fires; the last capture stays | Events that happen now and then |
| Single | One capture, then stop | A one-time event, such as a power-up |

In Normal and Single mode, **Force** (F) captures without waiting.

### Setting the level

| How | What it does |
| --- | --- |
| Drag the orange marker right of the screen | Moves in tenths of a division |
| H | Half way between the signal's two levels (a spike does not move it) |
| The button beside the level | Steps through 50 %, 0 % and −50 % of the signal's swing from its middle (0 % is the middle, ±100 % its two levels), press after press; a level set by hand starts again at 50 % |
| Ctrl (⌘) PgUp / PgDn | Moves the level a tenth of a division |
| Ctrl (⌘) 1 / 2 | Picks the source |

![With nothing on the input and the trigger level at 1 V: above, Auto shows the line anyway; below, Normal waits and shows nothing.](../images/trigger-auto-normal.png)

**Run** (its button or the space bar) after Stop sets the mode to Auto, so that you see
captures coming even when nothing would trigger. To keep Normal or Single, switch off
**Settings → Run and auto set → Run starts in Auto**. **Single** and Run sent by
[remote control](../advanced/remote-control.md) leave the mode as it is.

**Holdoff** (100 ns to 30 s, done by the scope; the demo signal ignores it) helps with
signals that come in bursts, such as serial data: set it a little longer than a burst,
and the scope always triggers on the burst's first edge.

If the picture will not stand still, check that the source is the channel with the
signal and that the level lies within it. "No trigger" at the top of the **Trigger** card
says the trigger is not firing.

The small label in the card's header says how the capture on screen came about:
**Trig'd**, **No trigger** (taken by Auto mode without one), **Forced**, **Roll**,
**Stopped** or **File**; **· SW** after it means that the software trigger is on too. Point
at it for the whole condition.

## Trigger types

### Edge

Fires when the signal crosses the level, **rising** or **falling** (E switches). The
normal choice.

### Pulse

![A train of pulses of 10, 20, 50 and 10 µs, untriggered by width: the display starts at any rising edge.](../images/trigger-pulse-all.png)

![The same train with a pulse trigger set to "longer than 30 µs": every capture starts on the 50 µs pulse.](../images/trigger-pulse.png)

Fires on a pulse of a certain width: **positive** or **negative**, **longer than**,
**about** or **shorter than** a width from 30 ns to 10 s. The trigger moment is the
end of the pulse. Use it to find a glitch (shorter than) or a stuck line (longer than)
in a stream of normal pulses.

### Slope

Fires on an edge that takes a certain **time** to go from one level to the **other**:
longer than, about, or shorter than. The trigger moment is when the second level is
reached. Use it to find edges that are too slow or too fast. The two levels can be set
to 20 % and 80 % of the signal.

### Notes on pulse and slope

- Below 500 ms/div the scope decides when to trigger; the program then finds the same
  place in the samples. (For slower timebases see
  [roll mode](acquisition.md#roll-mode).)
- "About" is loose: the scope used for testing accepted widths within about 5 to 10 % of
  the one set.
- Widths shorter than a few sample intervals cannot be seen in the samples. In Normal
  and Single mode the scope is then taken at its word; in Auto mode such captures read
  "no trigger".
- The demo signal has the same pulse and slope triggers, done in software.

### Video

Triggers on the synchronisation of an analog video signal on CH1: NTSC, PAL or SECAM;
on every line, every field, odd or even fields, or one line by its number.

**Never tried with a video signal.** The commands are those OWON's program sends, but
pulses imitating sync from the test generator did not trigger it. If you try it, use
Normal mode, and please report what happens.

**Short pulses:** switch on [peak detect](acquisition.md#sample-peak-detect-high-resolution) first.
Without it a pulse shorter than a sample shows by chance only, and at 5 ms/div and slower
the [scrollback's trigger](history-testing.md#the-scopes-trigger-and-the-programs) cannot
catch it reliably, while the scope's own pulse width trigger can (scrollback keeping captures only).

## External

Choose **Ext/Multi** as the source to trigger on an edge (rising or falling) of a logic
signal at the multi port, the only type it has, with Auto, Normal and Single and the holdoff. Use it when both
channels are busy and another signal marks the moment you want.

No channel shows that signal, so the trigger point on screen is where the scope puts it,
to a few samples. Roll mode and the demo signal have no external trigger.

**Not tried with a signal on the port.** It is set up as OWON's program does it, and
with nothing wired the scope stops triggering on the channels, as it should. Check what
voltage the port takes in the scope's manual before connecting anything.

## Alternate

![Alternate trigger: CH1 (1 kHz) and CH2 (3 kHz) each have their own trigger and are held still at the same time.](../images/trigger-alternate.png)

![How the alternate trigger holds two unrelated signals still: one capture per channel, each with its own trigger point.](../images/alternate-trigger.svg)

The **Alternate** tab of the Trigger card gives each channel its own type, edge, level,
width and holdoff, in two columns (CH1 left, CH2 right), for two
signals that have nothing to do with each other: both stand still.

- The scope has no Auto / Normal here and hands out captures whether a channel triggered
  or not. The program keeps them all in Auto, those with a trigger on either channel in
  Normal, and the first with both in Single.
- Each trace is moved so that its own trigger sits at the trigger point. So **there is
  no timing between the channels**: phase, delay between channels and power factor are
  not shown, and math between the traces means little.
- It needs both channels on and a timebase faster than roll mode; no averaging is done.

## Software triggers

The scope knows only the types above. For more, the program can look at each capture and
keep only those that match: the **Software** tab of the Trigger card. Opening the tab
changes nothing in the scope's own trigger, which stays as the Regular or Alternate tab
set it; a line at the top of the tab says what it is, with the mode under it.

![The Software tab of the Trigger card: look for a runt pulse, with its levels.](../images/trigger-software.png)

The scope captures as it always does (its own trigger still decides where each capture
sits). Captures that do not match are never shown, counted, logged, mask tested or marked
on the [scrollback strip](history-testing.md#scrollback).

**They catch much less often than a trigger inside the scope would**: what happens
between two captures is missed, and the program looks at some tens of captures a second.
The tab says how many it looked at and kept.

| Kind | Keeps a capture in which |
| --- | --- |
| Runt | a pulse crosses one level and comes back without reaching the other |
| Window | the signal leaves, or enters, the band between two levels |
| Timeout | there is no edge, or no change from high or from low, for longer than a time |
| Pattern | the channels come to be high or low as asked (CH1 to CH4, as far as the scope has them), for any time, longer or shorter |
| Zone | the trace passes through the solid areas you drew and stays clear of the crossed ones |
| Protocol | the [decoder](decoding.md) reads a byte, an I2C address or a CAN or LIN identifier of that value |

To use one: choose what to **look for**, set its levels or values ("From signal" fills
in levels from what is on screen), and switch on "Keep only the captures that match".
For a zone, press "Draw a zone" and drag over the screen. For a protocol trigger, choose
the protocol and set its channels, bit rate and thresholds in **Serial decode** first;
the trigger names the decoder in use, and **Decode settings** beside it opens that window
and switches **Decode** on.
The zones stay on the screen while the Software tab is open or the software trigger on.

- Only what is on screen is looked at; what matched is marked there.
- Use Auto mode to have every capture looked at. In Normal and Single mode the scope
  hands out only what its own trigger fired on. Single stops at the first match.
- A timeout is watched without gaps only in [roll mode](acquisition.md#roll-mode)
  (500 ms/div and slower), counted from an edge. At faster timebases a capture has to
  hold the whole stop, so the time must be shorter than the screen. In roll mode the
  catch shows once the screen right of the trigger point has filled.
- Zones need a trigger point, so there are none in roll mode.
- The condition is kept between starts and in setups; it always starts switched off.

To search what you already have instead, see
[Search](history-testing.md#search).

## Trigger hunt

**Trigger hunt…** (tool rail or Tools menu) looks for a rare glitch without you at the
screen. It puts the scope in Normal mode and tries trigger levels one after the other,
at each of a list of holdoffs, waiting at every step for the scope to trigger. It stops
on the first capture that triggers, with the scope stopped on that capture and the level
and holdoff that caught it in the window.

![The Trigger hunt window: the levels and holdoffs to try, and the Start hunt button.](../images/trigger-hunt.png)

- **Levels:** the first and last level in volts and how many steps lie between them,
  evenly. They belong to the channel the trigger is set to. Levels beyond five divisions
  of the screen's middle (at the range now set) cannot be asked of the scope and are
  left out.
- **Holdoffs:** empty keeps the holdoff that is set. Otherwise a list such as
  `100 ns, 2 ms, 1 s` (each between 100 ns and 30 s); every level is tried at the first
  holdoff, then at the next. A holdoff that is no time is refused.
- **Wait at each step:** seconds to wait for a trigger, 0.1 s to an hour. A glitch that
  comes once a second needs a few seconds at least.
- **Passes:** times through the whole list, or **Until caught**.

Choose levels beyond the swing of the ordinary signal: at a level the signal crosses, its
first edge is the trigger and the hunt ends at once. For a glitch above the signal that
means levels above its high level, down to the glitch's expected height; for one below,
the opposite. If nothing triggers, the hunt ends after the last pass and says how many
tries it made.

The scope's own settings come back when the hunt ends without a catch; touching any
setting, starting auto set or closing the window ends it too. Ranges and trigger level that
follow the signal are paused meanwhile. It only looks for a trigger: for a
glitch that must also be told from ordinary captures, set a [software
trigger](#software-triggers) or the [mask test](history-testing.md#mask-test) first.

## Multi port

![The multi port: an input for the external trigger, and the three things it can put out.](../images/multi-port.svg)

The multi port on the scope is an input for the external trigger, and otherwise an
output. "Multi port" under the trigger controls says what it puts out:

| Setting | Output |
| --- | --- |
| Trigger out | A pulse at every trigger |
| Pass / fail | High from a capture that fails the [mask test](history-testing.md#mask-test) until the next that passes, and low while no test runs. The program sets it, so it follows a capture by some milliseconds |
| Level | High or low by the **High** switch, or from a script: `:MULTi:MODE LEVel`, then `:MULTi:LEVel ON` |

**Trigger out gives no pulses at 5 ms/div and slower while the
[scrollback](history-testing.md#what-is-kept) keeps everything**, because the program triggers then.
Set the scrollback to keep captures only or nothing ([scrollback settings](history-testing.md#what-is-kept)) to have them; at 500 ms/div and
slower (roll mode) there are none either way.

**The output voltages of the last two have not been measured**; how to set them is known
from FlorentBR's description only.

---

Unfamiliar word? See the [glossary](../glossary.md).
