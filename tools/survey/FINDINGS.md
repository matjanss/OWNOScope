# What the survey found: SDS1104X-E, firmware 8.1.6.1.35R2 (run 80, levels 0 to 6)

The survey of 2026-12-14 (`survey.py … run --levels 0-6`, one run folder resumed after each
stall, plus a short run of `auto_no_trigger`), over a raw socket (port 5025) across the internet.
C1 had the owner's 1 kHz probe-compensation square on a ×10 probe (0 to 3.1 V); C2 to C4 had
nothing that was looked at (level 7, the other channels, comes later). The run folders are not
committed (they hold the serial number); this file is the summary, written for whoever writes the
new driver (runs 81 to 84). "Seen" means seen in this run; where the run cannot tell, it says so.

## The stalls: what a driver must never do, and must survive
The scope hung seven times: each time a waveform fetch got no byte in 120 s (once the scope closed
the connection instead), then `*IDN?` on a new connection got no answer for 60 s, and the owner had
to switch it off and on. Once more it recovered by itself.

| where | what was sent | depth, time base |
|---|---|---|
| `new_capture` | the first fetch after 6 s of `INR?` polls every 50 ms (48 fetches at 7K before it) | 700K, 1 ms/div |
| `timebases` | `TDIV 2NS`, then a fetch (twice: at 700K and at 7K) | 2 ns/div |
| `new_capture`, single-shot cycles | the 8th of back-to-back cycles (`TRMD SINGLE`, wait for `Stop`, two fetches) | 7K, 1 ms/div |
| `timebases` | a fetch while `SAST?` said `Arm` | 7K, 50 s/div |
| `level_vs_edge` | the 22nd fetch in a row, 3 per trigger level, no pause between | 700K, 500 µs/div |
| `acq_modes` | `ACQW AVERAGE,4` after fetches in PEAK_DETECT, then `ACQW?`: the scope closed the connection | 70K, 500 µs/div |
| `capture_rate` (recovered) | a fetch in a series of fetches as fast as possible | 70K, 1 ms/div |

- Every hang but the `ACQW` one was a waveform fetch that got nothing. Single fetches at 700K worked
  every time (the `scaling` and `wfsu` experiments fetched 700K records many times, a few seconds
  apart). What brought the hangs is **long series of fetches with little time between**, plus the two
  time bases above. Depth makes it likelier but is not the cause alone (one hang at 7K).
- The survey opened **a new TCP connection for every fetch** (closed, 0.3 s pause, connected), a
  precaution from owners' reports that repeated `WF?` on one socket froze other Siglents. The first
  round (2026-12-13) fetched on one socket and got about 15 captures a second at 7K without a
  hang. So the connection churn itself may be a cause; nothing here tells. This is the first thing
  to try when there is a scope to try it on.
- **Lone lost answers**: five read-only queries (`HMAG?`, `C4:INVS?`, `C2:ATTN?`, `C1:VDIV?` and one
  at the start of `new_capture`) got no answer in 5 s once, with the scope answering normally before
  and right after. The owner's online check (a script connecting and sending `*IDN?`) may have been
  running then and taking the scope's one connection; in the last six starts there were none
  (whether the check was stopped then is not known here). A driver must still survive one: time out, reconnect, go on, never send the command twice
  without knowing whether it took.
- Never sent (README, "Never sent"): `SANU?` without a channel, `SANU? C2`, `SANU? C4`, `SXSA?`,
  `SXSA ON|OFF`, `COMM_HEADER?`, `:FORMat:DATA?`, `:TIMebase:DELay?`; `TDIV 2NS`; a fetch at 50 s/div
  and slower; `ACQW AVERAGE` and `HIGH_RES` in a capture loop (the app does both in software).
- **Depth: 70K at most for the driver** until a series of deeper fetches has been shown to work
  (user, 2026-12-14: 700K and deeper are "experimental, issues likely").

## Connection and framing
- Line feed ends answers; a command ending in CR LF is taken too. No stray bytes after any answer.
- `CHDR SHORT`: answers carry the short header (`TDIV 5.00E-04S`); long-form names are answered
  too (`TIME_DIV?` gives `TDIV 5.00E-04S`).
- Queries are answered in 7 to 15 ms (over the internet, 6 to 8 ms round trip); 30 in a row with no
  pause all came back. A few take longer: `SARA?` 20 to 40 ms, `Cn:ATTN?` 25 to 45 ms, `TRPA?` 75 ms.
