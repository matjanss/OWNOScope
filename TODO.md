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

(Runs 62 to 64, picked on 2026-12-08, are done.) After run 65 no run is planned until
the second scope is on the bench ("The second scope" below).

### Run 65: auto ranging, until it works (only this; planned 2026-12-08)
`crates/core/src/autorange.rs`. **Ask the user at every choice; assume nothing.**
From 2026-12-08, after step 2, the user said **no more questions for this run**: choose,
write the choice and its reason down, and loosen no agreed limit.

**Reported** (user): a wrong or slow range; the position or level moves; and what run 62
was to fix (DONE.md, "Run 62, first part": position recentred, a signal turned off or
under 30 mV, a sine turned down; video https://youtu.be/CD1GEzHWRrs around 0:40). Taken
as still open. That list came from a Claude chat this repository's sessions cannot see:
ask the user to paste anything from it that is not in DONE.md.

**Agreed** (user, 2026-12-08):
- A channel with no signal goes once, after the wait, to the **finest range at which its
  noise or pickup stays on screen**, then holds.
- Done when **both**: the simulated tests pass, and the auto ranging bench cases pass
  **20 times in a row** on the scope.
- The signal generator may be rewritten as the tests need; at most 3.3 V.

**Seen on the bench** (2026-12-08, "quiet inputs" step, also on `main` before run 64):
ranges end at [0, 2] after 10 to 48 changes (the ranges pass, more than 6 changes do
not), or stay at [7, 7] after over 100 changes. Neither is explained.

**Suspects from reading the code, none verified:**
1. The finest range holds about 50 mV: pickup of 40 to 60 mV clips there, which widens
   by 2 or 3 ranges, then follows down again, round and round
2. One capture over 30 mV restarts the quiet wait and allows the finest range to be
   asked for again, which can undo a range picked by hand
3. Any change of settings, a trigger level that follows noise too, empties what was
   seen, so a finer range is put off for as long as the level keeps moving
4. `fit()` is given clipped extremes after an overload; a position moved then stays
5. One clipped capture widens at once, and steps of 2 or 3 can overshoot and come back
6. A signal slower than the 1.2 s window looks small: zoom in, clip, widen

**Test strategy**, four layers, each catching what the one below cannot:

| Layer | Catches | Limits |
| --- | --- | --- |
| Rule tests (as now) | One rule at a time | Ideal square waves, no feedback from a converter |
| Simulated converter, closed loop | Hunting, drift, slowness, history dependence | Only the faults the model holds |
| Generator on the bench | Real noise, relays, settling, timing | 3.3 V at most; DAC steps of about 13 mV |
| By hand (TESTPLAN.md, not a condition) | How it feels, a probe really pulled off | Needs the user |

The simulated converter clips at the range's ends as set by range and position, rounds to
counts, adds noise, pickup and spikes, spoils the first captures after a range change,
and takes captures at the real rate. Every scenario starts from all 10 ranges and several
positions, and runs long after it should have settled. Scenarios: steady square and
sine; turned down and up, in steps and slowly; vanishing and returning; noise only;
mains pickup of 20 to 100 mV; swings just under, at and over 30 mV; single spikes; an
offset far from 0 V; slower than the window; ×1 and ×10 probes; both channels at once;
inverted; AC coupling; the operator picking a range or position by hand meanwhile.

Checked in every scenario:
- it settles within the agreed time, and then **nothing changes at all**
- no setting is visited a second time on the way (no round trips)
- the final range is in the agreed band, the same from every starting range
- the position and the trigger level move only where the agreed rules say so

**Steps, in this order:**
- [x] 1. **Behaviour in numbers, agreed with the user** (2026-12-08): written in
      `docs/features/acquisition.md`, "Following the signal" (the manual is ahead of the
      code until step 5 is done). Nothing from the other chat is missing beyond DONE.md
      (user). **Fixed numbers, no new settings** (user, same day, after looking at
      OpenHantek6022, ngscopeclient and OOS: none has continuous auto ranging, and they
      keep numbers fixed): no Calm / Normal / Quick and no threshold preference, which
      had been agreed first. For steps 3, 5 and 6: finer under 2.5 div after 1.2 s and
      5 captures; wider over 7.2 div, clipped or off screen after 2 captures; settled in
      3 s; no signal under 30 mV, back above 40 mV, answered after 1.2 s; best range =
      at most 5 div, picked on switching Auto on, on a signal's return and after
      widening; position moved only as far as needed and never back; hand, auto set and
      remote changes of volts/div or position switch that channel's Auto off, and of the
      level "Keep on the signal" (so "a range picked by hand" scenarios check that it
      goes off)
      After step 2 (user, 2026-12-08): the level waits 2 captures, is left alone while
      the signal is under half a division, and goes only by captures that themselves
      show both levels (not the wait window); a channel without a signal never has its
      position moved, also on the way down from a coarse range where its noise still
      looks like a signal
- [x] 2. **See what it does**: record each decision with its reason (channel, capture's
      extremes, clipped, range, position, level, time) from the window and the bench.
      Reproduce each reported symptom and both bench failures on the scope; say for each
      suspect whether it is real. Report before fixing
      Done 2026-12-08: TESTPLAN.md, "Run 65, step 2"; `OWNOSCOPE_AUTORANGE_LOG=1`
- [x] 3. **Simulated converter** and the scenarios and checks above, in the core's tests.
      Done 2026-12-08: `crates/core/src/autorange/sim.rs`, 20 scenarios, 16 failed. One
      fault was the model's (the AC mean fell in with a 1 kHz square). The code's: no
      best range on switching on or after widening (not suspected before); position
      moved from coarse or clipped extremes (4); quiet goes to 5 mV/div where pickup
      then clips (1); no 30/40 mV hysteresis, one capture restarts the quiet wait (2);
      the other channel and the level empty what was seen (3); one capture widens (5);
      the level follows noise and flat captures
- [x] 4. **Generator firmware** (`tools/siggen`): new commands, the old ones unchanged:
      `wave`, `ramp`, `float` (2026-12-08, uploaded and measured; its README)
- [x] 5. **Fix**. Done 2026-12-08: the rules could not be met one fault at a time (they
      are interlocked), so the per-channel part of `frame()` was rebuilt in one commit,
      against the scenarios that failed before it; then "your hand wins" in the window.
      All scenarios pass. With other noise seeds, signals within a few noise widths of
      30 mV and 50 Hz pickup of 40 to 100 mV can in under 1 % of starts settle later
      than 3 s or take one step back
- [ ] 6. **Bench cases**: the one "auto ranging" case split into several (coarse to
      fit, overload, steady, turned down, quiet, pickup, return, position and level),
      each reporting its decisions when it fails. No limit is loosened without asking.
      Then all of them 20 times in a row, and the whole bench once
- [ ] 7. Manual, `docs/about.md`'s table, TESTPLAN.md (results, and a short checklist by
      hand under "Your tests"), DONE.md, merge

