# Logging and recording

[Manual](../README.md) › Logging and recording

Two ways to follow a signal over a long time, both under **Logger…** (tool rail or Tools
menu). [Charge counting](#charge-counting), under **Charge…**, adds up the current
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

## Charge counting

![The charge window.](../images/charge.png)

**Charge…** (tool rail or Tools menu) adds up the current through a shunt resistor into
**mAh**, and with the voltage on CH2 also into **mWh**, for example to measure what a
device takes or how much a battery gives.

### Wiring

The two ground clips are joined inside the scope. For a battery feeding a load:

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