- `*OPC?` answers at once (`1`); after a setting it holds the answer until the setting is done:
  0.2 to 0.3 s after `TDIV`, 0.14 to 0.36 s after `Cn:TRA`, 0.1 s after `ACQW SAMPLING`,
  0.09 s after `STOP`, under 0.03 s after `TRMD` and `MSIZ`.
- Settings are answered by nothing. A setting takes effect at once: in level 4 every setting read
  back at once and 1 s later gave the same answer.

## A waveform and what it means
- `C1:WF? DAT2` answers `C1:WF DAT2,#9<9 digits><signed bytes>\n\n`; the length is the number of
  points (one byte each).
- **Volts = code × vdiv / 25 − offset**, with vdiv and offset as `Cn:VDIV?` and `Cn:OFST?` answer
  them (at the probe tip). It agrees with the scope's own `PAVA` within one or two codes at nine
  settings from 0.2 to 5 V/div.
- The codes reach about ±125 (= ±5 divisions); a signal above the screen comes as 124, not as a
  separate code. The survey's "clipped" count (codes ±127) never counted any.
- `WFSU SP,<step>,NP,<points>,FP,<first>` on a stopped record: `NP 0` gives the whole record (and
  then `FP` is ignored); otherwise the points are `record[FP::SP][:NP]`, exactly. `SP 0` is read
  back as `SP 1`. A stopped scope gives the same record on every fetch.
- Points per record (`SANU? Cn` and the fetched length agree): at 7K and 2 µs/div and slower,
  7000; faster, only what the 14 divisions hold at 500 MS/s (70 points at 10 ns/div). With the
  record time fixed at 14 divisions, the rate is depth / (14 × time base), at most 500 MS/s:
  - time bases taken: 5 ns/div up to 100 s/div in 1-2-5 steps; `1NS` was not taken (read back as
    another value), `2NS` hangs a fetch
  - at 100 ms/div and slower two fetches 1 s apart were identical (the scope is still filling the
    record; `SAST?` says `Arm` from 500 ms/div), so a capture there takes 14 × the time base
- Depths (`MSIZ`): **an unavailable depth is ignored, with no error: the scope keeps the one it
  had.** Which are available depends on the channels:
  - C1 and C2 on, or all four: 7K, 70K, 700K; 7M was taken once with all four on and refused once
    (the second time looks right; not resolved)
  - one channel of each pair (C1 alone, or C1 and C3): 14K, 140K, 1.4M (14M refused), at twice the
    rate (2 MS/s at 14K and 500 µs/div; 1.4M gave 1.75 M points at 250 MS/s)
  - so switch channels first, then set the depth, then read `MSIZ?` back. (The survey's restore did
    it the other way round, which is why `MSIZ` "was not put back" twice.)
  - `SANU?` is the number of points that will come, not the depth (1.75 M at `MSIZ 1.4M`).

## Settings
- Every setting read back as sent in level 3 (sent back as it was). The only one that changed:
  **`Cn:TRLV` is answered at the probe tip but taken at the input**: sent back as read with a ×10
  probe it became ten times larger. Send it divided by `Cn:ATTN`; read it as it comes.
- Volts/div are continuous, not a list: 1.5 V, 0.97 V, 3.3 V (read 3.32 V) and 0.123 V (read 0.122 V)
  were taken. The smallest with a ×10 probe was 5 mV (500 µV and 2 mV read back as 5 mV), the
  largest tried 10 V. `Cn:VDIV` is at the probe tip both ways.
- Offsets in steps of vdiv/50 (at 10 V/div: 0.5 V became 0.6 V, 0.05 V became 0).
- `Cn:ATTN` takes 0.1 to 10000; `Cn:CPL` D1M, A1M, GND; `Cn:SKEW` ±1 to ±50 ns; `Cn:UNIT` A or V;
  `Cn:INVS`; `BWL C3,ON` (per channel, answered for all four); `XYDS` (takes 0.6 s); `TRDL` ±10 µs to
  ±2.5 ms tried; `AVGA` 4 to 1024; `BUZZ`; `SCSV`. A zero delay is read as `-0.00E+00S` or
  `0.00E+00S`: compare numbers, not text.
