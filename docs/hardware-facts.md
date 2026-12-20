# What was found on real hardware and instruments

Moved out of CLAUDE.md on 2026-12-20. Facts here were verified on the scope, the test
generator or a tester's log, and are not derivable from the code: read before changing
the driver, and verify a protocol fact on the scope rather than trusting a description
of the protocol written by others.

## Facts verified on real hardware (Linux unless noted, 2026-11)
- Scope enumerates as 5345:1234, board V5.0.1; commands, flash read, FPGA check and
  two-channel data capture work; 1 kHz probe-comp signal measures correctly.
- A program stopped while the scope streams leaves whole data blocks (5211 bytes)
  waiting; the next one must drain them before reading the flash.
- Linux needs a udev rule (see docs/installation.md); the app detaches the kernel serial driver.
- Triggers: edge, pulse width, slope, holdoff and levels to ±5 divisions work. The slope
  mode bit and the negative-pulse condition codes differ from FlorentBR's description
  (`trigger_word` in `crates/instruments/src/owon_vds.rs`): verify protocol facts from there on the scope.
  An arming level of -128 never arms; the driver keeps it within ±126.
- Roll mode (500 ms/div and slower): `GET_DATA` always answers with the newest samples,
  the latest at the end, moving on by single samples; the first three are junk. The
  cursor in the header counts in eights and restarts when settings are sent: not used.
  The first 4 samples counted after settings are sent are still older ones (`ROLL_LAG`
  leaves out 8).

- Peak detect: pairs of samples are minimum and maximum, from 50 MS/s down and in
  roll mode (150 ns pulses always seen). Which comes first changes between captures:
  do not rely on it. At 100 MS/s it changes nothing, so the program leaves it off.

- Self-calibration: offsets settle within 80 ms, but the first capture fetched after a
  change was made while they moved and is dropped.

- macOS (Apple silicon): the user confirmed the 0.1.0 release package working
  (2026-11-29).

- GND coupling grounds nothing (2026-12-10): coupling codes 2 (GND) and 3 read as AC.
  OWON's program overwrites a grounded channel's samples with its zero position; our
  driver does the same (`owon_vds/device.rs`).

- One channel switched off: the highest sample rate stays 100 MS/s (timebase divider 1;
  with 0 no capture arrives), but captures come about a third faster (45/s against 34/s).

- The generator's `pair` delay is only as fine as its timers: at some frequencies a
  2 µs delay comes out as 0, so use the delay in its answer. Its sine is far from the
  frequency asked for (127 Hz for 200).

- Streaming (`Acquisition::Stream`): for about 15 ms after it (13 samples at 1 kS/s) the
  memory holds samples never written, beyond the 8 old ones; peak detect streams too,
  and the cursor and the joining work down to 500 S/s.
- OWON's files (program 1.1.5-cf19): 20 divisions per record, trigger position in
  fiftieths of a division from the middle (positive = left), CAP frames are
  (max, min) pairs, converter ends at ±125 counts. The program is installed in
  `/opt/owon-vds-tiny`.

- Noise with the generator holding both inputs at 0 V (probes ×1): 4 to 5 counts RMS
  at 5 mV/div (0.9 mV), under 2 counts from 20 mV/div up; zero within 0.8 counts.

- Without new generator firmware, any single-line waveform can be sent with `pulse`
  commands (`at=` places them) and shown upside down with the channel's invert.

- External trigger: bit 0 of the trigger word with `SET_MULTI` 2 (as OWON's program
  builds it) stops all triggering on the channels with nothing wired.
- Alternate trigger: one `SET_TRIGGER` word per channel (bit 15, channel bit 14, slope
  bit 13, pulse bits 13 and 8), each followed by its values and `SET_EMPTY`. There is no
  sweep mode: captures come always, and `GET_TRIGGERED` says which channels triggered.
- Holdoff works as set up to 30 s (the field reaches 102 s).
- The record cannot be longer: any `SET_DEEPMEMORY` gives the same 5100-sample block.
- The 100 trigger bytes are a copy of samples 2490..2589 at the same rate, so there is
  no trigger time finer than a sample: equivalent-time sampling is not built.
- Converter: 8 bits, every code appears; code widths vary by about ±0.3 steps (CH1 even
  codes 1.7 times as frequent as odd ones).
