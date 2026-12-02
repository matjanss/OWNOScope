# History, search and mask test

[Manual](../README.md) › History, search and mask test

The program keeps the captures that went by, finds events in them, and can judge each
one against limits. Together they answer: *what happened just now*, *where is the odd
one*, and *does it ever go wrong*.

## Capture history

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
can be taken from the signal automatically. Press **Search**. Matches are listed and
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
