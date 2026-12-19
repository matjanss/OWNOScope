# Logging and recording

[Manual](../README.md) › Logging and recording

Two ways to follow a signal over a long time, both under **Logger…** (tool rail or Tools
menu); a [decoded log](#decoded-log) follows a serial line's messages. [Charge counting](#charge-counting), under **Charge…**, adds up the current
through a shunt.

| | Slow logger | Recording every sample |
| --- | --- | --- |
| Keeps | Readings (frequency, voltages and so on) | The samples themselves |
| Gaps | The scope does not look between captures | None |
| Speed | Any timebase | 5 ms/div or slower (up to 100 kS/s) |
| Good for | Drift over hours or days | A complete record of a slow signal |

## Slow logger

![The logger window.](../images/logger.png)

Writes a row of readings at a set pace, each with the **mean, lowest and highest** value
of the captures in that time.

1. Choose **A row**: every capture, or every 0.5 s up to every hour.
2. Choose what to log: the channels, **Math**, and which readings.
3. Press **Log to a file…** (each row is written as soon as it is complete, so nothing
   is lost if something goes wrong), or **Log** to keep the rows in memory and
   **Save CSV…** later.
4. **Stop log** ends it.

The window charts the values, with the mean or the lowest and highest of each row. Up
to 500 000 rows are held in memory; a file keeps them all. With "Measure between them"
on, only that stretch of each capture is read.

- The scope must be **running**; while it is stopped nothing is logged.
- Logging goes on with the window minimised.
- The computer is kept from sleeping (`systemd-inhibit` on Linux, `caffeinate` on
  macOS, on FreeBSD only under GNOME). The window says if it could not do that.
- The logger does not see what happens between captures. For a rare event, use a
  [mask test](history-testing.md#mask-test) or a
  [trigger](triggers.md) in Normal mode.

## Recording every sample

**Logger…** → **Every sample, without gaps** writes each sample of the channels that are
on to a file until you stop it.

1. Set the timebase to **5 ms/div or slower**. The sample rate is that of the timebase;
   the window shows it.
2. Press **Record to a file…**. A name ending in `.wav` gives a WAV file of 32-bit
   numbers; otherwise CSV (`time_s,ch1_V,ch2_V`).
3. Watch the signal on screen meanwhile.
4. Press **Stop recording**.

At 100 kS/s a CSV file grows by about 2.5 MB a second, a WAV file by 0.8 MB.

- The samples are as the scope took them: no filter, averaging, high resolution or probe
  correction. Invert, probe ratio and current display do apply.
- Changing the timebase or a channel, or stopping the scope, ends the recording.
- If the computer is too busy to fetch samples in time (at 100 kS/s within about
  30 ms), the summary counts the **gaps**. In CSV the time jumps there; in a WAV file
  zeros stand in. The length of a gap comes from the computer's clock.
- A WAV file holds at most 4 GB.

Without the window:

    ownoscope --record signal.wav --seconds 60            # 100 kS/s, default settings
    ownoscope --record signal.csv --seconds 600 --setup setup.json

## Decoded log

**Decoded log…** (tool rail or Tools menu) follows one serial line for as long as you
like and writes its messages to a file, for example the NMEA 0183 sentences of a GPS
receiver. The signal is read without gaps, so no message is missed between captures.

![The Decoded log window: channel, baud rate, format, what to read it as and where to write it.](../images/decoded-log.png)

1. Put the line on one of the channels and set the timebase to **5 ms/div or slower** (100 kS/s;
   a baud rate needs four samples a bit, so 9600 baud is fine, 19 200 is the highest standard rate that fits).
2. Choose the channel, baud rate, data bits, parity, stop bits and idle level, what to
   **Read as** (NMEA 0183, Modbus, AT commands, MIDI or plain bytes) and the **File
   format**.
3. Press **Log to a file…** and name the file. Press **Stop log** to end it.

The list shows each message as it comes: the time, how long after the start, what it is,
what it says (NMEA sentences with their fields named) and the note, such as "checksum
ok" or "checksum wrong" (in red). The box above the list filters it by text; the file
is not filtered. The list keeps the newest 5000 messages; the file keeps all of them.

| Format | One line holds |
| --- | --- |
| CSV | `time,elapsed_s,message,content,note,partial` for each message |
| Text lines | the time and the sentence as it came |
| Raw bytes | each byte received (`time,elapsed_s,byte,text,error`), whatever the protocol |
| JSON lines | an object for each message, with the raw text as well |

Each message carries the date and time of the computer (UTC, at the first sample plus
the scope's own time, so it does not drift with the computer's load) and the seconds
from the start of the log.

- A message cut off at the start (the log began in the middle of a sentence, or samples
  were missing) is kept and marked **partial**.
- With bytes read as plain bytes, a message is a run of characters ended by a pause of
  three characters, at most 32 bytes a line.
- If the computer cannot fetch samples in time, the gap counts in the time and the line
  is cut there.
- Changing the timebase while it runs cuts the line too; a timebase too fast to read
  without gaps is said in red.
- The computer is kept awake while the log runs. There is no limit on the file's
  length: the disk is the limit, and a write that fails ends the log with the reason.
- **Decode the scrollback** reads what the [timeline](history-testing.md) has kept (last
  10 s to a day, or all of it) with the same settings and writes the messages to a file
  in the chosen format, with the wall-clock time the signal was taken. Stretches that
  were not read without gaps are joined with the missing time counted; stretches too slow
  for the baud rate or with the channel off are left out and said so. It runs while the
  scope goes on, and can be cancelled.
- Messages cannot be searched over the timeline yet; use the filter, or search the file.

Without the window (every message to the file; stop with Ctrl-C, the file is flushed
four times a second):

    ownoscope --log-decoded gps.csv --baud 9600 --read-as nmea --seconds 3600
    ownoscope --log-decoded gps.txt --format text --channel 2 --setup setup.json

The options are `--channel 1` to `4`, `--baud`, `--data-bits`, `--parity none|even|odd`,
`--stop-bits`, `--inverted` (idle low, RS-232 levels), `--read-as
nmea|bytes|at|midi|modbus-rtu|modbus-ascii`, `--format csv|text|raw|json`, `--setup`
(for the timebase; without it 5 ms/div), `--seconds` and `--demo`.

## Charge counting

![The charge window.](../images/charge.png)

**Charge…** (tool rail or Tools menu) adds up the current through a shunt resistor into
**mAh**, and with the voltage on CH2 also into **mWh**, for example to measure what a
device takes or how much a battery gives.

### Wiring

The two ground clips are joined inside the scope. For a battery feeding a load:

![A shunt in the negative lead, both ground clips at the battery's negative terminal.](../images/shunt-wiring.svg)

1. Put the shunt in the **negative** lead, between the battery and the load.
2. Both ground clips go to the **battery's negative** terminal.
3. CH1's tip goes to the other side of the shunt (the load's negative).
4. For energy and a discharge curve, CH2's tip goes to the **battery's positive**
   terminal. This is the battery's voltage, so the energy includes what the shunt takes.

On a VDS1022 without isolation (not the VDS1022i) the ground clips are connected to the
computer's ground. Make sure that the circuit may be connected to it.

### Counting

1. Set CH1 to **DC** coupling and a V/div that holds the highest current: beyond the
   screen the count is too small, and the window says so.
2. Enter the shunt in **Shunt on CH1** (1 Ω is 1000 mV/A). It is the channel's current
   sensitivity, the same as under [current display](acquisition.md#measuring-current).
3. With **no current flowing**, press **Zero**.
4. Press **▶ Start**. It begins from nothing each time.
5. **■ Stop** ends the count; the totals and curves stay. **Save CSV…** saves the points:
   time, current, voltage, mAh, mWh and the share of time seen.

The window charts the current, the charge counted, and with CH2 the voltage against the
charge (the discharge curve). The count goes on with the window closed, and the computer
is kept from sleeping. It is **not written to a file as it goes**: save it before closing
the program. A current flowing the other way counts as negative.

### How much to trust it

| How the signal is read | What is counted |
| --- | --- |
| 5 ms/div or slower, [scrollback](history-testing.md#scrollback) on (or while recording every sample) | **Every sample.** The window says "every sample" |
| Faster, or the scrollback keeping captures only or nothing | An **estimate**: the mean of each capture stands for the time since the one before. The window says what share of the time was seen |

- For loads that come and go (a radio that wakes now and then) count every sample. An
  estimate is only as good as the captures are typical.
- At 5 ms/div the scope samples 100 000 times a second. Pulses shorter than 10 µs can
  fall between samples.
- When estimating, use trigger mode **Auto**: in Normal mode one capture would stand for
  the whole wait.
- While the scope is stopped or disconnected nothing is counted, and that time is left
  out.
- **Small currents.** The scope's zero is off by up to 0.8 converter steps, which
  **Zero** takes off. At 5 mV/div that is about 0.16 mV: 1.6 mA with a 0.1 Ω shunt,
  38 mAh a day. Noise averages out, a drifting zero does not. A larger shunt helps. Take
  the zero again after changing CH1's settings; the window reminds you.
- The accuracy is that of the shunt and of the scope's gain (see
  [calibration](maintenance.md)); the converter has 8 bits.