- `ACQW` SAMPLING, PEAK_DETECT, AVERAGE,4, AVERAGE,16 and HIGH_RES were all taken and read back in
  level 4 (one at a time, with nothing fetched). In `acq_modes`, after fetches in PEAK_DETECT,
  `ACQW AVERAGE,4` was followed by the scope closing the connection and hanging.

## The acquisition states
- `SAST?` answers `Trig'd`, `Ready`, `Arm`, `Stop`, and **`Auto`** (in Auto mode while nothing
  triggers). `TRMD?` answers `STOP` after `STOP` and after a single capture has ended.
- Auto, with a signal that triggers: `Arm`, `Trig'd`, `Ready` in turn. Auto with a level the signal
  never reaches: `Auto` and `Ready` in turn, a new free-running capture about every 0.1 s at 1 ms/div
  (the state toggles that often; the first change after 1.3 s); two fetches 1 s apart differed. Normal with such a level: `Arm`, then `Ready`, and no
  capture comes. Normal with a signal: `Arm` and `Trig'd` in turn.
- `TRMD SINGLE` with a signal: `Stop` after 0.12 to 0.22 s at 1 ms/div. `ARM` after `STOP` went
  `Arm`, `Ready`, `Stop` (the first round saw it do nothing; whether it took a new capture was not
  checked).
- There is no command to force a trigger in the guide; Auto is the way.

## Telling a new capture from an old one
`INR?` bit 0 (1, "new signal acquired", cleared by reading) and bit 13 (8192, "trigger is ready")
are the only signs; `WF?` carries no counter or time.
- **Bit 0 agrees with the samples every time it was tried**: in Auto at 1, 10, 100 and 500 ms/div,
  a fetch whose samples differ from the one before always had bit 0 set since the read before it,
  and none without it. Polled every 50 ms it was set in 100 of 101 polls at 1 ms/div, in 41 at
  10 ms/div (one capture each 0.14 s = 14 divisions), 4 in 6 s at 100 ms/div (each 1.4 s), 1 at
  500 ms/div. It is set in Auto's free-running captures too, and clear in Normal when nothing
  triggered (`INR 8192`).
- The single-shot cycle (`INR?` to clear, `TRMD SINGLE`, wait for `Stop`, fetch) gives exactly one
  new capture: `INR 8193` at `Stop`, then `0`; two fetches of it identical; each cycle's samples
  new. Five cycles 2 s apart worked; ten back to back hung the scope at the eighth.
- So a driver can run in Auto or Normal and fetch when bit 0 is set, as long as nothing else reads
  `INR?` (a reading clears it).

## Capture rate
At 7K and 1 ms/div: 2.4 fetches a second running (all different), 2.0 single-shot cycles a second,
130 `SAST?` a second. These are the survey's rates, with a new connection and a 0.3 s pause for
every fetch: the scope's own are higher (the first round, on one socket: about 15 a second at 7K,
13.6 at 70K). The 70K series hung. Over the internet a 70K record takes about 0.04 s to arrive,
7K 0.02 s, 700K 0.3 s.

## Trigger
- **The delay's sign: the trigger edge stands at the centre + `TRDL` × sample rate** (positive
  `TRDL` moves the trigger to the right of the centre). Within 2 samples at 500 and 200 µs/div, for
  ±50 µs to ±400 µs. The trigger is at the centre at `TRDL 0` (within 2 samples). Not yet confirmed
  by a look at the screen.
- The trigger sample is where the level is crossed: on the 1 kHz square (rising in about 0.4 µs)
  the edge's middle moved from 4 samples after the centre at 0.3 V to 11 before at 3.0 V (10 MS/s),
  the same way mirrored for the falling slope. Of 42 captures one, at 3.0 V near the top of the
  signal, landed half a period away: probably an untriggered capture of Auto mode.
- Trigger types (`TRSE`) set and read back as sent, times as `1.50E-03s` (lower-case `s`):
  - edge, edge with hold-off: fire
  - pulse (`GLIT`) larger (`PL`), smaller (`PS`), in a range (`P2`), out of a range (`P1`): fire
    when the guess from the guide says so, but two fired against it: smaller than 400 µs (after
    2.4 s) and out of 400 to 600 µs
  - interval (`INTV`) larger, smaller, in, out of: the same, with two against the guess: smaller
    than 900 µs and out of 900 to 1100 µs. The guesses may be wrong (the square's widths are not
    exactly 500 µs); this needs a signal made for it
  - dropout (`DROP`) never fired, at 400 µs, 1.5 ms and 4 ms: not understood
  - slope (`SLEW`), runt, video (`TV`): set and read back only
