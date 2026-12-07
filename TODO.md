# OWNO Scope — to-do list

Source: "Oscilloscope Software Functional Spec — VDS1022i Feasibility"
(https://claude.ai/code/artifact/c0d39995-e6da-4361-b8c3-d87b15cb757a, rev 29, taken
in full on 2026-11-30) plus a code review and comparisons with FlorentBR's software and
Oszi Waveform Analyzer (both 2026-11-29; see the Reference sections at the end).

Work through the runs under **Next up** in order; they are ordered by how useful they
are and how likely they are to be used. New wishes and bugs go in the **Backlog** until
they are placed in a run. Each item is listed once. Only open work is here: finished
runs and items are in [DONE.md](DONE.md).

No run waits for anyone (decided 2026-11-30). What needs hands or eyes (rewiring,
disconnected inputs, a meter, looking at a screen) is built and tried as far as it
goes with the wiring as it is, then written under "Your tests" in TESTPLAN.md, saying
what is still unverified. Such an item is ticked off, with that note.

Tags: **Yes** = the spec says the scope supports it · **SW** = software only ·
**USB** = needs protocol work first (FlorentBR's documentation or a USB capture) ·
**Bug** = found in review · **FB** = found in FlorentBR's or the vendor's software ·
**OWA** = found in Oszi Waveform Analyzer · **§n** = section n of the spec.

## Next up (in this order, one run per session; a run holds several items)

**Discuss a run's items with the user before starting it** (user, 2026-12-04): "do the
next run" starts with that discussion.

Runs 43 to 57 rebuild the program in layers: front ends on a core without a window,
the core reaching scopes only through an instrument layer. Why and how:
[ARCHITECTURE.md](ARCHITECTURE.md) (planned and decided with the user 2026-12-06).
Code is moved, not rewritten; nothing is copied from projects read for ideas. It was
done on the branch `multi`, merged into `main` on 2026-12-07 (CLAUDE.md, "Branch
`multi`"). From run 43 on, the commands sent to the scope must stay
identical and the recorded sessions must play back as they did (`tests/data/`, checked
by `cargo test`; run 43 in DONE.md), and the bench is compared case by case with run
43's baseline (TESTPLAN.md).

Phase 6 is tested over a real network as well: our own SCPI server (`--scpi
--network`) or the mock scope run in one of the test machines (CLAUDE.md, "Package
test machines"), reached from this computer.

Runs 43 to 57 (the layered rebuild, phases 0 to 6) are done (DONE.md), and so are runs
58 to 61. Phase 7 waits for a second scope (ARCHITECTURE.md). `multi` went into `main`
on 2026-12-07 and release 0.6.0 followed (2026-12-08).

### Run 62: auto ranging, and a lighter link for big captures
Picked from the Backlog by Claude (2026-12-08) at the user's request. Recommended
choices, taken unless the user says otherwise:
- Auto ranging first: reported by the user with a video, wrong on the scope today, and
  the fixes are small and testable (`crates/core/src/autorange.rs`). Try it on the
  scope with the generator (a sine turned down and up, a signal removed and applied).
  Bugs 1 and 3 and the follow-up as written; for bug 2 the recommendation is: a channel
  that has stayed quiet (under the smallest signal) for several seconds goes to the most
  sensitive range once, to show its noise floor, and stays there (the idle-channel
  guard of auto set is separate and stays); it is left alone again once the user sets
  its range by hand
- `receive()` in `link/stream.rs`: small and self-contained, and written right while the
  networked instruments are fresh; no change to what the scopes get or send
- The capture rate also where the strip is hidden: small, from the same wish
- Left in the Backlog on purpose: the raw-codes `Frame` (foundational but large, touches
  every consumer: its own run, before a deep-memory driver), the steadiness gate of
  the period (changes readings: discuss), and everything that needs another scope, a
  machine or a decision first

- [ ] **Bug:** `crates/core/src/autorange.rs`'s `fit()` always recentres `offset_div`
      from `(low + high) / 2` of whatever capture it is given ("as near to where it
      was as possible"). During an overload the captured `low`/`high` are clamped at
      the *current* range's ADC rails, not the signal's true extremes, so `middle` is
      a biased guess that depends on which slice of the signal happened to still be
      in range — a different slice each time the clipped-escape path (`fit()` called
      again from the `clipped` branch of `frame()`, widening by up to two ranges a
      frame) runs, which is why the final offset is not reproducible. The same
      mechanism, gentler, explains a sine's offset "floating" even with no clipping:
      the zoom-in branch feeds `fit()` the `seen.low`/`seen.high` accumulated over the
      last settle window (`SMALL_FOR`/`SMALL_CAPTURES`), which shifts a little from
      window to window. Fix to build, per the user: stop recentring on every range
      change — only move `offset_div` when the signal would otherwise go off screen
      at the chosen range, and leave it exactly where the operator set it the rest of
      the time.
- [ ] **Bug:** a channel whose swing stays under `SMALLEST_SIGNAL` (30 mV at the
      input) is left exactly where it was — the `swing >= SMALLEST_SIGNAL *
      ch.scale()` guard in `frame()` is a hard veto, not "wait and see". Reported:
      turning a signal off leaves the range at whatever it was (1–2 V/div); most
      scopes instead autorange down to the most sensitive range on a quiet input, to
      show the noise floor. Needs a decision with the user on the wanted behaviour
      before building it (the guard also exists on purpose, to stop idle-channel
      noise from being chased — simply removing it would reintroduce that).
- [ ] **Bug:** the zoom-in decision's `seen.low`/`seen.high` only ever grow
      (`.min()`/`.max()`) within a `SMALL_CAPTURES`/`SMALL_FOR` window and reset only
      once a full window completes, so the decision always uses the largest swing
      seen anywhere in that window, never the signal's current size. For a
      continuously shrinking signal (reported: a sine turned down by hand) this
      delays downranging well past the point the `TOO_SMALL` (2.5-division)
      threshold alone suggests, because an older/larger reading keeps "poisoning"
      each window's decision. Worth trying a trailing estimate instead of a monotone
      union within the window.
- [ ] Low priority, same family: the clipped-escape path can take several
      overloaded frames to reach a safe range when a signal reappears much larger
      than the current (too-fine) range, each of those frames also feeding `fit()`'s
      centring math (see the first bug above). Fixing the offset bug removes most of
      the visible symptom; escalating harder in one step (straight to the range the
      clipped span implies, rather than always +2) is a smaller follow-up worth
      trying once the offset fix is in and tried on hardware.
- [ ] **High priority, foundational.** `crates/instruments/src/link/stream.rs`'s
      `receive()` does more full-buffer copying than a multi-megabyte capture over
      LAN/USBTMC should cost: it reads in fixed 4096-byte chunks
      (`let mut chunk = [0u8; 4096]`) — thousands of `read()` syscalls for a
      multi-megabyte block where a handful at 64 KB-256 KB would do; it never
      `reserve()`s `self.received` against the length the IEEE-488.2 block header
      already declares (`#<n><length>`), so the buffer grows only through `Vec`'s own
      amortised doubling as the chunks dribble in; and once a message is complete,
      `self.received.drain(..=end).collect()` both shifts any trailing bytes down in
      place *and* copies the whole message into a brand-new `Vec` — a full extra copy
      of the entire capture, every time. (The terminator scan in `ends()` is fine as
      it stands — once it sees the block header it jumps the scan cursor forward by
      the declared length in one step rather than walking the payload byte by byte,
      so it is not the quadratic cost it might look like.) None of this matters at
      today's ~10 KB VDS1022 captures; at tens of megabytes per capture it is real,
      avoidable memory bandwidth, and this is exactly the part of the stack being
      written right now for the networked instruments (phase 6), so worth getting
      right while it is being touched rather than retrofitted onto a working SCPI
      scope driver later.
- [ ] SW, low priority: a live "captures a second" / "% of the time captured"
      readout while running free, the way OOS's top bar shows it
      (`ui/src/ui/capture_rate.rs`: counts frames reaching the screen over at least a
      second, and the record span's share of that). Note (checked 2026-12-08): the
      scrollback strip already shows it ("38.6 captures a second, 16 % of the time
      seen", `src/app/timeline_bar.rs`); what is missing is only a place for it when
      the strip is hidden or the scrollback keeps nothing

## Blocked
Not to be built, and not part of "the next run", until the user says there is a valid
reason (decided 2026-11-30).

### Run 17: writing calibration data to the scope (USB)
Calibration is applied on the fly from the files in the user folder, so nothing needs to
be written. It would be the only thing that writes the scope's flash, and a mistake could
spoil the factory values.
- [ ] Writing calibration data to the scope (§14; reading it from flash already works;
      a mistake could spoil the factory values)

## Backlog
Not in a run. The user picks from here (2026-12-04).

### Auto ranging bugs (reported by the user with a video, 2026-12-07)
Video of the reported behaviour: https://youtu.be/CD1GEzHWRrs (clearest around 0:40:
signal removed → range stays at 2 V/div instead of becoming more sensitive; signal
reapplied → downranges to 100 mV/div, overloads, recovers through a few seconds of
increasing ranges and a different final offset each time the test is repeated).


### Performance for deep memory and networked scopes (discussed 2026-12-07; not placed
in a run; towards an "industrial spec" the open system in ARCHITECTURE.md's phase 7
should be built on, not a quick fix)
Everything below assumes records stay near the VDS1022's 5100-sample ceiling. Phase 7
of [ARCHITECTURE.md](ARCHITECTURE.md) opens the door to other makes of scope — 16-bit,
500 MHz-to-GHz, deep memory into the millions of points, reached over USB/LAN. Two
things in today's code would become the actual bottleneck at that scale, not the UI or
the DSP (the on-screen rendering already decimates to screen width regardless of record
length: `src/app/screen.rs`'s `trace_points`, min/max per pixel column when dense).
Both are foundational — worth doing before a deep-memory driver is written, since
everything downstream (`Frame`, measure, decode, export) is built on top of them.

- [ ] **High priority, foundational.** `crates/core/src/acquisition/engine.rs:132`
      converts the *entire* record from raw codes to volts
      (`d.raw.iter().map(|&x| ((x as f64 * d.volts_per_step + d.volts_at_zero) *
      scale) as f32).collect()`) on every single capture, unconditionally, into
      `Frame.ch: [Option<Vec<f32>>; 2]` — the shared contract every consumer
      (`trace_points`, `measure`, `decode`, `export`, …) treats as the full picture.
      At 5100 samples this is free. At the depths real benches have (hundreds of
      thousands of points routine, multi-million common, some instruments go into the
      tens of millions), converting the whole thing on every capture when
      `trace_points` alone already knows the exact range it needs
      (`f.range(tl, right, d.len())`) before touching any data becomes the dominant
      per-capture cost — paid in full even when the view is zoomed into a sliver of
      the record. The instrument-side type is already in good shape for this:
      `Samples { raw: Vec<i16>, volts_per_step, volts_at_zero }` in
      `crates/instruments/src/scope.rs` is already a generic 16-bit linear-ADC model,
      not VDS1022-specific, so a 16-bit instrument slots into it with no change
      there. The fix is downstream: keep `raw` and the scale on `Frame` instead of
      converting it away immediately, and give the few places that need actual volts
      a `Frame::volts_in(c, range)` that converts only the asked-for range. The same
      "stay in raw codes, convert at the edge" shape as dekajoule's `codes.rs`/
      `columns.rs` (seen in the earlier review), reached independently here from the
      deep-memory angle rather than the rendering angle. A wider look across the
      field (2026-12-07) confirms the shape rather than changing it: ngscopeclient's
      `scopehal` solves the same problem with `AcceleratorBuffer<T>`, a buffer that
      tracks "CPU copy is stale"/"GPU copy is stale" flags separately and only
      converts or copies when something actually asks for that side — `volts_in` is
      the same idea without the GPU half. Worth going one step further while this is
      being built: their captured waveforms also come from a `WaveformPool` rather
      than a fresh allocation per capture (`FreeWaveformPools` to let one go); at
      today's 5100 samples a fresh `Vec<f32>` per channel per capture costs nothing,
      but at deep memory and high capture rates it's allocator churn worth avoiding
      the same way — have `volts_in` write into a buffer handed back by a small pool
      instead of a fresh `Vec` every time.
- [ ] Priority raised from the review below, for the same reason: the persistence
      raster's `for row in s.low..=s.high` fill (next item down) and a full-record
      edge search for trigger refinement (not yet in `softtrig.rs` — check whether a
      narrow window around the hardware trigger point is searched first, the way
      dekajoule's `codes::refine_lane` does, before falling back to the whole record)
      both scale with record length and capture rate. Both stay "nice to have" at
      5100 samples; both become real costs at deep memory, for the same reason as the
      two items above.

### Ideas from dekajoule's OOS (code review, 2026-12-07; see "Reference: dekajoule's
OOS" near the end of this file)
- [ ] SW: `crates/core/src/measure.rs`'s period/frequency (built from `up.len() >= 2`
      rising edges, then a plain average of their spacing) accepts a period from as
      few as two edges and never checks that the gaps between edges actually agree
      with each other. A noisy, jittery or genuinely non-periodic signal (two mixed
      tones, a burst, a near-threshold amplitude) can still produce a plausible-
      looking averaged period. OOS's equivalent (`periodic()`, `oos-ui`'s
      `wave/levels.rs`) requires at least 3 edges and rejects the reading unless
      `max_gap <= min_gap * 1.3 + 1`. The same kind of steadiness gate here would make
      `autoset.rs`'s `Phase::Search` (which reads this same period to pick a
      timebase) less likely to lock onto a bogus one, and would make the
      frequency/period/duty-cycle readouts elsewhere in the app more honest about
      when they do not actually know the period
- [ ] SW, **priority raised** (see "Performance for deep memory and networked
      scopes" above): `crates/core/src/persistence.rs`'s `Raster::count()` walks
      every row a span covers to add or remove a hit (`for row in s.low..=s.high`),
      up to 400 writes for one column of one capture with a steep (near-full-height)
      edge. OOS's renderer (`dsp/src/columns/fold.rs`) uses a difference-array trick
      instead: write `+weight` at a span's top row and `-weight` just past its bottom
      (two writes, whatever the span's height), batch many captures' worth of these,
      then do one cumulative-sum sweep per column to get the actual pixel counts.
      Worth adopting for `Raster::count`/`expire` if persistence or colour-grading
      ever shows a real cost at high capture rates; not urgent at today's 5000-sample
      record depth and capture rates, but a clean, self-contained change

### Equivalent-time folding (idea, not placed in a run; discuss first, 2026-12-07) —
**high priority among the OOS ideas**
From the same review: `dsp/src/bandwidth.rs` reconstructs a repetitive signal at a far
finer effective time step than the real sample rate, in software, with no hardware
help. It finds the signal's true period (FFT peak over a long stretch, refined by the
phase drift between sine fits on two halves of the record — `tone`/`unalias`), then
sorts every sample by its phase `t mod period` into many bins; because the sample rate
and the signal's period are never exactly commensurate, successive cycles land at
different phases and the bins fill in a picture finer than one real sample interval —
this also undoes aliasing for a periodic signal above Nyquist, given a rough frequency
hint. This is **equivalent-time sampling that does not need hardware retriggering at a
sub-sample delay** — unlike the kind `CLAUDE.md`'s "Facts verified on real hardware"
rules out ("there is no trigger time finer than a sample: equivalent-time sampling is
not built"), which is about the VDS1022's own hardware trigger. OOS's version only
needs a long run of ordinary real-time samples of a repetitive signal, which on our
5100-sample-per-record hardware would mean folding samples from *many successive
captures* of the same periodic signal into the same phase bins — the same "accumulate
across many captures" shape persistence/colour-grading already uses. Marked high
priority because it reopens a conclusion `CLAUDE.md` states as settled fact, and
because it would give real headroom on rise-time/overshoot/ringing measurements of
repetitive fast edges (a clock, a crystal, a switching edge) well past what one 100
MS/s capture alone can show.

### Jitter decomposition (idea, not placed in a run; discuss first, 2026-12-07) —
**medium priority among the OOS ideas**
`crates/core/src/jitter.rs` already gives raw time-interval-error (`time_errors`) and
`eye.rs` already recovers a clock and overlays bits; what is missing is turning that
TIE sequence into an actual diagnosis. OOS's `dsp/src/eye.rs` separates total jitter
into random and deterministic components with a dual-Dirac tail fit on the TIE
histogram (RJ/DJ), pulls duty-cycle distortion and data-dependent jitter from
conditional means (odd/even or rising/falling edges), and finds periodic jitter
(coupling from a nearby switching supply, say) as a peak in the FFT of the TIE
sequence itself. Without this, a user sees "jitter is large" with no way to tell
whether it is random, a duty-cycle problem, or a coupled tone — which is usually the
actual question. Builds on data we already compute (`jitter::time_errors`), so this is
mostly new analysis on an existing signal, not a new acquisition path.

### Power-measurement limits and operating points (idea, not placed in a run; discuss
first, 2026-12-07) — **low priority among the OOS ideas**
`crates/core/src/power.rs` already gives ripple, mains harmonics and real/apparent
power from a voltage and a current channel. OOS's `dsp/src/power.rs` computes the same
kind of raw quantities but also checks current harmonics against the **IEC 61000-3-2
class A** limits (an actual pass/fail against a standard, not just the harmonics
themselves), and adds switching loss, inrush-current detection, efficiency, safe
operating area, and a PWM duty-cycle trend over time. Lower priority than the two
above because it's aimed at power-electronics/motor-drive bench work, which has not
been this project's focus so far — worth it mainly if that becomes a real use case.

### Auto-identify: "what is this signal" (idea, not placed in a run; discuss first,
2026-12-07)
A bigger idea than the three above, from the same review of dekajoule's OOS
(`dsp/src/identify.rs`): point it at one or more unknown channels with no decoder or
trigger set up yet, and have it name what is on each one, instead of the user picking
a decoder and its parameters first. OOS's `identify(channels, dt) -> Vec<Finding>`
sorts a channel into flat (DC) / two-level (logic) / analog from its stats and
histogram levels, then: a logic signal with a regular period becomes clock / PWM /
pulse train (with glitch or missing-pulse anomalies found along the way); an irregular
one gets a unit interval from the edge spacing, snapped to standard baud rates within
±3 %, and the guess is only kept once it is confirmed by actually running the matching
decoder (CAN's CRC, LIN's parity/checksum, UART's stop bits) — never offered on the
unit-interval match alone. An analog signal is sorted into sine / mains hum / triangle
/ sawtooth / noise by its harmonics and noise floor, with envelope and per-cycle
frequency giving AM/FM, gaps in activity giving bursts, and sync-pulse rate giving
composite video. Across channels it looks for I2C and SPI as a *group* (I2C: both
lines idle high, SDA only changes while SCL is low except start/stop; SPI: a bursty
regular clock, data next to its edges, an optional chip select), each confirmed by
decoding it, and keeps a note of which channels a found bus has already claimed so
they are not also reported as standalone logic. A `TriggerHint` comes with each
finding, so the result is not just a label but a trigger and decoder to offer.

We already have the pieces this would be built from — decoders for all of these buses
(`crates/core/src/decode.rs`, `decode/`), `crate::levels` and the edge-spacing/unit-
interval logic `detect_baud` already uses for UART, and `spectrum.rs` for harmonics.
What is missing is the layer above them: the per-channel/per-group classification, and
the orchestration that tries each hypothesis and keeps it only once confirmed. Worth
discussing as its own, larger run once picked up — not a quick addition like the three
above.

### Ideas from a wider look across the field (ngscopeclient/scopehal and
OpenHantek6022, code review, 2026-12-07; see the reference sections near the end of
this file)
- [ ] Low priority. OpenHantek6022 (same class of budget 8-bit USB scope as ours) has
      a named "trade sample rate for resolution/SNR" mode: box-car-average the native
      rate down by a user-chosen factor (up to 200x) to get effective bits back from
      the 8-bit ADC. We already have the primitive (`crates/core/src/processing.rs`'s
      `smooth`), just not wired up as its own user-facing mode with an effective-
      bits/rate readout the way theirs is. Note (checked 2026-12-08): Acquire → **High
      resolution** already exists (each sample the mean of up to 16 neighbours,
      `docs/features/acquisition.md`); what is new is the chosen factor (beyond 16)
      and the effective bits and rate shown

### Ideas
- [ ] A `visa` transport that loads an installed VISA library (NI-VISA, Keysight IO
      Libraries) at run time: on Windows the only way to instruments that keep their
      vendor's USBTMC driver instead of WinUSB (run 55, 2026-12-07). Needs a licence
      check of whatever binding is used, and a machine with VISA to try it

### Asked for by the user (2026-12-07)
- [ ] Probe compensation another way, as an option: from the phase relations of the
      odd harmonics of the 1 kHz square (the user's note: "Ik denk dat de probe
      afregel software naar de fase verhoudingen kijkt van de oneven harmonischen van
      de aangeboden 1KHz blokgolf"). Today `crates/core/src/probecomp.rs` looks at the
      corners in time. Would let faster scopes and probes be compensated with it once
      other scopes are supported
- [ ] macOS: no "Window" menu in the menu bar listing the open windows (views)
- [ ] Updating itself from the update check? **Think it through with the user
      first**: today the program never downloads anything (`src/updates.rs`, the
      first-start question), and this would break that rule

### From the brainstorm
Imported on 2026-12-04 from "Useful engineering stuff" in the artifact "OWNOScope —
feature brainstorm backlog"
(https://claude.ai/artifact/9DdFti44SAWuu2jjBNN6Dk); the number in brackets is its
usefulness score there (0–10). Its "Always-on rewind buffer" was run 36, and runs 37 and
38 took the thresholds, protocol layers, decoders and export.

Working with decoded data:
- [ ] Device and register-map profiles: a file the user can edit gives I2C/SPI
      registers names and scaling ("humidity: 47.2 %") [8]
- [ ] Bus statistics: frames, errors, frames a second, bus load, over time in the
      Trend window [7]

Logs and correlation (uses the timeline of `crates/core/src/timeline.rs`, run 36):
- [ ] Show a timestamped firmware or serial log along the capture timeline [8]. The
      matching of the two clocks is the thing to discuss
- [ ] Mains brownout logging: gapless log and a capture on a sag, to compare with
      outside events [6]

Timing checks and pass/fail:
- [ ] Timing limits from a small spec file (rise, fall, setup, hold), pass or fail on
      the readings [7]
- [ ] Setup and hold check between clock and data [6]. 10 ns a sample at best; builds
      on Delay A→B. Needed for the setup and hold limits above

Rare events and special measurements:
- [ ] Unattended trigger hunt: tries levels and holdoff until a rare glitch is caught
      [7]. What counts as caught is to be defined
- [ ] Score a capture against saved reference traces (rise time, overshoot, ringing,
      spectrum) [6]
- [ ] Stitch captures of a repeating event into a timeline of more than two rails [6].
      One channel has to stay on the trigger signal, so one new rail a pass
- [ ] A short written account of a capture in the report [5]
- [ ] Cable fault finding by reflection (TDR) [5]. 10 ns a sample is about 1 m of
      cable

### Low priority
- [ ] eframe's `glow` renderer as a fallback where `wgpu` finds nothing (a Pi 3 without
      Mesa's Vulkan drivers does not start; `docs/development.md` "Graphics
      acceleration"). Only once someone has such a Pi.
- [ ] SWD decoder (SWDIO and SWCLK; from the brainstorm [6], parked by the user on
      2026-12-04). The largest of the 2-wire decoders; fast clocks leave little of the
      5K record

## Platforms and project
- [ ] Verify USB access on Windows with WinUSB
- [ ] Signing and notarizing for macOS

### Packaging notes (planned 2026-12-03; native packages built in run 29, see DONE.md)
Under `/usr` on Linux, `/usr/local` on FreeBSD:
- program in `bin/`
- `packaging/linux/OWNOScope.desktop` in `share/applications/`, the PNG and SVG icons in
  `share/icons/hicolor/` (this makes the menu entry in GNOME, KDE and others)
- `docs/`, `examples/` and the licences in `share/doc/ownoscope/`, in the repository's
  folder layout so that the manual's relative links hold (check them; TODO, DONE and
  TESTPLAN are left out). `install-desktop-entry.sh` is left out
- USB access: `packaging/linux/70-owon-vds1022.rules` in `lib/udev/rules.d/`; on
  FreeBSD `packaging/freebsd/ownoscope.conf` in `etc/devd/`
`packaging/package.sh` makes the `.tar.gz` and `.zip` files; the native packages go
beside it.
Fonts, pictures and languages are compiled in. User files (settings, calibration,
firmware) stay where they are, in `~/.local/share/ownoscope/`: do not move them.
The files are named `ownoscope-<version>-<platform>.deb`, `.rpm`, `.pkg`; the install
script (`packaging/install.sh`) builds these names. FreeBSD needs `pkg install ./file.pkg`
(`pkg add` fetches no dependencies) and `service devd restart`; the `.deb` and `.rpm`
reload the udev rules themselves. Test machines for Ubuntu and Fedora are described in
CLAUDE.md.
Not planned: AppImage (installs no menu entry or USB rule), Flatpak (cannot install
the rule; USB access from its sandbox is awkward). Distribution repositories and
FreeBSD ports maybe later. Update `docs/installation.md` with the packages.

### FreeBSD notes (built 2026-12-01)
`nusb` has no FreeBSD support, so `crates/instruments/src/usb.rs` uses the system's libusb there. Results
and what is still to try are in TESTPLAN.md ("Other platforms").
- The generator's port is not searched for on FreeBSD (`--port /dev/cuaU0`).
- Keeping the computer awake works only under GNOME; the screen also through `xset`.
- Nobody is known to use it on a FreeBSD desktop (asked, not yet answered): claim only
  what was tried.

Test machine (FreeBSD 15.1): **disks deleted 2026-12-03**; `~/.cache/ownoscope-freebsd/`
keeps `start.sh`, `vmssh`, the login key and `seed/`. To make it again: download
`FreeBSD-15.1-RELEASE-amd64-BASIC-CLOUDINIT-ufs.qcow2.xz`, unpack it as `vm.qcow2`, grow
it (`qemu-img resize`), copy `/usr/share/OVMF/OVMF_VARS_4M.fd` to `vars.fd`. `start.sh`
(with the argument `scope` the VDS1022 goes to the machine; a running one takes devices
with `device_add usb-host,...` on `monitor.sock`, as the generator, 10c4:ea60, did),
`vmssh` runs a command in it. 2 GB and 4 GB of swap, in a memory-capped scope: a 4 GB
machine ran the computer out of memory and the editor was killed. Build with `-j3`; the
source goes to `/root/ownoscope` (copy with `git archive`). Never cut it off while it
first boots (make `vm.qcow2` again if it hangs); if SSH refuses the key after that, run
`seed/user-data` in it from the console (login `root`, no password). Shut down with
`vmssh poweroff`.

### Raspberry Pi notes (looked into 2026-12-01)
Releases carry an ARM package (`linux-aarch64`, built on `ubuntu-22.04-arm`, glibc
2.35) since run 28. **Not run on a Pi yet**; the user is to try one on a Pi 4 with the
latest Raspberry Pi OS (the 0.4.0 release also has one). What to try is under "Your
tests" in TESTPLAN.md.

- Aim: 64-bit Raspberry Pi OS (Bookworm or newer) on a Pi 4 or 5. A Pi 3 would likely
  need eframe's `glow` renderer instead of `wgpu`.
- If it has to be built on the Pi, 2 GB or less may need swap.
- The window needs 900×560: an 800×480 touch screen is too small (separate item if
  wanted).
- Ask the user: which Pi and memory, OS and screen, SSH access.

## Reference: FlorentBR's software
github.com/florentbr/OWON-VDS1022 (checked 2026-11-29). GitHub reports **no license**:
use it to learn how the scope behaves and write our own code; do not copy.

`api/python/vds1022/vds1022.py` shows the USB commands for the items above:
`set_trigger` (holdoff, pulse, slope, alternate, external), `_push_sampling` (roll mode,
peak detect), `force_trigger`, `read_iter` (continuous reading), `calibrate`,
`set_multi`. `decoder.py` in the same folder has I2C, UART and 1-Wire. The vendor
manual is `doc/manual_en.pdf`. The vendor program's Java classes were read with
`javap` for protocol facts only (2026-11-30, run 6).

## Reference: Oszi Waveform Analyzer
github.com/Elmue/Oszi-Waveform-Analyzer, described at
netcult.ch/elmue/Oszi-Waveform-Analyzer (checked 2026-11-29: version 3.0, commit
2ce3e93). C# for Windows, actively developed. It analyses captures after the fact and
has no live view of the VDS1022. License **GPL-3.0**, ours is MIT: use it to learn and
write our own code; do not copy code, and do not commit its sample files.

Where to look:
- `Compiled/Manual.htm`: manual with every feature
- `SourceCode/ExImport/Owon.cs`: OWON's BIN, CAP and CSV formats, worked out from the
  vendor's Java software; `Compiled/Samples/` has VDS1022 files in all three formats
- `SourceCode/Operations/`: decoders (`Decode*.cs`), A/D conversion, math, filter
- `SourceCode/PostDecoder/`: ISO 7816, ISO 14230, PN532

Left out on purpose: transfer from other makes of scope, and the VDS2052 (this program
is for the VDS1022).

## Reference: dekajoule's OOS
github.com/dekajoule/oos (checked 2026-12-07). An experimental OS for the Rigol
DHO800/DHO900 scopes: replaces the stock software with a Linux 6.12 kernel and a new
scope application in Rust, including a platform-independent `dsp` crate of pure signal
processing (edges, triggers, measurements, spectrum, protocol decoders) and a UI crate
with the rendering pipeline. License **GPL-2.0-or-later**, ours is MIT: use it to learn
and write our own code; do not copy code. Different hardware target (Rigol, not OWON),
but its auto set-up, measurement and rendering code reads as mature and is worth
comparing against ours from time to time.

Where to look (for the items in the Backlog above and later comparisons):
- `dsp/src/lib.rs`: the crate's own index of what each module does
- `ui/src/wave/levels.rs`: `periodic()`, `mid_level()`, `flat_noise()`, the auto set-up
  built on them (`autoset`, `place`)
- `ui/src/ui/autoset.rs`: the hardware auto set-up state machine (fast-to-slow
  timebase search, the fixed timebase used for levels, settle/give-up timing)
- `dsp/src/columns.rs`, `dsp/src/columns/fold.rs`: the renderer's per-pixel-column
  min/max projection straight from ADC codes, and the difference-array fold used for
  persistence/colour-grading
- `dsp/src/kernels.rs`: the `Kernels` table pattern for hot per-sample loops (a
  portable reference implementation, a board fills in faster versions, held to the
  reference by a test)
- `ui/src/ui/capture_rate.rs`: the waveforms-a-second / duty-cycle readout in the top
  bar

## Reference: ngscopeclient / scopehal
github.com/ngscopeclient/scopehal and scopehal-apps (checked 2026-12-07). A GPU-
accelerated (Vulkan) multi-vendor scope and protocol-analysis application: dozens of
SCPI/LAN/USBTMC/VXI-11/HiSLIP drivers (Agilent, Keysight, Rigol, Siglent, LeCroy,
Tektronix and more), deep-memory waveforms into the hundreds of megapoints, protocol
decoders and eye-diagram/jitter analysis. License **BSD-3-Clause** (`scopehal-apps`;
check each driver/submodule individually, they are not all the same project): a
permissive licence like ours, but still read to learn and write our own code, not to
copy — a licence that allows copying is not by itself permission to (see "Other
projects' code" in CLAUDE.md). The closest thing in the open-source world to where
phase 7 of [ARCHITECTURE.md](ARCHITECTURE.md) is taking us: many vendors, SCPI/LAN
transports, and memory depths far past the VDS1022's.

Where to look:
- `scopehal/Oscilloscope.h`: the driver interface every vendor implements (channels,
  timebase, sample depth, triggering); waveforms are queued (`m_pendingWaveforms`,
  `HasPendingWaveforms`/`PopPendingWaveform`) rather than returned in one call,
  closer to our own capture-thread-plus-event-queue shape than to a blocking read
- `scopehal/SCPIOscilloscope.h`: a thin layer over `Oscilloscope` for real
  instruments; the SCPI transport details live one level further down
  (`SCPIInstrument`, not yet read)
- `scopehal/AcceleratorBuffer.h`: lazy, dirty-tracked CPU/GPU-mirrored sample
  storage — the pattern behind the "lazy raw-to-volts conversion" item in the
  Backlog above
- `scopehal-docs` (hansemro.github.io/scopehal-docs), "Oscilloscope Drivers": a
  waveforms-per-second table per driver, measured at different channel counts and
  memory depths on real hardware — the habit noted in "The second scope" below

## Reference: OpenHantek6022
github.com/OpenHantek/OpenHantek6022 (checked 2026-12-07). Software for the Hantek
6022BE/BL and compatible (Voltcraft/Darkwire/Protek/Acetech) USB scopes: the closest
peer to the VDS1022 of anything looked at so far — a similarly cheap 8-bit USB-bulk
scope with volatile firmware pushed at every power-up. License **GPL-3.0**, ours is
MIT: use it to learn and write our own code; do not copy code.

Where to look:
- `README.md`: the downsampling-for-resolution mode (the "Ideas from a wider look
  across the field" item above), automatic input gain, and its calibration approach
  (short both inputs, step through ranges at a slow timebase, save to EEPROM/.ini —
  close to our own `--calibrate`)
- Its own notes on hardware limits (48 MS/s dropped for unstable USB streaming, two
  channels capped below 30 MS/s) are a useful sanity check when tuning our own USB
  transfer sizes and rates, even though the VDS1022's limits are different

## Later (decided 2026-12-06)
Other makes of scope as live scopes. Decided 2026-12-01 not to (ngscopeclient covers
them); reversed 2026-12-06: runs 43 to 57 make the program ready for them
([ARCHITECTURE.md](ARCHITECTURE.md)), and a driver for one waits until such a scope is
at hand. Phase 7 there (more channels, lists from the device, wider samples) comes with
it.

### The second scope: Siglent SDS1204X-E (named by the user, 2026-12-07)
4 channels, 200 MHz, 8 bits, LAN and USB (USBTMC). Waits until it is plugged in; needs
its exact `*IDN?` answer and Siglent's programming guide for its firmware (the driver is
written from that guide and recorded answers, nothing from other projects). Steps:
1. First contact: `--list-devices --network`, `--scpi-query <ip> "*IDN?"`, or USBTMC
   (the kernel's `usbtmc` driver detached): the first real test of the SCPI client,
   VXI-11/HiSLIP, the LAN search and USBTMC; expect fixes
2. Driver (`crates/instruments`, like `mock_scpi.rs`): claims it by `*IDN?`; its
   capabilities; settings to its commands (`C1:VDIV`, `TDIV`, trigger); Run, Stop,
   Single, Force; reading a screen's worth of points (not the whole deep memory) as a
   binary block, scaled from V/div and offset; tests on recorded answers
3. A first working version within today's limits: CH1 and CH2, the fixed lists mapped
   to the nearest of its 1-2-5 steps
4. Phase 7 as this scope needs it: four channels (settings, frames, core, inspector,
   readings, colours, math, decoders, exports, SCPI server, MCP); controls greyed by
   capability (no gapless streaming, multi port, calibration or firmware); a capture
   rate of a few a second over LAN; its own auto set or ours with its lists
5. Bench cases with the test generator on its inputs; facts in CLAUDE.md, the manual.
   Worth adopting a habit from ngscopeclient's `scopehal` docs here: a small table of
   channels × memory depth → waveforms/second, measured on the real instrument, next
   to the facts for the scope in CLAUDE.md — the kind of thing that's free to check
   while this driver is being written and genuinely useful once a second or third
   make of scope makes comparison possible

## Not planned (decided 2026-12-02)
Writing CAP or OWON's other formats: their files are read, but there is no backward
compatibility with OWON's software.

## Not planned (the hardware cannot)
Segmented memory without dead time (the history in run 0 is the software stand-in),
delayed/dual timebase, digital (logic analyzer) channels, a frequency counter on the
trigger comparator, LAN/web control on the device itself, true power analysis without a
current probe, eye diagrams or analysis beyond the 25 MHz analog bandwidth.
