# OWNO Scope — to-do list

Open work only: finished runs and items are in [DONE.md](DONE.md), what is still to be
tried on the bench is in [TESTPLAN.md](TESTPLAN.md). Each item is listed once, and says
in its text where it came from. A new wish or bug goes into [BACKLOG.md](BACKLOG.md), in the place its
priority gives it (the Backlog, low priority, not going to build and the parked work for other
scopes were split off from this file on 2026-12-13).

No run waits for anyone (decided 2026-11-30). What needs hands or eyes (rewiring,
disconnected inputs, a meter, looking at a screen) is built and tried as far as it
goes with the wiring as it is, then written under "Your tests" in TESTPLAN.md, saying
what is still unverified. Such an item is ticked off, with that note.

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the next run" starts with that discussion.

## More audio tests — proposed run 102c (user, 2026-12-19)

The generator choice (one generator) and the sound card as input are done, run 102a and 102b ([DONE.md](DONE.md)); the tests below can use both.

- [ ] **More audio tests** (to be chosen with the user; candidates, none decided): THD+N
  against level and against frequency, a frequency-response check with a pass/fail mask,
  channel separation and crosstalk, noise floor and signal-to-noise (A-weighted too), a
  loudspeaker polarity check, a microphone or room measurement (RT60 from the sweep's impulse
  response), a wow-and-flutter reading from a 3 kHz tone, and a headphone or earphone
  matching check from the impedance sweep. Each builds on the audio window's tabs
  (`audio_window.rs`) and the runs 96 and 97 code; `BACKLOG.md` section A lists what is
  parked.

## Probe compensation for probes with several trimmers — proposed run 103 (from BACKLOG.md; user, 2026-12-07 and 2026-12-19)

Today `crates/core/src/probecomp.rs` and `src/app/probe_window.rs` judge the corners of the
1 kHz square in time and say "under", "over" or "compensated": right for the one screw of a
×10 probe on the VDS1022. Faster probes (100 MHz and up, on the scopes of the later runs) have
several set screws: a low-frequency trimmer at the plug and further ones at the probe's head
or box for the high end, each acting on a different part of the edge. The window must guide
the user through all of them.

- [ ] **Read the square wave by its odd harmonics** (the user's idea: "the phase relations of
  the odd harmonics of the 1 kHz square"): amplitude and phase of the 1st, 3rd, 5th … against
  the ideal 1/n of a square, which says which part of the frequency response is off, and so
  which screw. Pure and tested in `probecomp.rs`, next to the corner reading, which stays
  for the one-screw probe.
- [ ] **A probe type in the window:** one trimmer (today's), or several, each with a name the
  user can match to the screw ("low frequency", "mid", "high frequency / head"; the
  manufacturers' names differ, so say what each does on the wave: the flat top, the knee, the
  first edge and its ringing). Steps in order, one screw at a time, as manufacturers
  describe it, each with its own verdict, "better or worse" and a small picture of the
  wave with the ideal drawn over it.
- [ ] **Say when the scope cannot judge it:** the VDS1022 (25 MHz, 100 MS/s) cannot see what the
  high-frequency screws change; the window then offers the low-frequency step only and
  says why, from `Capabilities` (bandwidth and sample rate), not from the scope's name.
- [ ] **The manual's page** (`docs/features/maintenance.md`, "Probe compensation") and its
  picture follow, with a drawing of what each screw does to the edge. A bench test where the
  generator can feed it; the multi-screw part cannot be tried without a fast scope and
  probe, so say so under "Your tests" in TESTPLAN.md.

## Bus statistics — proposed run 105 (from BACKLOG.md; brainstorm score 7)

- [ ] **Frames, errors, frames a second and bus load, over time in the Trend window**, for
  the decoders that have frames (CAN and CAN FD first: bus load from the bits on the wire
  against the rate; then LIN, I2C, SPI, UART, 1-Wire where "frame" and "error" mean
  something). Pure counting in the core from the decoded log (`declog.rs` already reads one
  channel without gaps), a window or a part of the decoding card for the figures, and the
  Trend's own plot (`src/app/trend.rs`) for the history; the figures also by remote control
  and in the report. Decide with the user which decoders, and what counts as an error per
  protocol. A bench case with the generator's CAN, LIN and UART frames, one with a bad CRC.

## Windows crash in Intel's Vulkan driver (`igvk64.dll`) — bug hunting run (reported 2026-12-11)
Two users report OWNOScope not starting on Windows: an access violation (`0xc0000005`) inside
`igvk64.dll` (Intel's own Vulkan driver), on 0.6.0 and 0.6.4, with Intel graphics driver
versions 31.0.101.2140 and .2141 — adjacent releases, pointing at Intel's driver rather than
something of ours. **Both have a workaround: forcing the DX12 backend**
(`WGPU_BACKEND=dx12` before starting `ownoscope.exe`); not yet fixed so it works without that.

Nothing in the code picks a backend today (`src/main.rs:326`, `eframe::NativeOptions::default()`):
whichever adapter eframe/wgpu tries first is what runs, and "Graphics acceleration" in
development.md says that is Vulkan, then OpenGL — DX12 is only used if asked for.

- [x] Add the workaround to troubleshooting.md and the Windows install page now, so affected
      users aren't stuck meanwhile (both have it since 2026-12-19)
- [ ] Ask the two reporters: their GPU model, whether it crashes every single time, and whether
      `WGPU_BACKEND=gl` also avoids it (tells us whether this is Vulkan-specific or any
      non-DX12 backend would do)
- [ ] An access violation is not a Rust panic: our own code cannot catch it and fall back, so
      the backend has to be chosen before the adapter is touched. Find out whether eframe/wgpu
      lets us set that in code (`NativeOptions`'s `wgpu_options.supported_backends`, or similar)
      instead of relying on the user's environment
- [ ] Check Intel's driver release notes / known issues for `igvk64.dll` and this fault at this
      offset, and whether another driver version avoids it
- [ ] Decide the default once the above is known: prefer DX12 on Windows outright, or skip
      Vulkan only for this Intel driver and keep it the default elsewhere

## Electronics test applications — proposed runs 98 to 100 (not started, not discussed; from the "OWNOScope" claude.ai Project chat, 2026-12-17)

The generator (runs 87 to 94) and the audio tests (runs 95 to 97) are done ([DONE.md](DONE.md)). These three are independent of each other; the user picks what moves into a run.


| Run | Adds | Builds on / touches |
| --- | --- | --- |
| 98 (E1) | Cable fault finding by reflection (TDR): a fast edge, captured and read as a reflection — already in BACKLOG.md at score 5. Needs G4's single edge. Caveat worth keeping in the write-up: the ESP32's GPIO edge rate is far slower than real TDR gear, so this is a slow-cable/"grossly wrong or not" check, not a replacement for one | the backend, `tools/siggen` |
| 99 (E2) | Curve tracer: a slow, precise DC ramp (the `ramp`/`dc` commands already exist) through a current-sense resistor, plotted as V against I in the scope's existing XY mode — a diode/transistor characteristic-curve tracer, with a new viewport only if XY mode alone isn't enough to read it comfortably | `tools/siggen` (`ramp`/`dc`), XY mode |
| 100 (E3) | Needs G5. A PRBS7/15/23 command in `tools/siggen` (today's patterns are protocol frames, not a pseudo-random bit sequence), used with the jitter and eye-diagram windows: a known, repeatable digital stimulus makes an eye diagram mean something | `tools/siggen/lib/siggen`, `src/player.cpp` (`pio test -e native` and `--bench` need new cases); `crates/core/src/eye.rs`, `jitter.rs` |
