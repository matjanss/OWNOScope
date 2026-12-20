# Architecture: front ends, core and instruments

**Status: plan, agreed with the user on 2026-12-06. Phase 0 (run 43) and phase 1 (run 44) done on 2026-12-06; phase 2 (run 45) done and reviewed on 2026-12-06; phases 3 and 4 (runs 46 to 50) and phase 5 (runs 51 and 52: the core API, the core crate) done on 2026-12-06; phase 6 (runs 53 to 57: SCPI transports, network instruments) done on 2026-12-07.** The work was runs 43
to 57, recorded in [DONE.md](DONE.md); this file says what they built towards and why.
Phase 7 is still to come ([TODO.md](TODO.md)). The decisions taken are listed at the
end.

## Goal

A window that is a front end on a core without a window, and a core that reaches scopes
only through an instrument layer. A new make or model of scope then means a new driver,
not a change to the program.

When the work is done:
- the VDS1022 works exactly as before: the same commands to the scope, the same bench
  results;
- the compiler keeps the layers apart: no driver reaches into the settings, nothing in
  the core uses egui;
- SCPI works over LAN (raw socket, VXI-11, HiSLIP, with instruments found on the
  network) and over USB (USBTMC). LAN is tested over a real network against our own
  SCPI server and a mock SCPI scope in a test machine; USBTMC against fakes only;
- the window connects to a network instrument by address or from the list found.

Not the goal now: a second make of scope (that starts with a driver, later), a program
that adapts to more channels or other range lists (phase 7, sized when a second scope is
at hand), or a rewrite. Code is moved, not rewritten, except where the boundary forces a
translation (`Setup` in place of `Settings`).

## Rules

- **No code is copied from projects read for ideas, whatever their licence** (MIT and
  BSD included). They are read to learn how things work; our code is written by us.
  Copying needs the user's explicit approval, asked for beforehand, naming the code, its
  source, its licence and why. Crates used as dependencies are fine, if their licence
  lets the program stay MIT (no GPL).
- Each layer depends only on the one below it.
- Front ends use only the core's API. Anything the window can do, the SCPI server and
  MCP reach the same way.
- The scope's hardware keeps doing what it does now. Software never stands in for the
  scope's trigger; it triggers only where it does today (below).

## The target

```
┌──────────────────────────── FRONT ENDS ─────────────────────────────┐
│  Window (egui)        SCPI server (TCP)     MCP         Command line │
└───────────────┬─────────────────┬─────────────┬────────────┬────────┘
                │  core API: commands in · state and events out · stores to read
┌───────────────┴──────────── CORE (crate ownoscope-core, no egui) ────┐
│  Session    connecting, status, firmware consent, calibration       │
│  Engine     triggered, roll and gapless capture; software trigger;  │
│             frames, averaging, filters, probe correction            │
│  Stores     latest, recent, timeline, logger, charge, mask, recording│
│  Procedures auto set, self test, sweep                              │
│  Settings   what the user wants, in physical units                  │
│  Virtual devices  demo, sound input                                 │
└───────────────┬─────────────────────────────────────────────────────┘
                │  Scope trait · Capabilities · Setup · Capture · Chunk
┌───────────────┴──────────── INSTRUMENTS (crate ownoscope-instruments) ┐
│  Registry    finding devices, connection strings, starting them     │
│  Drivers     owon_vds · later SCPI scopes · signal generators       │
│  Protocols   OWON commands · SCPI (queries, blocks, *IDN?)           │
│  Transports  USB bulk · serial · TCP · USBTMC · VXI-11 · fakes      │
└─────────────────────────────────────────────────────────────────────┘
  Signal toolkit (pure, in the core crate, used by core and front ends):
  analysis, measure, decode, spectrum, eye, jitter, power, formula, …
```

The app (`ownoscope`) stays at the root of the workspace, so packaging, the release
workflow and the binary's name do not change. The crates live in `crates/`.

### Capturing is split in two

- **The core, for every device:** triggered, roll and gapless capture, the software
  trigger, lining captures up, averaging, frames, the timeline. It does not know which
  scope it talks to.
