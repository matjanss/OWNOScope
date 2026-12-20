# Files, export and reports

[Manual](../README.md) › Files, export and reports

Everything here is behind two buttons in the top bar: **Open** (the folder) reads files,
**Save and export** (the downward arrow) writes them.

## Which to use

| You want to | Use |
| --- | --- |
| Look at this capture again later, in this program | [Save CSV](#capture-files) |
| Keep your measurement settings, or the look of the window | [Save setup, Save layout](#setups-and-layouts) |
| Put a picture in a document | [Save image](#pictures) |
| Work on the data in another program | [Export](#export) |
| Hand someone a test result | [Test report](#test-report) |

## Capture files

**Save CSV…** writes the part of the capture on screen. **Open capture…** (or `--open`
on the command line) shows a saved file in place of the live signal: zoom, cursors,
readings, spectrum and decoding work on it. **Run** goes back to the live signal and the
settings it had.

The first line, `# OWNOScope {…}`, holds the settings the capture was made with (the
timebase in seconds per division) and what the screen showed; skip it in other programs.
(That spelling of the name is kept so that all versions read each other's files.) Below
it is plain CSV: `time_s` from the trigger point, then `ch1_V` and `ch2_V` (`_A` for a
current channel). A [series](history-testing.md#scrollback) saved from the scrollback holds one
such block after the other. Files without the first line open too, with timebase and
scales chosen to show the whole signal.

## Setups and layouts

Two kinds of JSON file keep your settings, saved from **Save and export** and loaded
from **Open**:

| | Holds | Put back to the first start by |
| --- | --- | --- |
| **Setup** (**Save setup…**, **Load setup…**) | The measurement: channels, timebase, trigger, cursors, math, decoders, measurements and the settings of the analysis tools | **Reset setup…**, in the same menus; it asks first |
| **Layout** (**Save layout…**, **Load layout…**) | How the interface looks and where things are: theme and sizes, the parts of the window shown, [the icon rail](../overview.md#the-icon-rail), the width of the settings panel, the look of the graphs (traces, grid, colours, persistence, split screen, XY view, spectrogram colours and 3D view), where [boxes of text](display.md#moving-the-boxes-of-text) were dragged to, and which views and tool windows are open | **Settings → About → Reset UI** |

Neither file changes the other kind's settings, nor how the program behaves (language,
folder, Run starts in Auto, the scrollback's keep and memory and the like). Neither
reset touches calibration, firmware or saved files; Reset setup keeps the source.

A setup is handy for jobs you do repeatedly, and is used by the
[command line](../advanced/command-line.md) with `--setup`. A setup saved by an older
version holds a layout as well, which is no longer taken from it. (A
`--screenshot` takes a whole file as written: it starts from a fresh window.)

## Pictures

| Entry | Gives |
| --- | --- |
| Save image… | A PNG picture of the window |
| Save whole capture as image… | An SVG drawing of every sample of the record, also what lies beside the screen. It stays sharp at any size |

## Export

**Export** writes the part of the capture on screen:

| Format | Contents |
| --- | --- |
| Text (`.txt`) | Tab separated: `time_s`, `ch1_V`, `ch2_V` (`_A` for current) |
| Excel (`.xlsx`) | The same columns on one sheet |
| NumPy (`.npy`) | A 64-bit array, one row per sample, the same columns (`numpy.load`) |
| WAV (`.wav`) | 16 bits, one sound channel per scope channel, at the real sample rate; full scale is the furthest the converter reaches from 0 V at that range |
| Oszi (`.oszi`) | For Oszi Waveform Analyzer |
| VCD (`.vcd`) | For GTKWave and other logic viewers: each channel as a wire (0 and 1) and as a real number (its voltage), times in nanoseconds from the first sample |
| sigrok session (`.sr`) | For PulseView and `sigrok-cli`: logic channels `CH1`, `CH2` and analog channels `CH1_V`, `CH2_V` |

The 0 and 1 of the last two are made with the decoder's
[thresholds](decoding.md#thresholds). A channel with no signal to tell them from, such
as a steady one, has only its voltage; if the other channel is exported, sigrok then
numbers the logic channels from it alone.

Other lists have their own save buttons: decoder results, trend and histogram, logger,
Bode points, spectrogram, jitter values and power harmonics.

## Test report

**Test report…** writes one web page (HTML) with a picture of the window, the channel
and trigger settings, the chosen readings with their statistics, the delay and the
[mask test](history-testing.md#mask-test) counts. **Print report…** opens the same page
in the browser, from which it can be printed or saved as PDF.

## OWON's files

**Open capture…** also reads files of OWON's VDS1022 software:

- **BIN** (one screen) and **CAP** (a recording): the frames of a CAP file become the
  captures of the [scrollback strip](history-testing.md#scrollback), so each step is one
  frame. The times of the frames are not known. A CAP file holds a highest and a lowest value for each stretch of time (2000
  pairs per frame); each pair is shown as its middle, so a pulse shorter than a stretch
  shows at half its height at most.
- OWON's **CSV**, with times and values in the units of its header.

Files of other scope models are refused. Writing OWON's formats is not supported.

## Sound and .oszi files

**Open capture…** also reads **WAV** files (8 to 32 bit PCM or 32 bit float, the first
four channels, full scale reading as 1 V) and the **`.oszi`** files of Oszi Waveform
Analyzer (the first four channels; digital ones read as 0 and 3.3 V). A file is shown
whole, up to 4 million samples a channel: zoom to look closer. For sound that draws
pictures, see the [phosphor screen](display.md#phosphor-screen).

## Sound input

> **Not yet verified:** the sound input has been tried only on one Mac (its microphone,
> 48 kS/s) and with silent devices. See
> [what has been tested](../about.md#functions-not-fully-proven).

**Settings → Scope connection** → **Sound input** records from the computer's sound input in place of
the scope (left is CH1, right CH2). 1 V stands for full scale; nothing says what voltage
that really is, so levels are fractions of full scale (0 dBFS is 1 V).

**Which input and which rate** are chosen in the [Audio tests](audio-tests.md#the-input)
window (the Settings page has a button to it): the **Device** from a list of the system's
inputs, or typed, and the **Sample rate** among those the device takes. The program uses the
system's sound library for it, so nothing needs installing; where the library cannot be
used and the usual input at 48 kHz is wanted, the recording programs are the way out
(`arecord` on Linux, `rec` or `ffmpeg` on macOS, `sox` on Windows and FreeBSD).

The sound input has **one timebase of its own rate** (shown in the timebase list, the
fastest with that exact rate): there each sample is as the card made it, nothing is
interpolated, and every sample can be recorded without gaps (what the audio tests do). Other
timebases show means of the samples. Recording runs only while this source is chosen and
running. Recording keeps all 16 bits of the card. Reading without gaps for scrollback, the
decoded log and the charge count is not yet done for it (the timeline's store keeps a byte of each
sample: run 107 widens it); at this timebase the screen shows ordinary captures meanwhile.

## Editing a capture

To cut a capture down or rearrange it:

1. **Stop**.
2. Choose **time cursors** and place them around a stretch.
3. Under **Edit**: **Cut**, **Copy**, **Paste** (at the first cursor), **Delete** or
   **Keep only**. **Undo** takes a step back.

The result is shown like an opened file; save it with **Save and export**. **Run** goes back
to the live signal.
