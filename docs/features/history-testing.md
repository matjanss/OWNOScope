# Scrollback, search and mask test

[Manual](../README.md) › Scrollback, search and mask test

The program keeps what went by, finds events in them, and can judge each
one against limits. Together they answer: *what happened just now*, *where is the odd
one*, and *does it ever go wrong*.

## Scrollback

What the scope has seen is kept on one line of time, shown as a strip under the screen.
It is the only place to look back at: captures, the signal between them, search and
series files all work from it.

![The scrollback strip under the screen: the span, the buttons to step, play and search, and the line of time with "now" at its right end.](../images/timeline-bar.png)

![The scrollback settings popup: what to keep, and how much memory.](../images/scrollback-settings.png)

- **Faster than 5 ms/div** the strip holds the captures, with the time between them that
  no capture saw left empty.
- **At 5 ms/div and slower** (up to 100 000 samples per second) the signal is read
  without gaps, so the strip is a continuous trace, also while nothing triggers in Normal
  mode. The captures are marks on it. The program then triggers, not the scope:
  [see what that changes](#the-scopes-trigger-and-the-programs).
- **With Captures only** (see [What is kept](#what-is-kept)) there is no separate
  history: every capture the screen is given goes on the same strip, and you can step
  through them, play, search and save them as a series, up to the same memory limit. Only
  the signal between them is not kept, so that time is empty. The moving trace of roll
  mode (500 ms/div and slower) is no capture: there only the captures a trigger finds are
  kept (Normal or Single mode, or a software trigger), otherwise nothing.

**To look back,** drag along the strip, or step through the captures. The scope goes on
measuring (press **Stop** if it should not). The screen, with its readings, cursors,
zoom, spectrum and decoding, then shows that moment. **Back to live** returns.

### Moving about

What is on screen while looking back is one of two things: **a capture**, shown as it
was taken (its time/div and ranges), or **a stretch** of the signal between captures,
cut to the time/div set now. The frame on the strip shows which stretch it is. The scope
goes on capturing behind it in both cases, unless it is stopped.

| To | Mouse | Keys |
| --- | --- | --- |
| Look at a moment | Click or drag on the strip | |
| Go one capture back / forth | ◀ ▶ | PgUp / PgDn |
| Go a screen's width back / forth | | Shift + PgUp / PgDn (at least to the next capture) |
| Go to the first / last capture | \|◀ / ▶\| | |
| Go to the oldest that is kept | | End (the first capture, or the start of the signal) |
| See more or less of the strip | The list at its left; the wheel over it; sideways wheel moves along | |
| Zoom in on a stretch of the strip | Shift + drag, or drag with the right button | |
| Go through the captures one by one | Play (2 to 30 a second) | |
| Find something | Search… ([below](#search)) | N / Shift + N: next / previous match |
| Back to the live signal | **Back to live** | Home |

While looking back, everything on the screen works on what is shown: readings, cursors,
zoom, spectrum, decoding, saving the capture. Changing time/div changes how a stretch is
cut, not a capture. **Run**, auto set, self-test and a Bode sweep go back to live, and
so does opening a file. Keys need the keyboard focus to be free (click on the screen
first if a box has it). Esc does not go back to live: it [closes what was opened
last](../overview.md#keyboard).

**To zoom in on a stretch,** drag across it on the strip with **Shift** held, or with the
right mouse button. The strip then shows only that stretch (at least one screen's worth),
the screen goes to its middle, and the list at the left names its length. Pick a length
from the list, turn the mouse wheel over the strip, or go **Back to live** to see the
usual spans again.

| On the strip's line | Does |
| --- | --- |
| The list at the left | How much time the strip shows: 10 s, 1 min, 5 min or all. The mouse wheel over the strip changes it too; a sideways wheel moves along |
| \|◀ ◀ ▶ ▶\| | First, previous, next and last capture; PgUp and PgDn step too. Where nothing is marked, half a screen at a time |
| n of N | Which capture is on screen. Between two captures: – |
| Play | Goes through the captures at 2 to 30 a second |
| Search… | [Finds events](#search) |
| Save series… | Writes captures to one CSV file: **what the strip shows**, or everything |
| Open series… | Reads such a file. The strip then holds the file's captures and nothing else; **Run** starts a fresh strip |
| Clear | Empties the strip |

Under it stands how far back the screen is and when that was, the time since the capture
before, how many captures a second the shown stretch holds and what share of its time
they saw. The scope does not look between captures: that is the **dead time** (without a
continuous trace, what happened then is lost). Small marks on the strip show captures that
failed the [mask test](#mask-test) (red) and those the
[software trigger](triggers.md#software-triggers) caught.

- A change of settings does not clear the strip. Each stretch keeps the ranges, filters
  and probe correction it was made with, and is drawn on the screen as it is set now. A
  continuous stretch follows the time/div you choose while looking back; a capture is
  shown as it was taken. The scope follows that choice too.
- The samples are kept as taken, 8 bits each, and filters and high resolution are applied
  again when you look back. An averaged capture keeps its average beside the samples.
- **Memory:** 256 MB unless you choose otherwise ([its settings](#what-is-kept): 64 MB to
  2 GB). When it is full the oldest leaves. 256 MB hold about 20 minutes of two channels
  read without gaps at 100 kS/s, or some 20 000 fast captures. Averaged captures take
  about twice as much.
- Stop leaves it in place; Run goes back to live. Auto set, self-test and Bode sweeps do
  too. Closing the program does not save it: save a series, or look back to a moment and
  [save the capture](files.md). Opening a file clears it.
- With the sound input only its captures are kept, not the moving roll-mode trace.
- Captures the [software trigger](triggers.md#software-triggers) turns down are not
  marked. With the scrollback on their samples are kept all the same.
- In roll mode captures are marked where a trigger is found: in Normal and Single mode,
  and with a software trigger. In Auto mode the trace is continuous and has no marks.

### What Auto mode keeps

With the [trigger mode](triggers.md) on **Auto**, the strip gets:

| Time/div | Everything | Captures only |
| --- | --- | --- |
| Faster than 5 ms | Captures, with the time between them empty | The same |
| 5 to 200 ms | The whole signal without gaps, with captures marked on it | Captures, with the time between them empty |
| 500 ms and slower (roll mode) | The whole signal without gaps, no marks | **Nothing**: the trace moves across the screen but cannot be looked back at. Above the strip a line says so, with a button **Scrollback settings** |

With **Nothing** kept, there is no strip in any mode.

- When nothing triggers, Auto takes a capture all the same, and it is kept like any
  other.
- Not every trigger gets a capture. Faster than 5 ms/div what happens while a capture is
  fetched is lost. On a continuous trace the newest trigger is marked each time the screen
  is updated, so of triggers close together some get no mark; their signal is there all
  the same, and [search](#search) finds it. Normal mode marks each in turn that is a
  screen's record apart.
- With the external, video or alternate trigger, 5 to 200 ms/div gives captures only,
  as with **Captures only**.

### What is kept

The sliders button at the strip's top left corner opens the **scrollback settings**:
**Keep** chooses, and there too the memory is set, and how much is in use is shown and
cleared. With **Nothing** kept, a thin line with that button and "Scrollback off" stays
where the strip was. While the strip is hidden, **Tools → Scrollback settings** shows it
and opens them.

| Keep | What it does | What still works |
| --- | --- | --- |
| **Everything** (the usual) | Captures, and the signal between them and the trace of roll mode, read without gaps at 5 ms/div and slower | All of it; the program triggers at 5 ms/div and slower ([what that changes](#the-scopes-trigger-and-the-programs)) |
| **Captures only** | The captures, with the time between them empty | The strip, stepping, playing, search, series; the scope's own trigger and the multi port's pulses down to 200 ms/div |
| **Nothing** | No scrollback at all: nothing is kept, no memory is taken, and what there was is let go | The screen, readings and statistics, the mask test, logger, charge counter and recording count every capture as before. There is no strip but its button, PgUp and PgDn have nothing to step through, and the search has only the capture on screen. **Open → Open capture…** still reads a series file onto the strip |

Hiding the strip (**Tools → Scrollback strip**) is another thing: the scrollback then keeps what it
is set to, out of sight. The [status pill](../overview.md#the-status-pill) at the top
then says what share of the time the captures see ("6.9 % seen"), as it does when nothing
is kept.

## The scope's trigger and the program's

![Who decides which captures are kept: the scope's trigger at fast timebases, the program's on the samples at 5 ms/div and slower with everything kept.](../images/trigger-who-decides.svg)

Faster than 5 ms/div the scope triggers, as in any oscilloscope. At 5 ms/div and slower
the scrollback makes the program read every sample and look for the trigger itself. Each
is better at some things. **Keep: Captures only** (or Nothing) gives the scope's trigger
back at every timebase down to 200 ms/div. With Captures only they are still kept on the
strip.

| | The scope's trigger | The program's trigger (scrollback, 5 ms/div and slower) |
| --- | --- | --- |
| The signal between captures | Not looked at | Kept without gaps, to look back at and search |
| Events close together | Missed while a capture is fetched | None missed that is a screen's record apart; in Normal mode each is shown in turn |
| Pulses shorter than a sample (10 µs at 5 ms/div, 100 µs at 50 ms/div) | The **pulse width** trigger catches them, though the trace mostly does not show them. The edge trigger: unreliable on screen | Caught only by chance |
| The same with **peak detect** | Every one caught | Every one caught |
| [Multi port](triggers.md#multi-port) trigger pulses | Given | **None** |
| In Normal and Single mode before the first trigger | The screen waits | The trace moves |
| After changing ranges or timebase | At once | The screen needs its own length of time to fill again |
| A slow or busy computer | Fewer captures a second | Gaps in the strip, where the samples cannot be fetched in time (about 35 ms at 100 kS/s) |

**For short pulses, first switch on [peak detect](acquisition.md#sample-peak-detect-high-resolution).**
With it both triggers caught every pulse down to 200 ns (measured at 5 and 50 ms/div).
Keep captures only if you cannot use peak detect (it does not average) and must
catch pulses shorter than a sample, or if you need the multi port's trigger pulses.

- The external trigger, the video trigger and alternate trigger are the scope's own: with
  them it is used as with **Captures only**, and the strip holds captures with gaps.
- At 500 ms/div and slower (roll mode) the program triggers either way, and the scope
  gives no trigger pulses.
- Edge, pulse width, slope and holdoff work with both, down to what one sample can show.

## Search

![The search window.](../images/search.png)

**Search…** finds events and decoded frames in what is kept. The scope goes on measuring.

| Look for | Finds | You set |
| --- | --- | --- |
| Edge | Rising, falling or either | Level |
| Pulse | Positive or negative pulses longer than, about or shorter than a width | Level, width |
| Runt | Pulses that cross one level and come back without reaching the other | Two levels |
| Reading outside limits | Where a reading lies below or above a limit | The reading, limits |
| Rarest values | The 10 places whose reading is most unusual | The reading |
| Decoded frame | What a [serial decoder](decoding.md) reads: see [below](#decoded-frames) | Decoder, field, value |

Choose the **channel**, and **where** to look: **this screen**, **the strip's span** (the
usual choice) or **everything** kept. Levels can be taken from the signal automatically:
its two levels, as for the decoder's [thresholds](decoding.md#thresholds). Press
**Search**. A long search shows its progress and can be cancelled. Matches are listed and
marked on the screen; step through them with N and Shift N. Up to 10 000 are listed.

- **Edges, pulses and runts** are looked for in every sample kept: in the continuous
  stretches between the captures too, and on the screen of each capture.
- **Readings and rarest values** are taken at the captures, and where a continuous stretch
  has none, screen by screen.
- At a capture that was averaged the average is searched. Between captures the filtered
  samples as taken are all there is: they are **noisier**, so a search for small runts or
  rare readings can find noise there.
- What was recorded with other ranges is compared in volts. Where a range is too coarse
  for the levels, or does not reach them, that time is left out and the window says how
  much.
- With "Measure between them" on, **This screen** searches only that stretch.

### Decoded frames

To find the next write to address 0x50, or every byte with a parity error:

1. Set up the decoder in **Serial decode** (the **01/10** button on the screen; **Decode settings** leads there) (protocol, channels, bit rate,
   thresholds), and see that it reads the signal.
2. In Search choose **Decoded frame**; it names the decoder in use, with **Decode
   settings** to change it. Then choose the **field** and its value in
   hexadecimal. The fields are a data byte; for I2C also the address, as read, write or
   either; for CAN and LIN also the identifier. **Errors** finds everything the decoder
   marks as wrong or cut short, and needs no value.
3. Choose **where** and press **Search**. The list holds only what matches; the decoder
   is switched on, so that the screen shows what was read around it.

- Every decoder can be searched for data and errors; the quadrature encoder sends no
  values, only counts it missed (errors).
- An I2C byte that was not acknowledged is no error: a read ends with one.
- A long continuous stretch is decoded in parts, cut between transfers (on a serial line
  within a stop bit), so that no frame is cut in two. A bus that is busy for more than a
  second without a pause, other than UART and K-line, may lose a frame at such a cut.
- The signal must be sampled fast enough for the decoder: a stretch recorded at 5 ms/div
  (100 000 samples a second) decodes up to about 19 200 baud.
- Messages read on top of a protocol (Modbus, NMEA, AT, MIDI, PN532) cannot be searched
  for yet (the [decoded log](recording.md#decoded-log) filters them as they come).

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

The window shows PASS or FAIL with the counts and the share of failures. The failing
captures are marked red on the [strip](#scrollback); **Look at the failures** shows the
newest, and each further click the one before. "Reset counts" starts counting again;
"Remove the mask" deletes the limits.

The result can also drive the
[multi port](triggers.md#multi-port) as a pass/fail signal, and is part of the
[test report](files.md#test-report).

Remember that captures are checked, not the whole signal: a fault that falls in the dead
time is missed. A longer watch makes it more likely to be caught.