- **The driver, for one device:** how the scope is armed, polled and read, and its
  quirks. For the VDS1022: the 50 samples before the screen, the roll lag and junk
  samples, the settling time, joining streamed blocks by the cursor, the FPGA upload,
  the flash and its calibration.

### Triggering

| Function | Where |
|---|---|
| Edge, pulse width, slope, video, external, alternate, holdoff (the scope's FPGA) | driver: `Setup` → the same trigger words as now |
| Auto, Normal, Single, Force | the core asks, the driver carries it out |
| Which channel triggered, where the trigger is in the samples | delivered with each capture |
| Finding the crossing, lining up, dropping captures that do not match, averaging | core (today's `make_frame`) |
| Roll mode, gapless scrollback, trigger on decoded fields, demo, sound input | core, in software, as today |
| Trigger and pass/fail output on the multi port | driver extra, driven by the core |

Which trigger kinds the scope can be trusted on (today the edge trigger is checked
against the samples, pulse, video and external are not) becomes a capability.

### Every function of the VDS1022 stays

| Function | Commands | Reached through |
|---|---|---|
| Channels: on, coupling, range, position | `SET_CHANNEL`, `SET_CHL_ON`, `SET_VOLT_GAIN`, `SET_ZERO_OFF` | `Setup` |
| Sample rate, trigger position | `SET_TIMEBASE`, `SET_PRE_TRG`, `SET_SUF_TRG` | `Setup` |
| Trigger (all of the above) | `SET_TRIGGER`, `SET_EDGE_LEVEL`, `SET_SLOPE_THRED`, `SET_TRG_HOLDOFF`, `SET_TRG_CDT_*`, `SET_VIDEOLINE`, `SET_EMPTY` | `Setup`, `force_trigger()` |
| Peak detect | `SET_PEAKMODE` | `Setup` (capability) |
| Roll mode, streaming | `SET_ROLLMODE`, `SET_DEEPMEMORY` | `start()` (capability) |
| Run, stop, data | `SET_RUNSTOP`, `GET_DATA`, `GET_DATAFINISHED`, `GET_TRIGGERED` | `start()`, `stop()`, `poll()` |
| Frequency counter | `SET_FREQREF`, the data header | with each capture (capability) |
| Multi port | `SET_MULTI` | driver extra |
| Flash: calibration, serial, version, phase | `READ_FLASH`, `SET_PHASEFINE` | when the driver starts |
| FPGA image | `QUERY_FPGA`, `LOAD_FPGA` | starting state "needs firmware" |
| Self-calibration, gain from a known voltage | `SET_ZERO_OFF`, `SET_VOLT_GAIN` in a loop | driver extra |

## Design decisions

What other projects do, and what we take from it (read for how they work, nothing
copied):

| Project | How | Taken |
|---|---|---|
| libsigrok (GPL-3) | per family a table of functions: scan, open, config get/set/list per key, start/stop; data pushed as packets with raw values plus scale and offset; SCPI over serial, raw TCP, USBTMC, VXI-11, VISA; firmware uploaded at scan, then waits for the device to come back | model tables per family, raw samples with scale, quirks by id and firmware version, a shared software trigger, re-enumeration |
| scopehal / ngscopeclient (BSD-3) | `Instrument` → `Oscilloscope` with typed methods and capability questions, cached settings, a queue of waveforms; SCPI transports (socket, VXI-11, USBTMC, serial, twin sockets); USB scopes in separate bridge programs speaking SCPI | typed interface, mock and demo devices, connection strings |
| IVI-4.1 IviScope | a required base group (acquire with an edge trigger) and optional groups (TV, runt, glitch, width triggers, min/max, continuous, averaging, auto setup) | capabilities as a base plus optional groups; settings the scope rounds are reported back |
| OpenHantek6022 (GPL-3) | firmware in RAM after every power-up, the device comes back under another id | starting a device can need a reconnection |
| pyvisa-py (MIT) | VXI-11, HiSLIP, raw socket, USBTMC, serial without native libraries | resource naming; that these transports are small enough to write ourselves |

No mature Rust client crate was found for VXI-11, HiSLIP and USBTMC (checked
2026-12-06). With a fitting licence: `visa-rs` (needs NI-VISA installed), `usbtmc`
0.0.1 (2021), `lxi` 0.1.3 (2019), and the core of omariglol (MIT, active, new, not on
crates.io: the one to try first). Not usable: lxi-rs (GPL), `instrument-ctl`
(non-standard licence). `scpi` (MIT) parses commands on the instrument side, a
candidate for our own SCPI server rather than for this. Runs 53 to 55 each start by
looking again; where no crate holds up, the transport is written here on `nusb` and the
standard library.

Run 53 looked again (2026-12-06) and wrote its own raw socket, serial line and SCPI
client: omariglol's core (MIT, git only) is a whole application's core (screenshots,
workspaces, Rigol-like drivers; `rand`, `base64`, `serde_json`; `rusb`, no serial);
`scpify` 0.3 (TCP and HiSLIP, no serial, hardly used), `instrumentrs` 0.1 (blocking
TCP and serial wrappers, no SCPI) and `instrument-core` 0.1.1 (no licence stated) add
less than they cost. omariglol's VXI-11 is worth a look again in run 54.

Run 54 looked again (2026-12-06): `rsvisa-rs` 0.6 (Apache-2.0, a pure-Rust VISA from
October 2026, 15 000 lines with its own session model, `libloading`, `regex` and an
old `mdns-sd`) would sit beside `MessageLink` rather than under it; `onc-rpc` (BSD-3)
gives only the RPC framing, a small part of VXI-11. VXI-11 and HiSLIP are written here;
mDNS uses `mdns-sd` (MIT or Apache-2.0, widely used, no async runtime).

Run 55 looked again (2026-12-07): `rust-usbtmc`/`usbtmc` (MIT or Apache-2.0, 2021) and
`tmc` (Unlicense, 2021) are on `rusb` 0.8, `rscpi` (MIT, 2024) on `nusb` 0.1 with one
release and no repository, `rs-usbtmc` has a non-standard licence. USBTMC is written here
on our `usb` layer (`nusb`, libusb on FreeBSD). Decided with the user: the program
detaches Linux's `usbtmc` kernel driver and talks to the interface itself, so every
system runs the same tested code; `/dev/usbtmc*` stays an address of its own, and the
kernel driver can become the default on Linux again if ours acts up. A `visa` transport
loading an installed VISA library (the only way to the vendors' USBTMC drivers on
Windows) is in the backlog.

1. **Native drivers in the program** (sigrok), not bridge programs (scopehal): the
   VDS1022 is the main device, and a bridge is a second program to manage.
2. **A typed interface** (scopehal, IVI), not key–value settings (sigrok). Capabilities
   are data: a base and optional groups, with the value lists the window shows.
3. **Settings go both ways.** `apply` returns what the scope took (a SCPI scope rounds);
   `refresh` reads back what was changed on the scope itself. The window already takes
   over settings changed by remote control.
4. **`Setup` is what the scope's input sees:** volts at the input, seconds, sample rate.
   A channel's position is an offset in volts, the voltage at the centre line (decided
   with the user in run 45, 2026-12-06: it describes the input, not the screen, and is
   what most SCPI scopes take); samples are `i16` with a scale and offset; the time
   setting is the sample rate and the trigger's place in the record.
   The probe factor, the current display and inversion stay in the core (inversion
   mirrors position, level and edge before they reach the driver, which gives the same
   commands as now).
5. **One `poll` for data.** The driver does arm, wait and fetch, and hands back a
   capture, a chunk of streamed samples or nothing.
6. **Samples are raw values with a scale and offset**: the VDS1022 stays 8 bits at 25
   steps a division, so the timeline's storage holds; wider converters fit later.
7. **Starting is a state machine:** ready, needs firmware (name, hash, where to get it),
   or reconnect (wait for the device again, perhaps under another USB id). The firmware
   cache, the user's consent and downloading are the core's; which images exist is the
   driver's.
8. **Each device gets a store from the core** for its own files (the VDS1022's
   calibration), under the names they have now, so that users' files stay where they
   are.
9. **Demo and sound input are devices**, which removes the parallel paths the capture
   thread has for them.
10. **A registry finds devices:** USB ids go to a driver; a USBTMC device or a network
    address is asked `*IDN?` and a driver claims it. Saved connections are strings such
    as `owon-vds:usb:<serial>` or `scpi:tcp:192.168.1.5:5025`. Plugging in and out
    comes from `nusb` instead of searching every 1.5 s.
11. **Three crates** (`ownoscope-instruments`, `ownoscope-core`, the app) so that the
    compiler keeps the layers apart.

### The instrument interface (draft; as built in run 45: docs/development.md, "The instrument interface")

```rust
pub trait Driver: Sync {                         // one per family, registered statically
    fn name(&self) -> &'static str;              // "owon-vds"
    fn scan(&self, found: &Scan) -> Vec<Candidate>;
    fn open(&self, c: Candidate, env: Env) -> Result<Opening>; // Env: log, device store
}
pub enum Opening { Ready(Box<dyn Scope>), NeedsFirmware(Request, Resume), Reconnect(Match, Duration) }

pub trait Scope: Send {
    fn identity(&self) -> &Identity;              // maker, model, serial, firmware
    fn capabilities(&self) -> &Capabilities;
    fn apply(&mut self, want: &Setup) -> Result<Setup>;
    fn refresh(&mut self) -> Result<Option<Setup>>;
    fn start(&mut self, how: Acquisition) -> Result<()>;  // triggered or streaming
    fn poll(&mut self, wait: Duration) -> Result<Event>;  // Capture | Chunk | Idle
    fn force_trigger(&mut self) -> Result<()>;
    fn stop(&mut self) -> Result<()>;
    fn extras(&mut self) -> Extras<'_>;           // self-calibration, multi port, …
}

pub trait Link: Send { /* bytes: USB bulk, serial, TCP */ }
pub trait MessageLink: Send { /* messages with an end: raw socket, USBTMC, VXI-11 */ }
```

## Where the code is today

- Since run 46 the VDS1022 driver is `owon_vds` in `ownoscope-instruments` and takes
  `configure(&Setup, Acquisition)`; the core's `crates/core/src/setup.rs` (the app's until run 52) turns `Settings` into
  that. Since run 47 `owon_vds::device` puts it behind `Scope` and `Driver`, with
  its quirks (the trigger's place in the 5100 samples, roll lag and junk, the
  unsettled start of a stream, joining streamed blocks); tested against the command
  lists and the recorded blocks.
