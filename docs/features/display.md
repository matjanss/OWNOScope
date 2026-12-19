# The screen and its views

[Manual](../README.md) › The screen and its views

Ways of looking at a capture, and of setting up how the screen looks. Switch the zoom
window, XY plot and [spectrum](spectrum.md) on with the tool rail on the left or the
**Tools** menu. The scope screen, the views, the scrollback strip and the measurements
each have a rounded panel of the same width, so that the graphs' left and right edges
are in line. Each panel but the scope screen's closes with the × in its top right
corner. What belongs to the screen or to one of these views is set with the icon in
**its top left corner**, in the same place on every graph: the
sliders button opens its settings. A click beside them, the button again or Esc closes
them. The scope screen has a second button beside it for
[reference traces](#reference-traces).

## Pointer readout

Switched on and off with **Readout at the pointer** in the **Screen settings** popup (the
icon at the top left of the scope screen).

Point at the screen to read the time from the trigger and, for each trace, the level at
the pointer's height and the signal at that time. With [cursors](measurements.md#cursors)
on, it also shows the distance from both. Often this is all the measuring you need.

## Zoom

A capture holds more detail than the screen shows at once. To look closer, **drag over
an area of the screen**: it appears enlarged in a zoom window, in time and in height. A
flat drag zooms in time only. **Double click** goes back one step (with a moved view,
[below](#looking-along-the-signal), it first puts the view back).

You can also open the **Zoom window** from the tool rail. Move the zoomed area by
dragging the shaded part of the main screen, or the zoom window itself; the mouse wheel
over the zoom window changes the factor. The sliders button in its top left corner has
the **Factor** (×2 to ×200) and the height, where "Whole height" undoes a zoom in height.

The scope screen's [cursors](measurements.md#cursors) show in the zoom window too, at the
same times and levels, to its scale. Drag them there for finer placing; they move on both.

Zooming shows the samples already taken; it does not sample faster. It is most useful
on a stopped capture.

![The whole capture above, with the zoomed stretch shaded, and the zoom window below](../images/zoom.png)

## Looking along the signal

The screen is a window on the signal, and the mouse moves it the same way whatever it
shows: the running scope, a stopped or single capture, one from the
[scrollback](history-testing.md), a stretch of the recording between captures, or an
opened file.

- drag the screen left or right with the **right mouse button**,
- turn the wheel with **Shift** held (a division a notch), or
- use the bar that appears under the screen: drag its handle, or click where to look.

The view moves freely over the signal that was taken without a gap: one capture, or a
whole continuous recording, which the bar covers. Pushed two divisions beyond its end, the
view goes on to the capture or recording before or after it. Time in which nothing was
taken is passed over, not shown as a blank.

Moving a running scope makes the screen stand still, while the scope goes on and the
scrollback strip's marker follows. **Home** or **Run** goes back to live. A double click on
the screen goes back to where the moving started, live if that is where it was. With the
scrollback keeping **Nothing**, and with an opened file, the view moves within the one
capture; a running scope then goes on updating.

The bar appears only where there is signal beyond the screen, and not while the screen is
live: moving the view (right drag, Shift + wheel) holds it and the bar comes; Run or Home
takes it away again.

Readings, spectrum, decoding, the zoom window and the XY view are about what is on screen.
The trigger position stays as set, and **Ctrl** (⌘) with the wheel or a drag of its marker
moves it and the signal together; the marker waits at the edge while its place is off the
screen. The counter, eye diagram, jitter and power windows keep to the stretch each
capture was made for.

## Screen settings

The sliders button in the top left corner of the scope screen opens everything about how
the screen looks.

![The screen settings, opened from the corner of the scope screen.](../images/screen-settings.png)

## Moving the boxes of text

A box of text on a graph that hides something can be dragged elsewhere: the cursors'
figures, the reference differences and decoder status on the scope screen, the titles of
the zoom window and XY plot, the spectrum's title and readings, and the spectrogram's
readout. It stays inside its graph (on a split screen, inside its pane), keeps its place
relative to it when the window is resized, and is remembered, also in layout files. A
double click on it puts it back; **Put all text back** in a graph's settings popup does
that for all of its boxes.

Fixed in their places are the rows along the top of the scope screen (channel scales,
time/div, time, capture number and the DEMO and warning tags) and the labels of axes.

## Split screen

![The screen split into a pane for CH1 above one for CH2.](../images/split-screen.png)

**Split**, at the top of the [screen settings](#screen-settings), gives each channel
that is on a pane of its own: **Stacked** (one above the other) or **Side by side**.

- Every pane is a whole screen drawn smaller: 10 × 8 divisions, the same V/div and
  position as unsplit, and the same time/div in all of them. Splitting changes nothing
  on the scope. Side by side shows the same time span in half the width.
- V/div, position, coupling and the rest stay with the channel, as before.
- With the math trace on, **Math** (below Split) says where it goes: its **own pane**, or
  with CH1 or CH2. With a channel off, its math goes in a pane of its own.
- Each channel's zero marker, trigger level, cursors and decoded boxes are in its pane.
  Voltage cursors are in the pane of the trace they measure; time cursors run through
  all of them. Drag and zoom within one pane.
- A mask or trigger zone can only be drawn in the pane of its channel.
- With fewer than two traces to part, the screen is shown whole.

The zoom window, XY plot and spectrum are not split.

## Traces and persistence

![Graded persistence: CH2 (1.003 kHz, filtered) is not locked to the trigger on CH1 (1 kHz), so it smears across the screen; colours show how often the signal passes.](../images/persistence.png)

In the [screen settings](#screen-settings) (persistence is off while the
[digital phosphor](#digital-phosphor) is on):

| Setting | What it does |
| --- | --- |
| Traces | How a trace is drawn from its samples: **Sin(x)/x**, **Smooth**, **Linear** or **Dots**, [see below](#sinxx-smooth-linear-and-dots) |
| Persistence | How long earlier captures stay on the screen |
| Colour by rate | Colours each place by how often the signal passes it: blue rarely, red every time |
| Grid | Brightness of the grid, 0 to 200 % |
| Colours | The colours of the channels and math; "Standard" puts them back. At first CH1 is yellow, CH2 cyan, CH3 magenta, CH4 green and math light grey (darker shades on a light screen) |
| Clear | Starts persistence again |

**Persistence** shows how a signal varies: jitter appears as a thick edge, and an
occasional glitch stays visible instead of flashing past. Choose **Off**, the **last 10
captures**, **0.5 to 30 s**, or **infinite**. Colour grading helps to tell the usual
path from the rare one.

Persistence starts again when ranges, timebase or trigger point change and holds still
while stopped. The [XY view](#xy-view) has a persistence of its own.

### Sin(x)/x, smooth, linear and dots

The difference shows where the samples are a few pixels apart or more: at fast
timebases, and zoomed far in.

- **Sin(x)/x** (the usual one) draws the smooth curve of a signal that has nothing above
  half the sample rate through the samples. On an edge that takes only a few samples it
  adds overshoot before and after of its own, which the signal does not have: up to
  about 14 % of the step on an ideal step, about 5 % on a rise of one and a half
  samples, under 4 % from two samples up.
- **Smooth** draws a monotone cubic curve through the samples. It never goes beyond
  the values of the samples next to it, so a flat top stays flat and an edge has no
  ringing before or after it; the price is that a peak between two samples is not
  reconstructed. It is also used where the samples are fewer than a pixel apart,
  while sin(x)/x gives way to lines earlier.
- **Linear** draws straight lines from sample to sample. It adds nothing, but rounded
  signals look angular and a peak between two samples is lost.
- **Dots** shows the samples alone, with nothing drawn between them.

With **Display dots** on (off at first), where the samples are 8 pixels apart or more,
the lines of the channels and the math trace carry a small mark on every sample. A bump with marks on it is in the data; one
between the marks was drawn in.

Captures made with [peak detect](acquisition.md#sample-peak-detect-high-resolution) are
always joined by straight lines: their samples are the lowest and highest of a stretch,
not points of a curve. The setting counts for references, the zoom window, persistence
and the digital phosphor too. The XY view has its own choice: lines or dots.

## Digital phosphor

![Digital phosphor in the temperature colours: CH2 is not locked to the trigger, so its paths are many and each one rare; the levels it and CH1 stay at are red.](../images/digital-phosphor.png)

Switch on **Digital phosphor** in the [screen settings](#screen-settings) to see the
traces as a digital phosphor scope shows them: a place is the brighter the more often
and the longer the signal is there, and its light fades. A steady level is bright, a
fast edge faint, and a rare glitch shows faintly and then fades away.

| Setting | What it does |
| --- | --- |
| Decay | How fast the light fades, 0.05 to 30 s: after this time about a third is left |
| Brightness | Makes faint places show more, or less |
| Trace colours, Temperature, Green | Each channel in its colour; or blue for faint over green and yellow to red for bright; or one green. With the last two the brighter channel decides a shared place |
| Clear | A dark screen again |

It takes the place of persistence and of the live traces; math and reference traces are
drawn as lines as before. The light holds while stopped and starts again when ranges,
timebase or trigger point change. Roll mode, looking back along the scrollback, the zoom
window and the XY view (which has [its own phosphor screen](#phosphor-screen)) are
drawn without it. It lights with the captures the window draws; at the 30 to 45
captures a second of the VDS1022 that is nearly all, but it is not a scope that sees
tens of thousands: the time between captures is not seen. It is computed on the
processor, so it needs no graphics acceleration.

## XY view

![XY view of two filtered square waves 1/8 period apart, drawn as a phosphor screen.](../images/xy.png)

Switch on the **XY plot** to draw one channel across and another up, with no time axis, in
place of the scope screen: CH1 and CH2, or those chosen as **Across** and **Up** in the
view's settings. Both must be on. The sliders button in its top left corner
has the view's own settings, apart from the scope screen's: traces as lines or dots,
the grid, the figure's colour, the [phosphor screen](#phosphor-screen) and
**Persistence** (the last 10 captures faintly behind the newest). Uses:

- the **phase** between two sine waves of the same frequency (a line means in phase, a
  circle 90°); the view also states by how much the channel up lags or leads the one across;
- the **characteristic** of a component: voltage across it on one channel, current
  through a shunt on the other;
- comparing frequencies (Lissajous figures).

### Phosphor screen

In the XY view's settings, **Phosphor screen** draws as an analog scope would: brighter where the beam
moves slowly, and fading after the **Afterglow** time. **Replay the record** draws the
capture or file on screen from start to end, again and again, at real time or slower.
That is how pictures made of sound ("oscilloscope music") are meant to be watched; a
[sound file](files.md#sound-and-oszi-files) opens with both zero lines in the middle.

## Reference traces

A reference is a saved trace drawn behind the live one, to compare before and after, or
a good unit with a faulty one. The button with a jagged line, beside the screen settings
button in the top left corner of the scope screen, opens them:

![The reference traces popup: Keep screen and Load.](../images/references.png)

- **Keep screen** keeps the capture on screen as a reference;
- **Load…** (also **Open** → Load references…) loads one or more saved CSV captures;
- each can be named, shown or hidden, saved to a file, or removed.

There are up to eight. They are gone when the program closes, unless saved.

**Compare with a reference** shows the difference as a trace, its largest and RMS value,
and how much of it leaves the room set in the
[mask test](history-testing.md#mask-test). A reference is hidden while its channel shows
[the other unit](acquisition.md#measuring-current).

## Appearance and language

![The light appearance, with a light scope screen.](../images/theme-light.png)

![The same window in German.](../images/language-german.png)

The gear button in the top bar opens **Settings**: a list of sections on the left, a search
box on top (typing finds the sections that mention a word):

- **Appearance**, in two tabs: [**Icon rail**](../overview.md#the-icon-rail), what the
  column of icons at the left holds, and **Look**: theme (dark, light or following the system); keep the scope screen dark
  when the theme is light; the **accent colour** for selection and focus (Lime, Blue,
  Orange, Grey; each has a tuned dark and light version); **density** (Compact or
  Comfortable); **sliders**: follow the pointer, or move at half speed or finely (a
  fifth of the pointer's movement; the knob then no longer jumps to where you click);
  the size of the window (automatic, or 80 to 150 %: **−** and **+**
  step by 5 %, and a size picked on the slider applies when you let go). Dark and light
  each have their own trace colours.
- **Language**: English, German or French. The log, error details, the status lines of
  the decoders and some result texts, saved files, reports and remote commands stay
  English.
- **Files**: the folder where file dialogs start.
- **Scope connection**: where signals come from
  ([choices](../overview.md#the-status-pill)), **Reconnect**,
  [Calibration](maintenance.md) and the [FPGA firmware](../installation.md#fpga-firmware).
- **Auto set**: whether it
  [ignores crosstalk on an idle channel](acquisition.md#crosstalk-between-the-channels).
- **Scrollback**: switch the [scrollback](history-testing.md#scrollback) on or off, choose
  how much memory it may take, see how much is in use and clear it.
- **Computer & remote**: keep the screen awake while the scope runs (stops the computer
  blanking the screen while the scope is connected and not stopped), and
  [remote control](../advanced/remote-control.md).
- **About OWNO Scope**: the version, a link to the project's page on GitHub,
  [whether to check for new versions at startup](../installation.md#new-versions), a link
  to the download page, and **Reset UI**,
  which puts the [layout](files.md#setups-and-layouts) back to how it first was.

Adding a language is described in [Development](../development.md#translations).
