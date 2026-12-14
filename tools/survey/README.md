# The SDS1104X-E survey (run 80)

Records what a Siglent SDS1104X-E really does over its raw socket (port 5025), by Siglent's own
programming guide (EN02E) and nothing else, so that the new driver (runs 81 to 84) is written
from the recording and not from memory or from other projects. No code of the repository is used.

- `table.py` the command table: every command the survey sends, by level, with the guide's page
  (`python3 survey.py table` writes `table.tsv`; `python3 survey.py plan` lists what a run sends,
  with no connection). Nothing is in it that the guide does not list for the SDS1000X-E; never in
  it: `*RST`, `*CAL?`, firmware, network, storage, print, save, recall
- `survey.py` the client and the experiments (standard library only)
- `runs/<time>/` one run (not committed: address, serial number): `session.log` every byte with its
  time, `results.jsonl` one record per answer, `report.md` the findings as the run wrote them,
  `waves/` raw waveforms kept as files

```
survey.py HOST[:PORT] run [--levels 0-6] [--only name,name]   unattended, in one go
survey.py HOST[:PORT] level7 --probe-on C2                    the owner moves the probe
survey.py HOST[:PORT] ask 'CMD' ...                           a few commands by hand
```

## Rules the script keeps
**Never sent: a command that is silent or that crashes the scope's LAN** (user, 2026-12-13). Found so far:
`SANU?` without a channel, `SANU? C2`, `SANU? C4`, `SXSA?` (and `SXSA <ON|OFF>`), `COMM_HEADER?`,
`:FORMat:DATA?`, `:TIMebase:DELay?`. `TDIV 2NS` followed by a waveform fetch (2026-12-14: the fetch got no bytes and the scope stopped answering, twice, at 700K and at 7K). Likewise a waveform fetch at `TDIV 50S` (2026-12-14, at 7K, state `Arm`: the same); 50 s and 100 s are set and read back, not fetched. After `SXSA?` the scope stopped answering until it was power-cycled
(2026-12-13). They are not in `table.py`; the driver must not use them either. A command that goes
silent in a later run is taken out of the table the same way, and listed here.
One connection, one command in flight; a setting has no answer, so the next command goes out after
a pause (0.2 s, itself measured), a query after its answer; after each answer a short listen for
stray bytes. A command without an answer is never repeated: at the first silence the survey waits
60 s, asks `*IDN?` on a new connection, goes on only if the scope answers, and otherwise stops (the
owner power-cycles it). A command that went silent is not sent again in the same run. Everything
changed is put back from a snapshot and read again; the report says what did not go back. A
mistake of the script's own is reported and the run goes on with the next step.

Other owners' reports (firmware R8 and R17, not ours; read for what is known): a repeated `WF?` on one
socket froze an SDS1204X-E, so the survey opens a new connection for every waveform; `MSIZ` sent while
the scope is stopped is ignored without any answer, so `MSIZ` is only sent after `TRMD AUTO` and read
back; the SCPI port can stop answering for no known reason (power cycle), so a stall is not
automatically the last command's fault.

A run can be started again after a stall: `survey.py HOST run --levels 0-6 --resume runs/<folder>` goes on in
the same folder, skipping every step in its `done.txt` and every step in `stalled.txt` (one that went silent or
after which the scope stopped answering: never sent again). The start state is read anew; the steps that
changed settings put them back as before. In levels 5 and 6 the tests that change much or fetch many captures
(`depth`, `acq_modes`, `capture_rate`, `autoset`) run last, so a stall loses little.