- Hold-off from 80 ns to 1.5 s taken (`TRSE EDGE,SR,C1,HT,TI,HV,…`); without hold-off `TRSE?` has
  `HT,OFF` and no `HV`.
- A level, coupling or slope sent for a channel makes it the trigger source. The coupling and slope
  read back the same on every channel (the last one set): they seem to be one setting for the
  trigger, not one per channel. The levels read back per channel, but C3's was not the one sent
  (0.2 V for 0.3 V). Whether a trigger setting switches a channel on could not be told: all four
  were on.
- `SET50` puts the level at the signal's middle (1.54 V, the `PAVA` mean), from any level.
- Coupling: `TRCP` AC, DC, HFREJ, LFREJ taken; slope `TRSL` POS, NEG, WINDOW.

## Auto set
`ASET` is answered at once (`*OPC?` `1` in 0.01 s) and settles in about 10 s. It changed C1's
offset a little, C2's volts/div (10 V to 2 V) and offset, and put the trigger level at 1.54 V.

## The first round's expectations (README), against this run
| expectation | this run |
|---|---|
| firmware, line feed, no stray bytes, 8 to 20 ms, `CHDR SHORT`, long names | confirmed (7 to 15 ms) |
| the silent queries | not sent; three more went silent on 2026-12-13 and are not sent either |
| `WF?` format, the scaling formula, 100000 samples a period at 100 MS/s | confirmed |
| `TRLV` at the tip, sent at the input; `Cn:TRLV?` the present source's | the first confirmed; the second not told apart |
| a trigger setting makes the channel the source; other settings switch a channel on | the first confirmed; the second not told (all were on) |
| rounding: offset vdiv/50, level vdiv/25, volts/div continuous | offset and volts/div confirmed; the level's step not looked at |
| only 7K, 70K, 700K with C1 and C2 | confirmed, and why: the others are for one channel a pair; refused depths are ignored |
| all time bases gave 700000 points, even at `Arm` | not so at 7K: fewer below 2 µs/div; at 50 s/div a fetch at `Arm` hung |
| `SAST?` words; `INR` 8193 every time in Auto | confirmed, plus `Auto`; bit 0 works as a new-capture flag |
| `ARM` after `STOP` did nothing | it went `Arm`, `Ready`, `Stop` this time |
| `TRMD SINGLE` reaches `Stop` in under 0.6 s, `TRMD?` then `STOP` | confirmed (0.12 to 0.22 s) |
| average mode: a stopped scope gave two different waveforms | not tried (averaging left out) |
| `WFSU NP` works; `FP`, `SP` seemed not to | all three work as described above |
| the delay's sign: centre + `TRDL` × rate | confirmed |
| hold-off answered with a lower-case `s`, clamped at 1.5 s | the `s` confirmed; the clamp not tried beyond 1.5 s |
| about 15 captures a second at 7K | not comparable (a new connection for every fetch here) |
| no force command; Auto is the way | confirmed |

## The guide beside the recording, for what the driver sends
Run 81. The guide is Siglent's "Digital Oscilloscope Series Programming Guide" EN02E, its pages as
printed; the driver is `crates/instruments/src/sds1104xe.rs`. Where the two disagree the driver does
what the recording shows; a "not seen" rests on the guide alone, and run 83 is to look at it.

