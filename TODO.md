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

(Runs 62 to 66, of 2026-12-08 and 2026-12-09, are done.)

No further run is planned until the second scope is on the bench ("The second scope"
below).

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

### FFT on a Math trace (idea, not placed in a run; discuss first, 2026-12-10)
Today `fft_source` (`src/app/mod.rs`) is a bare `usize` clamped to 0/1 — the spectrum
and spectrogram views can only look at raw CH1 or CH2
(`f.ch[self.s.fft_source.min(1)]` in `src/app/views.rs` and
`src/app/spectrogram_window.rs`). A Math trace (`analysis::math_trace`,
`crates/core/src/analysis.rs`) is already computed fresh per frame as a plain sample
array at the capture's own `dt`, purely for display — nothing stops feeding that into
the spectrum engine instead of a raw channel.

Why: FFT of CH1−CH2 (differential/common-mode spectrum) and of CH1×CH2 (power
spectrum, ties into `power.rs`) are standard vendor features, not reproducible by
FFT-ing either channel alone. FFT of a `diff(ch1)`/`int(ch1)` formula is also
well-defined (acts like a jω / 1/jω filter in the frequency domain, not "the same
FFT, differentiated").

- [ ] SW. Turn `fft_source` into a small enum (CH1 / CH2 / Math) instead of a clamped
      `usize`. Call sites assuming it's a channel index, as of the clone taken
      2026-12-09 (HEAD past `56d9248`): `src/app/mod.rs` (183, 348, 462, 1132-1133,
      2575, 3596), `src/app/views.rs` (473, 486, 508, 575, 632),
      `src/app/spectrogram_window.rs` (146, 215, 358, 408), `src/app/spectrum_settings.rs`
      (54). The unit-lookup sites (`settings.ch[idx].unit()`) need to switch to Math's
      own `unit()` function (already exists for the Math display) instead of assuming
      a channel's unit applies
- [ ] A hover-tip for the FFT source control: non-linear (`Mul`/`Div`) and logic
      (`xor` etc.) math ops produce real spectral mixing products or edge harmonics in
      their FFT — correct, but easy for a user to misread as noise if undocumented

### SCPI client against our own server with a real VDS1022i (idea, not placed in a
run; discuss first, 2026-12-10)
"Not yet verified" above already flags the gap: the SCPI client has only been tried
against our own server with the **mock** scope behind it (runs 56 and 57), never a
real instrument — server+mock or client+test-server, never both ends real.

The idea: write a small driver, the same shape as `mock_scpi.rs` (the reference SCPI
driver, `crates/instruments`), that claims an OWNOScope SCPI server by its own
`*IDN?` (confirmed in `src/scpi.rs` tests: replies starting `"OWNO,Scope
VDS1022,..."`) and maps its existing SCPI dialect — `:CHANnel:SCALe`/`COUPling`,
`:TRIGger:LEVel`/`SLOPe`/`MODE`/`TYPE`, `:ACQuire:MODE`/`AVERage`,
`:WAVeform:PREamble?`/`DATA?`, `RUN`/`STOP` — onto `Setup` and the `Scope` trait
(`crates/instruments/src/scope.rs`). That's the same shape "the second scope"
(Siglent) driver will need, but pointed at ourselves.

Then: machine A runs OWNOScope with a real VDS1022i attached, in SCPI server mode
(`--scpi`); machine B runs OWNOScope with this new driver pointed at machine A's
address over LAN. First real-hardware, two-machine test of the whole server+client
round trip, ahead of the Siglent actually arriving — exercising the general
multi-vendor `Scope`-trait machinery (phase 7, ARCHITECTURE.md) end-to-end with real
USB-sourced data over a real network link, not fakes on both ends.

- [ ] USB (well, LAN). Settle first whether the existing SCPI dialect
      (`:WAVeform:DATA?` et al.) already exposes everything the `Scope` trait needs
      (both channels' live samples, trigger state, capability negotiation), or
      whether driving ourselves surfaces a gap in the server's own SCPI coverage that
      a third-party scope wouldn't hit the same way
- [ ] The driver itself, tested against the mock server first (as the existing SCPI
      client tests do), then against a real server + real VDS1022i across two
      machines (needs a second machine on the same network, and the scope wired up)

### Ideas
- [ ] A `visa` transport that loads an installed VISA library (NI-VISA, Keysight IO
      Libraries) at run time: on Windows the only way to instruments that keep their
      vendor's USBTMC driver instead of WinUSB (run 55, 2026-12-07). Needs a licence
      check of whatever binding is used, and a machine with VISA to try it

### Asked for by the user (2026-12-10)
- [ ] **Check the AC / DC / GND coupling behaviour: "something weird is going on"**
      (the user, 2026-12-10; no details yet). Ask the user what they saw before
      digging (which scope, range, signal, which coupling, what was expected). Start
      from: the coupling bits in the channel word (`owon_vds.rs`: AC 0, DC 1, GND 2),
      the zero values and calibration per coupling, how the program shows GND (zero
      line, offset, readings), auto ranging and auto set with GND or AC, and the
      trigger on AC. On the scope with the generator: DC level (`dc <ch> <volts>`) and
      a `wave` with offset in each coupling, and compare readings and trace; add a
      bench case once the fault is found

### Asked for by the user (2026-12-07)
- [ ] Probe compensation another way, as an option: from the phase relations of the
      odd harmonics of the 1 kHz square (the user's note: "Ik denk dat de probe
      afregel software naar de fase verhoudingen kijkt van de oneven harmonischen van
      de aangeboden 1KHz blokgolf"). Today `crates/core/src/probecomp.rs` looks at the
      corners in time. Would let faster scopes and probes be compensated with it once
      other scopes are supported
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
