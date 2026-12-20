# Overview

[Manual](README.md) › Overview

## A first measurement

The scope has a probe compensation output that gives a square wave of about 1 kHz. It is
a handy first signal.

1. Plug the scope in and start the program. The status pill at the top should name
   the scope ("VDS1022"). If it reads "DEMO SIGNAL", see
   [Troubleshooting](troubleshooting.md).
2. Connect the probe of CH1 to the probe compensation output. Set the switch on the
   probe, and **Probe** on the CH1 card, to the same value (×1 or ×10).
3. Press **Auto set** (or the A key). The program chooses volts/div, time/div and the
   trigger level, and the square wave stands still on the screen.
4. Read frequency, voltages and times in the table under the screen.
5. Turn the knobs: change time/div with the mouse wheel over the screen, drag the
   coloured marker on the left to move the trace, and the orange marker on the right to
   move the trigger level.
6. Press **Stop** (space bar) to freeze the picture and look at it at leisure.

> **Before connecting anything else:** the ground clips of the probes are joined to each
> other, and unless your scope's USB connection is isolated (OWON sells the VDS1022i
> as the isolated model), to the computer's ground. Never clip a ground to anything
> that is at another voltage, and never connect a probe to the mains.

## The window

![The main window with the demo signal: two traces, the measurements and delay below them, the tool rail on the left and the inspector on the right](images/overview.png)