| sent | guide | the guide says | the recording | the driver |
|---|---|---|---|---|
| `*OPC?` after each setting | 22 | answers `*OPC 1` once all operations are done; "hangs" until then | answers, late after a slow setting | waits for it, takes any answer with a 1 |
| `CHDR SHORT` | 24 | `SHORT` is the default | the answers have short headers | sends it at the start; reads numbers with or without header |
| `STOP`, `TRMD AUTO`, `NORM`, `SINGLE` | 29, 187 | `SINGLE` ends as `Stop`; no force | the same; `TRMD?` then says `STOP` | Auto is the force |
| `ACQW SAMPLING` | 30 | `HIGH_RES` only on SPO models | `HIGH_RES` was taken; `AVERAGE` after peak-detect fetches hung it | `SAMPLING` if it is otherwise; averaging is the program's |
| `MSIZ` | 33 | 7K to 7M "non-interleaved (a single channel per converter)", 14K to 14M "interleaved (several)" | **the other way round**: 14K with one channel of a pair, 7K with both; an unavailable depth is ignored silently | the recording; channels first, then `MSIZ`, then read back |
| `SAST?` | 34 | no list of the answers | `Trig'd`, `Ready`, `Arm`, `Stop`, `Auto` | only `Stop` counts, for Single |
| `SARA?` | 35 | `5.00E+08Sa/s` | the same | the rate of the samples |
| `SANU? C1` | 36 | **no channel in the query** | with `C1` or `C3` it answers, also when they are off; without one, or with `C2` or `C4`, it was silent in the first round | always `SANU? C1` |
| `XYDS OFF` | 38 | ON, OFF | taken, 0.6 s | sent if it is on |
| `Cn:ATTN` | 42 | 0.1 to 10000 in 1-2-5 steps; also scales the trigger level | the list taken | the factor is the scope's: read at the start |
| `BWL Cn,ON` | 43 | 20 MHz; several channels may follow each other | taken for one; `BWL?` answers for all four | one channel at a time |
| `Cn:CPL` | 44 | also `A50`, `D50` on some models | D1M, A1M, GND taken | those three |
| `Cn:OFST` | 45 | the nearest legal value is taken; limits in the data sheet | steps of vdiv / 50; the limits not tried | reads back; the limits are from the old driver, unverified |
| `Cn:TRA` | 47 | ON, OFF | the same | before the depth |
| `Cn:UNIT V`, `Cn:INVS OFF` | 48, 50 | V or A; inverts | taken | sent if it is otherwise; turning upside down is the program's |
| `Cn:VDIV` | 49 | 500 µV to 10 V, times the probe factor; no word of values between the steps | any value taken, rounded; with a ×10 probe 5 mV the smallest | any value, read back |
| `INR?` | 164 | bit 0 new signal, bit 13 trigger ready; reading clears it | the same | asked in one place only |
| `TDIV` | 173 | 1 ns to 100 s, "varies from the models" | 1 ns not taken, 2 ns hangs a fetch, 50 s hung one | 5 ns to 20 s |
| `TRDL` | 174 | "the time from the trigger event to the centre", negative before the trigger: so a positive one puts the trigger **left** of the centre | a positive one puts it **right** of the centre, within 2 samples | the recording; a look at the screen is open |
| `Cn:TRCP DC` | 184 | per source | reads the same for all channels | sent for the source |
| `Cn:TRLV` | 185 | ±4.5 divisions, the nearest is taken; no word of the probe | answered at the tip, taken at the input | divides by `ATTN`, reads back |
| `TRSE EDGE,SR,Cn,HT,…` | 190 | `TI` 80 ns to 1.5 s, or `OFF` | the same | the same |
| `Cn:TRSL` | 194 | POS, NEG, WINDOW | the same | POS, NEG |
| `Cn:WF? DAT2` | 247 | `#9`, the length, the data, two line feeds; code (signed) × vdiv / 25 − offset | the same | the same; the length says where it ends |
| `WFSU SP,n,NP,n,FP,n` | 255 | `SP 4` sends every fourth, `NP 0` all points | **with `NP 0` the whole record comes, whatever `SP` says** | always names the number of points when it thins |

The survey never sent two settings in one message, and the driver does not either.

## 70K records (run 84, 2026-12-16)
The driver on the real scope, one connection for each series, 1 ms/div, C1's 1 kHz square.
Three setups: C1 and C2 (`MSIZ 70K`), C1 alone (`140K`, every other point) and all four
(`70K`). Each: one capture, 10 with 2 s between fetches, 30 with 0.5 s. **Every capture came,
70000 points a channel at 5 MS/s, none with a missed answer** (240 fetches at 0.5 s among
them). Not tried: other time bases at 70K, a series of many minutes, a pause under 0.5 s.

## Still open
- Level 7: CH2, CH3, CH4 with the probe on them (the owner moves it).
- Why series of fetches hang the scope; whether one socket for everything avoids it.
- Deep records (700K and beyond) in series; 7M with four channels.
- Dropout, slope, runt and video triggers firing; the four unexpected pulse and interval results.
- The trigger level's rounding; per-channel trigger coupling and slope (one setting or four?).
- The delay's sign on the screen (the owner).