- Since run 48 the capture thread is a session (`acquisition/session.rs`: finding and
  opening the scope through its driver, firmware, status, calibration through the
  `Calibration` extra) and an engine (`acquisition/engine.rs`, `live.rs`: triggered,
  roll and gapless capture, recording, the software trigger, frames and feeding every
  store), and reaches the VDS1022 only through `Scope`. Since run 49 the demo signal
  and the sound input are devices behind `Scope` too (`demo::scope`, `sound::scope`,
  in the app until the core crate), opened by the session; the engine has one path.
  Since run 50 the registry (`registry.rs`) finds devices through the drivers, the
  session looks again on plug-in events, and the saved source is a connection string.
  Waiting for firmware, the session lets the
  scope go and opens it again once the image is there (the driver's `Resume` is used
  only when the image is at hand).
- Since run 51 the front ends use only the core's API (`acquisition::Core`, in the
  app until run 52): commands in (a `Change` per setting, `Load`, Run/Stop/Single/
  Force, the stores' commands), an event queue per subscriber with a wake-up call,
  stores read through `Store::read`. `Shared` is private to the capture thread's
  module, which takes no `egui::Context`; the core stops a single shot itself
  (docs/development.md, "The core's API").
- Since run 52 the core is the crate `ownoscope-core` (`crates/core`), without egui:
  session, engine, stores, procedures, settings, virtual devices and the signal
  toolkit. The app keeps the window, the SCPI server, MCP, the command line and the
  bench, and names the folder the core keeps calibration and firmware in
  (`data_folder`).
- Since run 53 the instrument layer has `MessageLink` with a byte-stream framing,
  raw sockets, serial lines and their addresses, and a SCPI client
  (docs/development.md, "SCPI instruments"); the generators (test generator, Siglent
  SDG, JDS6600) moved onto them, into `crates/instruments/src/generators/`.
- Since run 57 the window opens an instrument by its address (a host alone is tried
  over HiSLIP, VXI-11 and a raw socket) or from a search of the LAN; the session asks
  an address in a thread of its own; time goes by the rate the scope took, and a
  record shorter than the screen is said on the screen. Phase 6 is done.
- Since run 84 there is one client for instruments that take text, the thin
  `client.rs`; the older SCPI client with its quirks and recovery is gone.
- 5000-sample records and 8-bit samples are assumed in about 50 files. That stays until
  a deeper-record run (BACKLOG.md, "Deep records"). Two channels and the range and timebase lists were, until runs 77 to 79: room for
  four channels is `MAX_CHANNELS`, the scope's own number is `Capabilities::channels`.
- The signal toolkit is already pure.
- Since run 43: the driver talks through `Link`, the capture thread and the driver go
  by a `Clock` (both in `crates/instruments` since run 44, with `usb`), and `tests/data/` holds the command lists,
  real data blocks and recorded sessions the later phases are checked against
  (docs/development.md, "What stays the same").

## Phases

| Phase | Runs | Built | Checked by |
|---|---|---|---|
| 0. Safety net | 43 | bench baseline; command lists recorded through a fake link; a clock the capture thread is given; recorded sessions replayed on a fake clock | tests |
| 1. Workspace | 44 | workspace, `ownoscope-instruments` with USB and `Link` | CI checks, other systems' type checks, packaging dry run |
| 2. Interfaces | 45 | all types, a mock scope, `Setup` ⇄ `Settings`; **stop for the user's review** | tests |
| 3. OWON driver | 46, 47 | driver takes `Setup`, moves into the crate, implements `Scope` | identical command lists, replay tests, bench |
| 4. Engine | 48, 49, 50 | capture thread split into session and engine on the trait; demo and sound as devices; registry | replay tests, bench, window on the scope, screenshots |
| 5. Core API | 51, 52 | commands and events in place of `Shared`; front ends moved; `ownoscope-core` crate without egui | bench, tests, window |
| 6. SCPI backends | 53–57 | SCPI client over a raw socket (LAN) and serial, generators moved onto it; VXI-11, HiSLIP and finding instruments on the LAN; USBTMC; a mock SCPI scope served over the LAN with a reference driver; connecting to a network instrument from the window | own SCPI server and the mock scope, on this computer and from a test machine over a real network; test generator; fakes |
| 7. Generic app | 77–80 | lists and controls from the capabilities (done, run 77); more channels (done, runs 78 and 79); deep records and wider samples | sized when a second scope is at hand |

After run 52 the structure is the one drawn above, with one real device; that is the
place to stop and decide on phase 6.

Phases 0 to 6 were done on the branch `multi`, kept apart so that it could be thrown
away if the work failed: each run on its own branch from `multi`, merged back into it.
The user had `multi` merged into `main` on 2026-12-07, ahead of release 0.6.0. Runs
now start from `main` and are merged into it; `multi` is not used any more.

Every run ends with a working program and a commit. The command lists must stay
identical from run 43 on, and so must what the replay tests on the fake clock get out
of the recorded sessions (they catch the timing faults the command lists cannot show:
a gap, a trigger a sample off, roll mode starting late); the bench is compared case by case with run 43's baseline
after runs 47, 48, 50 and 52.

## Decisions taken with the user (2026-12-06)

1. Crates `ownoscope-instruments` (`crates/instruments`) and `ownoscope-core`
   (`crates/core`), the app at the root: three crates, not the core as a module.
2. Typed interface, drivers in the program.
3. No board for a USBTMC test instrument: USBTMC is tested against fakes only and
   stays "not verified on hardware" in docs/hardware-facts.md until someone tries a real device.
4. The signal generators move onto the new transports in run 53.
5. Run 56, a mock SCPI scope with a reference driver, is built: for tests and
   development only, not offered to users.
6. Calibration and firmware knowledge in the driver, storage and consent in the core;
   sound input a device; fixed lists (until run 77) and two channels until phase 7; roll mode
   unchanged.
7. The core API (phase 5) comes after the engine split.