| Part | What it holds |
| --- | --- |
| Top bar | On the left **Run** / **Stop**, **Single**, **Force** and **Auto set**; in the middle the [status pill](#the-status-pill); on the right **Open** (the folder), **Save and export** (the arrow), the **Tools** menu, **Settings** (the gear) and **Help** (the question mark: this manual on GitHub, keyboard shortcuts, the device log, About) |
| Icon rail (left) | Shortcuts, at first: the views of the screen (spectrum (FFT), spectrogram, XY plot, zoom window, trend), the scrollback strip (film strip) and the measurements under the screen (table), the analysis windows (eye diagram, jitter, power, Bode plot, counter) and testing and collecting (mask test, logger, decoded log, trigger hunt, charge, search, probe compensation). Point at an icon for its name; a lit tile means it is open. You can [choose your own](#the-icon-rail) |
| Screen (centre) | The traces: 10 divisions wide, 8 high. Spectrum, zoom and XY views share this area when switched on. The buttons in the top left corner set [how the screen looks](features/display.md#screen-settings), hold the [reference traces](features/display.md#reference-traces), and open [cursors and math](features/measurements.md#cursors) (ƒ) and [serial decoding](features/decoding.md) (01/10); these two are lit while what they set is on. Each view has [its settings](features/display.md) in its own corner. The labels along its top give each trace's volts per division (and coupling, probe or invert where they are not the plain case), on the right the time per division and the time at the middle of the screen, counted from the trigger. The tabs at the edges are each channel's zero level (left) and the trigger level (right): drag them; the triangle at the top is the trigger moment |
| Under the screen | The measurements table with [its settings button](features/measurements.md), delay results, decoder list, the [scrollback strip](features/history-testing.md#scrollback) with the captures |
| Inspector (right) | Cards for **CH1** and **CH2**, **Timebase** and **Trigger** |

The channel cards hold volts per division (with **Auto**, auto range, beside it),
coupling (AC, DC or GND), the probe's ratio, the software filter with its cut-off (both
typed into their box, or picked from its list), and the position of the 0 V line (**0**
centres it). The arrow at the bottom of a card folds the two cards of its row: the switch, volts per
division and coupling stay. The `>` beside the channel's number folds them further, to
one line with the channel's number, name and switch. With four channels, each row of two folds on its own. A channel that is switched off keeps its card, greyed. The
name you give a channel shows on the screen, not on its card. The card of the trigger's
source channel has an accent outline. The
**Timebase** card holds time per division, the place of the trigger point, the acquire
mode and averaging. The **Trigger** card has three tabs:
[Regular](features/triggers.md), [Alternate](features/triggers.md#alternate) and
[Software](features/triggers.md#software-triggers). Click the title of the Timebase or
the Trigger card to fold it to one line that still says how it stands, such as
"200 µs · 2.500 MS/s" or "CH1 ↑ 1.600 V · Auto".
Under them, folded at first, is the [Signal generator](features/generator.md) card.

The three dots (**…**) open a menu with the settings needed less often: a channel's name,
invert, correction and current display; the trigger's pulse width, edge time, video
settings, holdoff and the multi port.

### Cursors, math and decoding

The **ƒ** and **01/10** buttons in the screen's top left corner open **Math & cursors**
and **Serial decode** as small windows over the graph. They stay open while you work, both
at once if you like: drag one aside by any empty place in it, and close it with its **×**
or its button. The window you moved is put back where you left it.

While something is being recorded, logged or mask-tested, a red line under the cards says
so. In a low window the inspector scrolls.

Drag the left edge of the inspector to make it wider. The arrow on that edge hides the
panel; the same arrow, at the window's right edge, brings it back. Turn the mouse wheel over a
V/div or time/div control, or over the trigger level, to change it.

### The icon rail

**Settings → Appearance → Icon rail** puts the rail together. **On the rail** lists what it
holds, from top to bottom: drag a row to move it (or use its arrows), and take it off with
**×**. **Available** lists everything else that can go on it; **+** adds it at the bottom:

- every view and tool window;
- every part of the window that can be hidden, the readout at the pointer too, and the
  Settings window;
- **Run**, **Single**, **Force**, **Auto set** and **Identify**;
- every item of the **Open** and **Save and export** menus (**Export** opens its list of
  formats);
- the scrollback settings, the self-test and calibration, and the items of the **Help** menu;
- a **Separator**, a line between two groups, as many as you like.

![The Settings window's Icon rail tab: the entries on the rail at the left, the available ones at the right.](images/icon-rail.png)

**Standard rail** brings back the rail of a first start. The rail is part of the
[layout](features/files.md): layout files keep it, and **Reset UI** restores it.

The **Tools** menu lists the views, tool windows, self-test and calibration by name, in
groups: views of the screen; analysis of a signal; serial lines and events; what runs for a
long time; the scope and its probes.

### Showing less

Parts of the window can be hidden to give the screen more room:

| Part | Switched in | Also |
| --- | --- | --- |
| Settings panel (inspector) | **Settings → Appearance → Look** | The arrow on its edge |
| Tool icons | **Settings → Appearance → Look** | |
| Measurements | **Tools** menu | The table icon on the rail; the × on its panel |
| Scrollback strip | **Tools** menu | The film strip icon on the rail; the × on its panel |
| Readout at the pointer | The screen's [settings popup](features/display.md#pointer-readout) | |

The top bar always stays, so its **Tools** menu and **Settings** button bring everything
back; the keyboard shortcuts work with the parts hidden. Hiding the scrollback strip does
not stop the scrollback: it keeps what
[it is set to](features/history-testing.md#scrollback), and PgUp, PgDn and the search
still reach it. A message the program has for you still shows under the screen with the
measurements hidden. **Settings → About → Reset UI** shows every part again.

### Windows of their own

The mask test, logger, charge counter, trend, Bode plot, spectrogram, settings and the other tools open
as separate windows. Put them beside the main window or on another monitor. Keyboard
shortcuts work in the main window. A separate window is redrawn up to ten times a
second, and when you use it, so open windows add little to the processor load (the
frequency list adds the most, for its phases).

The pin at the top right of such a window keeps it above the other windows (**always on
top**), also above the main window; each window remembers it. Wayland (the usual Linux
desktop today) does not let a program do this, so there the pin is greyed: the window's
own menu does it instead (Alt+Space → **Always on Top** in GNOME, or right-click the
title bar).

On macOS the menu bar has a **Window** menu: it lists every open window, the minimized
ones too, so a view hidden behind the others can be brought forward; it also has
**Minimize**, **Zoom** and **Bring All to Front**.

## Run, Stop and trigger modes

The scope records a stretch of signal, called a **capture**, shows it, and records the
next. Between two captures it does not look.

| Button | Key | What it does |
| --- | --- | --- |
| Run / Stop | Space | Starts and stops capturing; Run sets the trigger mode to Auto ([unless switched off](features/triggers.md#basics)). A stopped capture can be zoomed, measured and decoded |
| Single | S | Waits for one trigger, shows that capture and stops |
| Force | F | In Normal and Single mode: captures now without waiting for the trigger |
| Auto set | A | Finds ranges, timebase and trigger for the signals; press again to cancel |

The trigger decides which moment of the signal appears at a fixed place on the screen,
so that a repeating signal stands still. See [Triggers](features/triggers.md).

## The status pill

![The status pill with the scope connected: its name, sample rate, record length and capture rate.](images/status-connected.png)

![Without a scope the pill says so and the demo signal is shown.](images/status-demo.png)

| It says | Meaning |
| --- | --- |
| VDS1022 | The scope is in use (green dot); the sample rate, the record length and the captures per second ("fps") follow. Where the [scrollback strip](features/history-testing.md#scrollback) is hidden, or keeps nothing, the share of the time those captures see comes after them ("% seen"). Point at the pill for the serial number and board version |
| Waiting for trigger | No capture has met the trigger yet (orange dot) |
| Connecting to the scope… | It was found and is being set up (with an address: [Scopes on the network](advanced/network-instruments.md#what-the-status-says)) |
| Scope found — it needs its firmware | See [FPGA firmware](installation.md#fpga-firmware) |
| Looking for the scope… | None found yet; plug it in |
| DEMO SIGNAL — no scope connected | The screen shows made-up signals |
| Sound input | Signals come from the computer's [sound input](features/files.md#sound-input) |
| File … | A saved capture is shown; Run goes back to the live signal |

Under **Settings → Scope connection** you choose where signals come
from: **Auto** (the scope when plugged in, otherwise the demo signal), **Scope only**,
**Demo** or **Sound input**. With **Scope only**, the list below it says which scope:
**Any scope**, or the one now open, by its connection string (such as
`owon-vds:usb:VDS1022I25070527`, the serial number on its label). With several scopes
plugged in, that opens only this one. An address can be typed into it too; USBTMC instruments
plugged in are listed, and **Search the LAN** lists the instruments found there: see
[Scopes on the network](advanced/network-instruments.md). The program notices a scope being plugged in at
once (on FreeBSD within 1.5 s).

The **Settings** window has a section per subject: Appearance, Language, Files, Scope
connection, Run and auto set, Computer & remote, and About.

![Settings, Appearance: theme, accent colour, density and the panels to show.](images/settings-appearance.png)

![Settings, Scope connection: which source to use, calibration and the firmware.](images/settings-connection.png)

![Settings, Files: where captures and setups go, and the formats.](images/settings-files.png)

![Settings, Run and auto set.](images/settings-auto-set.png)

![Settings, Computer and remote: keeping the computer awake and the SCPI port.](images/settings-computer.png)

## Trying it without a scope

The demo signal is a 1 kHz logic square wave on CH1 and a delayed, smoothed copy on CH2:
enough for the spectrum, zoom, XY and the readings. Windows that need something else get
a signal of their own when opened, with a timebase that shows it. Closing the window puts
the standard signal and your settings back; what you changed meanwhile stays. With
several open, the one opened last decides. This happens only on the demo signal, and not while it is stopped.

The demo signal behaves as if it were wired straight to the scope's inputs: with
**Probe** at ×10 its 3.3 V square shows as 33 V, as on the scope with a ×1 probe. Roll
mode, the scrollback and recording to a file work on it as on the scope.

| Open | The demo signal becomes | Also set |
| --- | --- | --- |
| Spectrogram | A tone on CH1 that steps between 500 Hz and 8 kHz | 2 ms/div, 12.5 kHz across the picture |
| Eye diagram | Random bits at 100 kbit/s | 20 µs/div |
| Jitter | 20 kHz with edges that come early and late | 20 µs/div |
| Power | 50 Hz on CH1, a lagging, distorted current on CH2 | 20 ms/div, 1 V/div, CH2 shows Amps |
| Bode plot (not Sweep) | A square wave, and the same through a 3 kHz low-pass | 200 µs/div |
| Frequency counter | 12.5 kHz | 50 µs/div |
| Probe compensation | A probe that goes from over- to under-compensated and back | 200 µs/div |
| Mask test | The square wave with a spike now and then | 200 µs/div |
| Search | Short pulses and runts among the periods | 200 µs/div |
| Trend, Logger | Frequency and amplitude that wander | 200 µs/div |
| Decode: UART | "Hello!" on CH1 and "OWNO" on CH2, 9600 baud | 1 ms/div |
| Decode: I2C | A write to address 50: 00 A5 FF (SCL on CH1) | 50 µs/div |
| Decode: SPI | A5 3C 0F (clock on CH1) | 50 µs/div |

The other decoders have no demo signal.

## Mouse

| Action | Effect |
| --- | --- |
| Point at the screen | Reads the time and, per trace, the level at the pointer and the signal at that time. With cursors on, also the distance from both |
| Drag a coloured marker on the left | Moves that channel up or down |
| Drag the orange marker on the right | Sets the trigger level |
| Drag the triangle on top | Moves the trigger point left or right |
| Turn the wheel over the screen | Changes time/div (away from you: faster) |
| Shift + wheel over the screen, or drag with the right button | [Looks along](features/display.md#looking-along-the-signal) the signal, within a capture or recording and on to the ones next to it. Volts/div is changed with the arrow keys or the channel cards |
| Ctrl (⌘) + wheel over the screen | Moves the trigger point, a fifth of a division a notch (away from you: to the right) |
| Drag over an area of the screen | [Zooms](features/display.md#zoom) into it (a flat drag zooms in time only) |
| Double click | Puts a moved view back where the moving started; otherwise goes back one zoom step |
| Drag a cursor line | Moves the cursor, on the scope screen or in the zoom window |
| Drag a box of text on a graph | [Moves it](features/display.md#moving-the-boxes-of-text) out of the way; a double click on it puts it back |
| Drag the border between the screen and the zoom window or spectrum below it | Gives the one more height and the other less; the program remembers it |
| Double click that border | The usual heights again |

## Keyboard

F1, or **Help** → **Keyboard shortcuts**, shows this list.

![The keyboard shortcuts window.](images/shortcuts.png)

| Key | Action |
| --- | --- |
| Space | Run / Stop |
| S | Single capture |
| F | Force trigger (Normal and Single) |
| A | Auto set / cancel |
| ← → | Time/div: faster / slower |
| ↑ ↓ | CH1 trace larger / smaller (volts/div) |
| Shift ↑ ↓ | CH2 trace larger / smaller |
| Hold 1 to 4, ↑ ↓ | That channel's trace larger / smaller |
| 1 2 3 4 | Switch CH1 to CH4 on or off |
| E | Trigger edge: rising / falling |
| H | Trigger level to half of the signal |
| C | Cursors: off / time / level |
| Ctrl (⌘) arrows | Move the first cursor; with Shift ten times as far |
| Alt arrows | Move the second cursor |
| Ctrl (⌘) ← → | Without time cursors: trigger position, a tenth of a division; with Shift ten times as far |
| Ctrl (⌘) PgUp PgDn | Trigger level up / down a tenth of a division; with Shift ten times as far |
| Ctrl (⌘) 1 2 | Trigger source CH1 / CH2 |
| PgUp PgDn | Scrollback: one capture back / forth |
| Shift PgUp PgDn | Scrollback: a screen's width back / forth |
| End | Scrollback: to the oldest kept |
| Home | Back to the live signal, and a [moved view](features/display.md#looking-along-the-signal) back to its place ([moving about the scrollback](features/history-testing.md#moving-about)) |
| Esc | Closes what was opened last in the main window: the zoom window, the spectrum, the XY plot, the settings panel, the measurements, the scrollback strip, the settings of cursors and math or of decoding. What was there from the start stays, and so do separate windows. With a menu or dialog open, Esc closes that |
| N / Shift N | Search: next / previous match |
| F1 | The list of keys, and what the mouse wheel does |

Keys are ignored while a control has the keyboard focus, for example while you type a
number.

## What is remembered

Settings are kept between starts. To keep several arrangements, save them as files
([setups and layouts](features/files.md#setups-and-layouts)). Reference traces and
the scrollback are gone when the program closes unless you save them.

## If something goes wrong

**Help** → **Device log** shows what passed between the program and the scope. "Copy all"
copies it, to send along with a report. See [Troubleshooting](troubleshooting.md).
