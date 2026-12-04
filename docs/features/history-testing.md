# History, search and mask test

[Manual](../README.md) › History, search and mask test

The program keeps what went by, finds events in them, and can judge each
one against limits. Together they answer: *what happened just now*, *where is the odd
one*, and *does it ever go wrong*.

## Scrollback

Everything the scope has seen is kept on one line of time, shown as a strip under the
screen. **Drag along the strip** to look back while the scope goes on measuring. The
screen, with its readings, cursors, zoom, spectrum and decoding, then shows that moment,
and says how far back it is. **Back to live** returns.

- **◀ ▶** step by half a screen, or from one capture to the next.
- The list at the left sets how much time the strip shows: 10 s, 1 min, 5 min or all.
  The mouse wheel over the strip changes it too; a sideways wheel moves along.
- **At 5 ms/div and slower** (up to 100 000 samples per second) the signal is read
  without gaps, so the strip is a continuous trace, also while nothing triggers in
  Normal mode. **Faster than that** the strip holds the captures, with the time between
  them that no capture saw left empty.
- A change of settings does not clear it. Each stretch keeps the ranges it was made
  with, and is drawn on the screen as it is set now. A stretch read without gaps
  follows the time/div you choose while looking back; a capture is shown as it was taken.
  The scope follows that choice too.
- The samples are kept as taken, in memory only, 256 MB at most: about 20 minutes of two
  channels at 100 kS/s. Then the oldest leave. Filters and probe correction are applied
  again when you look back; averaging is not.
- Stop leaves it in place; Run goes back to live. Auto set, self-test and Bode sweeps do
  too. Closing the program, or opening a file, does not save it (an opened file hides
  the strip). To keep a moment, look back to it and [save the capture](files.md).
- With the sound input only its captures are kept, not the moving roll-mode trace.

**Preferences → Scrollback** switches it off, shows the memory in use and clears it.

### Reading without gaps

At 5 ms/div and slower the scrollback changes how the scope is used:

- The program triggers, not the scope: edge, pulse width, slope and holdoff work as
  before, down to what one sample can show. With the external trigger, video trigger or
  alternate trigger the scope is used as with the scrollback off, and the strip holds
  captures with gaps.
- The multi port gives **no trigger pulses**.
- In Normal and Single mode the trace moves until the first trigger.
- After a change of ranges or timebase the screen needs a screen's length of time to
  fill again.

Switch the scrollback off if any of this is in the way. Where the computer cannot fetch
the samples in time (about 35 ms at 100 kS/s) the strip shows a gap.

## Capture history

Apart from the scrollback, the program keeps a list of single captures, for search,
series files and the views that collect over captures.

The newest captures are kept with their times: 500 unless you choose otherwise (about
20 MB). In the **Capture history** box, **Keep** offers none, 100, 500, 1000, 5000 or
10 000.

**To look back:** press **Stop**. A history bar appears under the screen. Step with its
buttons, the slider or PgUp / PgDn, or press **Play**. It shows when each capture was
taken, the time since the one before, and how much of that time went unseen. Zoom,
cursors, readings, spectrum and decoding work on any of them.

- The box also shows how many captures a second arrive and what share of the time they
  cover. The scope does not look between captures: that is the **dead time**.
- A change of ranges or timebase starts the list again, so that all captures can be
  compared. A moving roll-mode trace is not a capture.
- With **Normal** triggering only triggered captures are kept: each is one event, much
  like segmented memory, but with dead time between them.
- **Save series…** writes all kept captures to one CSV file; **Open series…** (or
  **Open** → Open capture) reads it back.
- **Clear** empties the list. It is gone when the program closes unless saved.

## Search

![The search window.](../images/search.png)

**Search…** (in the Capture history card) finds events in the kept captures or in the one on
screen. It stops the scope.

| Look for | Finds | You set |
| --- | --- | --- |
| Edge | Rising, falling or either | Level |
| Pulse | Positive or negative pulses longer than, about or shorter than a width | Level, width |
| Runt | Pulses that cross one level and come back without reaching the other | Two levels |
| Reading outside limits | Captures whose reading lies below or above a limit | The reading, limits |
| Rarest values | The 10 captures whose reading is most unusual | The reading |

Choose the **channel**, and **where** to look (capture history or this capture). Levels
can be taken from the signal automatically: its two levels, as for the decoder's
[thresholds](decoding.md#thresholds). Press **Search**. Matches are listed and
marked on the screen; step through them with N and Shift N. Up to 10 000 are listed.
With "Measure between them" on, only that stretch of each capture is searched.

**Tip:** if you do not know what the fault looks like, search for the rarest values of
the period, width or Vpp.

## Mask test

![The mask test window.](../images/mask.png)

A mask test checks every capture against limits and counts passes and failures. Use it
for production checks, or to leave the scope watching for a fault.

1. Set a [trigger](triggers.md) that holds a good signal still. Only triggered captures
   are judged.
2. Open **Mask test…** and choose the channel.
3. Set **Room sideways** and **Room up and down**, in divisions: how far a good signal
   may differ.
4. Press **Make from this capture**. The limits are drawn around the trace.
5. Optionally **Draw a zone**: drag over the screen to mark an area the trace must stay
   out of. A mask can be zones alone.
6. Choose **Stop on a failure** and **Beep on a failure** as you wish.
7. Press **Start test**.

The window shows PASS or FAIL with the counts and the share of failures. **Look at the
failures** puts the newest 200 failing captures in the capture history and stops the
scope. "Reset counts" starts counting again; "Remove the mask" deletes the limits.

The result can also drive the
[multi port](triggers.md#multi-port) as a pass/fail signal, and is part of the
[test report](files.md#test-report).

Remember that captures are checked, not the whole signal: a fault that falls in the dead
time is missed. A longer watch makes it more likely to be caught.
