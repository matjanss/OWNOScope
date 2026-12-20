# Following the signal

Unlike auto set, which runs once, these keep looking while the scope runs.

## Auto range

**Auto** on each channel's card changes that channel's volts/div. It leaves the timebase
alone.

Sizes are in divisions of the screen's eight, from the signal's lowest to its highest
point.

- **Wider** when the signal is taller than 7.2 divisions, clips or is off screen, for two
  captures in a row.
- **Finer** when it has been lower than 2.5 divisions for 1.2 s and at least five
  captures.
- With a steady signal it is finished within 3 s.

A single spike changes nothing.

- **The best range** is the finest one at which the signal takes at most five divisions.
  It is picked when you switch **Auto** on, when a signal returns to a channel that had
  none, and after the range had to be widened. After that it holds, until the signal
  leaves the sizes above. The same signal gives the same range wherever it started.
- **Position.** It stays where you put it, and moves only as far as the signal needs to be
  on screen. It is not moved back afterwards.
- **No signal.** A swing under 30 mV at the input counts as none, and a signal counts as
  back above 40 mV. A channel that has had none for 1.2 s goes once to the finest range at which
  its noise or pickup stays on screen **where your position puts it**, and stays there:
  without a signal the position is never moved, so a signal comes back where it was.
- **Coarse ranges.** There the converter's steps are so large that noise can look like a
  small signal. Auto range then takes a closer look at a finer range or two first, leaving
  the position where it is, before it treats what it finds as a signal.
- **What is on screen counts.** At a fast timebase a capture of mains hum or another slow
  signal shows only part of its period, and if the trigger falls on the same part every
  time, that part is what is followed. A slower timebase shows all of it.
- **Near the limits** (a swing about 30 mV, or one that would be just five divisions) it
  may take an extra step, or once in a while more than 3 s.
- **Slow signals.** A signal is followed properly from about 1 Hz up. A slower one may be
  zoomed in and widened again: set its range by hand. In roll mode (500 ms/div and
  slower) auto range does nothing.
- **A slow scope.** One that hands over fewer than five captures a second by itself
  cannot be followed: **Auto** goes off by itself after a few
  captures, with a message. Time a slow timebase, a holdoff or waiting in Normal mode
  takes is not counted against it.
- **Your hand wins.** Setting volts/div or the position yourself, running auto set, or
  setting either by [remote control](../advanced/remote-control.md) switches that
  channel's **Auto** off.

## Keep on the signal

**Keep on the signal** (the dots of the Trigger card, Regular tab) moves the trigger level
half way between the signal's two levels once it is more than 20 % of the swing away from
there; for the slope trigger, both levels. It waits for two captures. It goes only by captures that themselves show both levels,
so a signal slow enough to look flat in one capture does not move it, and it leaves the
level alone while the signal is under half a division (or under 30 mV). Setting the level yourself, by hand, auto set or remote
control, switches it off. In Normal mode a capture is forced every two seconds while none
arrives.

Both rest during Single, a mask test and a Bode sweep.
