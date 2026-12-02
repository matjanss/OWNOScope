# Logging and recording

[Manual](../README.md) › Logging and recording

Two ways to follow a signal over a long time, both under **Logger…** (tool rail or Tools menu).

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
2. Choose what to log: **CH1**, **CH2**, **Math**, and which readings.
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