- No trigger types besides edge, video, slope and pulse found. Bit 9 of the edge word
  (FlorentBR: coupling; OWON's program: always 0) changes nothing.
- Roll mode with `SET_DEEPMEMORY` 5120 (pre-trigger the same, post 0): the header's
  cursor counts new samples modulo 5120 to within ±7, at 5 to 250 kS/s (at 5103 it
  stands still from 25 kS/s up). While two blocks are fetched, CH2's oldest 7 ms are
  written over.
- OWON's Java program (`javap` on its jar, read for protocol facts only, no code taken)
  agrees with the trigger words above; `TinyTrgSubmitHandler` builds them. It places
  fast traces by interpolating the trigger bytes.

- The amplification value (`SET_VOLT_GAIN`) acts logarithmically, about 125 to 140
  steps for double the reading at 1 V/div; setting it from a known voltage converges
  within 0.3 % (tried without saving).

- FreeBSD 15.1 (virtual machine, scope passed through, 2026-12-01): no kernel driver
  takes the scope; nodes are root-only; a libusb claim with automatic driver detach is
  refused to other users, so `crates/instruments/src/usb.rs` claims plainly first. The FPGA upload works.
- Short pulses in Normal mode at 5 and 50 ms/div (2026-12-05, 200 ns to 300 µs): with
  peak detect the scope's and the program's trigger (scrollback) caught every one, edge
  and pulse-width. Without it, pulses shorter than a sample (10 and 100 µs there) are
  caught by chance, except by the scope's pulse-width trigger, which caught all of them
  though the trace mostly does not show them. With the scope's edge trigger the program
  drops captures whose edge is not in the samples (`make_frame`, `trusted`), so that
  case says nothing about the scope's comparator.

## What the Siglent logs showed
Two SDS1000X-E with the old driver (run 75; logs in `tests/data/scopes/`). What the
SDS1104X-E does is now in `tools/survey/FINDINGS.md`, recorded on the scope itself; where
the old logs or the guide disagree with it, it counts. The old driver is in git (0.6.5).

## What the Rigol log shows (DS1104Z fw SP3, run 76; `tests/data/scopes/rigol-ds1104z.log`)
- Right as they were: scaling by the preamble, the level with the probe factor, the sign
  of `:TIMebase:MAIN:OFFSet`; a triggered edge is on the sample the preamble gives.
- `SYST:ERR?` is not answered after a trigger level beyond ±5 divisions of the centre.
  Ask a Rigol nothing its firmware may not know: an unanswered question can leave the LAN
  port dead until it is switched off (others' reports).
- After `:SINGle` the state says `STOP` for 80 to 200 ms, and the whole `RUN` can pass
  unseen: then only the samples tell a new capture from the old one.
- Each setting takes about 50 ms; a capture of two channels 0.5 s, mostly `PREamble?`.
- Hameg: the report has answers only, no capture. The old driver was all from manuals.

## Not yet verified
- The sound input beyond this Mac's microphone (run 102b): a whole Sweep or Multitone test through a sound card as input; Linux, Windows, FreeBSD.
- The sound output on a scope (run 88): no cable yet. Through PipeWire and the default
  output the hardware of this computer stayed at 48 kHz whatever was asked.
- The SDS1000X-E driver on a real scope (run 83): only the fake; the SDS1204X-E, SDS1102X-E and
  SDS1202X-E not even surveyed (the two-channel ones' depths are a guess). Nothing on the fake is
  evidence for what the survey did not see.
- The ARM Linux package on a Raspberry Pi.
- FreeBSD on a real desktop.
- USB access on Windows (WinUSB via Zadig). It builds in CI.
- Video trigger (built as OWON's program sends it; sync-like pulses did not trigger).
- The thin client on a real instrument other than the SDS1104X-E (raw socket). Since run
  84 identification, the LAN search, the OWNO-to-OWNO driver and the SDG generator are on
  it, tried only against our own server, the mock SCPI scope and fakes; its device clear
  after a reconnect not on the real Siglent. (Owners' logs of 0.6.4 show the old client
  working over VXI-11 with two Siglents and over a raw socket with a Rigol.) The window's
  LAN search against a real instrument.
- HiSLIP against a real instrument, and VXI-11 from here; tried only against the small servers in
  the tests. Finding instruments on a real LAN (mDNS, the VXI-11 broadcast, an LXI
  page): mDNS only against an announcement on this computer, nothing on the LAN here
  answers. The Siglent SDG and JDS6600 as sweep sources (fakes only).
- USBTMC against a real instrument (on any system); tested only against the fake
  instrument in the tests (`usbtmc/fake.rs`): there is no USBTMC device or test board
  (user, 2026-12-06). Not tried with Windows' WinUSB either.
- External trigger with a signal on the multi port; the port's output levels
  (`SET_MULTI` b8 is from FlorentBR only).

## The test generator's bench run (`--bench`)
- 179 tests, about 14 min. 178 of 179 passed on 2026-12-17 with the DMA firmware of run 88;
  the one left, "generator card", passed after. "scpi over tcp" (CH2 Vpp) and "probe corners"
  are marginal. The eight "auto ranging" cases passed 20 times in a row: a failure of one is
  a fault to look into (`--bench "auto ranging"` runs them alone;
  `OWNOSCOPE_AUTORANGE_LOG=1` says why). "turned down" failed 3 of 11 times on 2026-12-15,
  then 0 of 20 (0.6.4 and 0.6.6): see `docs/history/testplan-results.md`.
- With a probe off the generator (once on the probe compensation output) the cases of
  that channel and the serial cases fail, and so do the Bode cases. If many cases read the
  other channel, the probes are swapped; if only fast squares fail on one channel, look at
  its ground clip.