Likely more than one session: after any step the state is in the commits, the ticks
here and TESTPLAN.md.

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

### Deep memory: the raw-codes `Frame` (discussed 2026-12-07, timed in run 63; waits for
the second scope)
Phase 7 of [ARCHITECTURE.md](ARCHITECTURE.md) opens the door to scopes with millions of
points. Run 63 timed what that costs (TESTPLAN.md, "What a long record costs"): the
analysis and the filters came first (run 64, done), not the conversion from codes to
volts. The second scope will show how deep records really are.

- [ ] Move `analyze` out of the window's thread (`OscApp::analyze`, `src/app/mod.rs`),
      if records are long enough to matter: after run 64 it takes 0.2 ms at 5,000
      samples, 40 ms at 1M and 0.4 s at 10M (user, 2026-12-08: wait for the second scope)

- [ ] Keep the codes on `Frame` and convert where volts are needed, **for memory**, not
      speed (the conversion is 48 ms of a 10M capture). Today `values()`
      (`crates/core/src/acquisition/engine.rs`) turns the whole record into
      `Frame.ch: [Option<Vec<f32>>; 2]`, 80 MB for two channels of 10M against 40 MB of
      codes, for every capture kept. `Samples { raw: Vec<i16>, volts_per_step,
      volts_at_zero }` (`crates/instruments/src/scope.rs`) is already generic: keep it
      and the scale on `Frame`, with a `Frame::volts_in(c, range)` for those that need
      volts (`trace_points` knows its range already). Touches every consumer: a run of
      its own. As in dekajoule's `codes.rs`/`columns.rs` and scopehal's
      `AcceleratorBuffer` (see the references below)
- [ ] With it, if records are several million points: buffers used again from a small
      pool (as scopehal's `WaveformPool`). A fresh 10M conversion is 48 ms, 9 ms into a
      buffer used again; at 1M the allocator already does this

- [ ] Priority raised from the review below, for the same reason: the persistence
      raster's `for row in s.low..=s.high` fill (next item down) and a full-record
      edge search for trigger refinement (not yet in `softtrig.rs` — check whether a
      narrow window around the hardware trigger point is searched first, the way
      dekajoule's `codes::refine_lane` does, before falling back to the whole record)
      both scale with record length and capture rate. Both stay "nice to have" at
      5100 samples; both become real costs at deep memory, for the same reason as the
      two items above.
      Run 63, without a scope: the fill as below; the narrow window was not timed by
      itself (`make_frame` without filters is 52 ms at 10M, most of it the timing test's
      copy). **Not tried with a real scope** (user, 2026-12-08: keep it)

### Ideas from dekajoule's OOS (code review, 2026-12-07; see "Reference: dekajoule's
OOS" near the end of this file)
- [ ] SW, **priority raised** (see "Deep memory" above): `crates/core/src/persistence.rs`'s `Raster::count()` walks
      every row a span covers to add or remove a hit (`for row in s.low..=s.high`),
      up to 400 writes for one column of one capture with a steep (near-full-height)
      edge. OOS's renderer (`dsp/src/columns/fold.rs`) uses a difference-array trick
      instead: write `+weight` at a span's top row and `-weight` just past its bottom
      (two writes, whatever the span's height), batch many captures' worth of these,
      then do one cumulative-sum sweep per column to get the actual pixel counts.
      Worth adopting for `Raster::count`/`expire` if persistence or colour-grading
      ever shows a real cost at high capture rates; not urgent at today's 5000-sample
      record depth and capture rates, but a clean, self-contained change.
      Run 63, without a scope: 0.5 ms at worst for one capture of one channel on made-up
      sines; **not tried with a real scope** (user, 2026-12-08: keep it)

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