## Levels
0 identity and framing · 1 every query that only reads · 2 a waveform and what it means (scaling
against the scope's own `PAVA`, clipping) · 3 each setting read, sent back, read again · 4 each
setting changed alone, read at once and after 1 s, put back · 5 acquisition (states, `INR?`, how a
new capture is told from an old one, `WFSU`, every depth with one to four channels on, every time
base, acquisition modes) · 6 trigger (the delay's sign, the level against the edge, hold-off, every
trigger type, each channel's own settings, `SET50`, captures a second, auto set) · 7 the other
channels, with the owner. Slope and video triggers are only set and read back (no signal here).

What run 80's survey found (levels 0 to 6, 2026-12-14): [FINDINGS.md](FINDINGS.md), with these
expectations confirmed or not.

## What the first round found (2026-12-13, 6 levels, logs now removed): expectations to confirm
The rerun checks each of these; the report says confirmed or not.
- Firmware 8.1.6.1.35R2 (the guide's examples are 7.6.1.15). Line feed ends answers, no stray bytes;
  answers in 8 to 20 ms. `CHDR SHORT`: answers carry the short header. Long-form queries are answered
  too (`TIME_DIV?` gives `TDIV 5.00E-04S`)
- No answer in 5 s (the scope was fine afterwards): `COMM_HEADER?`, `FORMat:DATA?`, `:TIMebase:DELay?`,
  `SANU?` without a channel (`SANU? C1` answers). `EMOD?` answers `EMOD: AutoSetup,ON;…`;
  `TRIG_SELECT?` has no `HV` when hold-off is off
- Waveform `C1:WF? DAT2`: `C1:WF DAT2,#9000700000` + 700000 signed bytes + `\n\n`, 0.27 s over the
  internet; V = code × vdiv/25 − offset fits `PAVA?`; 1 kHz square of 100000 samples a period at
  100 MSa/s
- `TRLV` is answered at the probe tip (× the probe factor) but sent at the input: read back after
  sending its own answer it changes. `Cn:TRLV?` answers the level of the present source whatever `n`
- A trigger setting of a channel makes that channel the trigger source; other settings of an unused
  channel seemed to switch it on
- Rounding: offsets in steps of vdiv/50, trigger level vdiv/25, volts/div continuous (1.5 V, 0.97 V taken)
- With C1 and C2 on only 7K, 70K and 700K were taken (7M, 14K, 140K, 1.4M, 14M not, no error, no silence);
  the rate follows depth and time base (700K at 500 µs/div = 100 MSa/s). All time bases gave 700000
  points in 0.2 to 0.5 s, even while `SAST?` said `Arm`
- `SAST?`: `Trig'd`, `Stop`, `Arm`, and `Ready` (seen with a hold-off of 1.5 ms or more). `INR?` bit 0
  ('a new signal acquired', cleared by reading) read 8193 every time in auto mode: acquisitions come
  faster than the reads; not yet tried where they come slowly or in single mode (this is the question of
  the rerun's `new_capture`). `ARM` after `STOP` did nothing. `TRMD SINGLE` with a signal reached `Stop`
  in under 0.6 s and `TRMD?` then said `STOP`
- A stopped scope in average mode gave two different waveforms; after a single in sampling mode two equal ones
- `WFSU NP,1000` gave 1000 points (1024 bytes); `FP` and `SP` seemed to be set but the number stayed
- Delay's sign: the trigger edge stands at centre + `TRDL` × sample rate (the guide says the opposite);
  the trigger sample is where the level is crossed, within a few samples
- Hold-off `TRSE EDGE,SR,C1,HT,TI,HV,1.5MS` answered with a lower-case `s`; clamped at 1.5 s
- About 15 captures a second by fetching as fast as possible at 7K, 13.6 at 70K
- No command to force a trigger in the guide; `TRMD AUTO` is the way
- The owner does not touch the scope while a run goes on (user, 2026-12-13)

## Depth: 70K at most (user, 2026-12-14)
700K and deeper are experimental, issues likely: the scope answered single fetches at 700K, but long series of back-to-back
fetches stalled it (three stalls on 2026-12-14, one of them at 7K, so depth is not the whole story). From then on the survey fetches
at 7K, 14K and 70K only; `depth` sets the deeper ones and reads back `MSIZ?`, `SARA?` and `SANU?` without fetching. The driver
should treat records beyond 70K as experimental until a series of them has been shown to work.

## Averaging and HIGH_RES left out (user, 2026-12-14)
`ACQW AVERAGE,4`, `AVERAGE,16` (after PEAK_DETECT) and `HIGH_RES` are not tried in `acq_modes`: after `ACQW AVERAGE,4` the scope
closed the connection and then stopped answering. The app averages and smooths in software, so no driver needs them. Level 4 set
`ACQW AVERAGE,16` and read it back without trouble. `:ACQuire:CSWeep` is untried for the same reason.
