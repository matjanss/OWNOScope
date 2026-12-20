# Development

[Manual](README.md) › Development

## Build and check

Install Rust with [rustup](https://rustup.rs), then:

    cargo build --release
    ./target/release/ownoscope

The repository is a Cargo workspace of three crates (see
[ARCHITECTURE.md](../ARCHITECTURE.md)): the instruments in `crates/instruments`
(`ownoscope-instruments`), the core without a window in `crates/core`
(`ownoscope-core`), and the program with its window and other front ends at the root
(`ownoscope`). Plain `cargo build` and `cargo test` take all of them; the release
workflow says `--workspace`.

Before committing:

    cargo fmt --all
    cargo clippy --workspace --all-targets
    cargo test --workspace

`cargo test` includes headless drawing of the whole window. `cargo test -- --ignored`
also checks the firmware downloads (needs internet).

## What stays the same while the program is rebuilt in layers

The rebuild in layers ([ARCHITECTURE.md](../ARCHITECTURE.md)) must not change what the
scope is told or what comes out of what it sends. Three sets of test data in
`tests/data/` hold that down; `cargo test` checks all of them, without a scope.

| Test data | What it holds | Checked by |
| --- | --- | --- |
| `commands.txt` | Every command the driver sends to a made-up scope (`crates/core/src/vds1022/commands.rs`): opening, the flash, the FPGA upload, four base setups with about 300 changes each (each listed as what it changes), streaming, the multi port, captures and both calibrations, with the time on a stepping clock | `cargo test vds1022::commands` |
| `blocks.bin.gz` | A triggered capture, roll mode and two streamed blocks from the real scope, with everything sent over USB on the way (`crates/core/src/vds1022/blocks.rs`) | `cargo test vds1022::blocks` |
| `sessions/*.bin.gz` and `*.txt` | Nine sessions of the capture thread on the real scope: Normal, Single, Auto, pulse trigger, roll mode in Auto and Normal, reading without gaps, a recording; each USB exchange with its time (`crates/core/src/acquisition/sessions.rs`). Played back on a stepping clock, every command must be the recorded one, and the frames, the timeline and the recording's file must come out as the `.txt` says | `cargo test sessions` |

The driver talks to the scope through the `Link` trait
(`crates/instruments/src/link.rs`); tests give it fakes from `link/fake.rs` there (the
crate's `fake` feature, on in the app's tests) that answer from a function, record a real link, or play
a recording back. The capture thread and the driver go by a `Clock`
(`crates/instruments/src/clock.rs`): the system's in the program, `clock::Stepping` in tests, which moves
only when slept on and runs the capture thread as fast as it computes.

When a test fails it writes what came out beside the file, as `….txt.new` (ignored
by git), to compare. A change that is meant writes the files anew:

    OWNOSCOPE_BLESS=1 cargo test -- vds1022::commands sessions

Look at the diff before committing it. New recordings need the scope and the
generator wired as in CLAUDE.md (and `XDG_DATA_HOME` pointing at the firmware; the scope
is opened without the user's calibration, as the flash has it):

    OWNOSCOPE_RECORD=1 cargo test --release record_blocks -- --ignored
    OWNOSCOPE_RECORD=1 cargo test --release record_sessions -- --ignored --test-threads=1

`OWNOSCOPE_SESSION=<name>` records one session. Without `OWNOSCOPE_RECORD` these two do
nothing, so `--ignored` alone changes no test data. The scope's serial number is taken
out of the recorded flash.

## The instrument interface

What the core reaches any scope through, in `crates/instruments` (designed in run 45;
the VDS1022's driver moves behind it in runs 46 and 47, the capture thread in run 48).

Since run 48 the capture thread (`crates/core/src/acquisition.rs`) runs a session and an engine
in turn. The session (`acquisition/session.rs`) has the scope: it looks for it, opens
it through `owon_vds::device` with the user's calibration folder as its device store,
uploads the FPGA image when it is at hand (otherwise lets the scope go and shows that
it needs it), keeps the status and carries out calibration through the `Calibration`
extra. While a scope is open it does nothing, unless capturing fails or a request
needs the whole scope. The engine (`acquisition/engine.rs`, `live.rs`) captures
through `apply`, `start`, `poll`, `force_trigger` and `cancel_force`, and the multi
port extra; it turns the raw samples into values with the settings, as before. The
recorded sessions check that it sends the same commands at the same steps.

| Path | Contents |
| --- | --- |
| `scope.rs` | The `Scope` trait, `Identity`, `Acquisition`, `Event` (`Capture`, `Chunk`, `Samples`), `Error`, the extras `Calibration` and `MultiPort` |
| `scope/setup.rs` | `Setup`: what the scope is set to |
| `scope/capabilities.rs` | `Capabilities`: what it can do |
| `scope/mock.rs` | A mock scope and its driver (feature `fake`) |
| `driver.rs` | `Driver`, `Scan`, `Candidate`, `Opening` (firmware, reconnecting), `Request` (with `verify`), `Env`, the device store |
| `registry.rs` | `Registry`: the drivers, the candidates they claim, opening by driver name, a device coming back; connection strings fitting (`fit`, `named`) |
| `usb.rs` | Listing USB devices, `changes()` (a count moved on by plug-in events; `None` on FreeBSD), bulk links |
| `link.rs` | `Link` (bytes) and `MessageLink` (whole messages, for SCPI from run 53) |
| `crates/core/src/setup.rs` (the core) | `Settings` to `Setup` and back |

### `Setup`: what the input sees

A `Setup` describes the scope's inputs, not the screen and not the probe:

- **Channels:** on, coupling (DC, AC, ground), volts per division at the input, and
  the offset, the voltage at the input that the screen's centre line shows (as most
  SCPI scopes take it). `Channel::divisions` and `Channel::volts` convert. `Channel::steps`
  gives the converter step of a voltage. A value exactly halfway between two steps
  always goes away from zero. Today's code leaves that to float noise, so such a level
  can come out one count away from what `configure` sends now
  (`setup::tests::counts_from_the_setup_are_the_ones_of_today`).
- **Time:** the sample rate, and where the trigger sits in the record (0 at its start,
  1 at its end). The time per division is the program's own.
- **Peak detect**, where the scope has it.
- **Trigger:** the sweep (Auto, Normal, Single) and what it waits for: a condition on
  one channel, an edge on the external input, or one condition for each channel
  (alternate). A condition is the kind (edge, pulse, slope, video, with their values),
  the edge, the level in volts at the input, and the holdoff.

The program keeps the rest: the probe factor, the current display, inversion,
averaging, high resolution, filters and the time per division. Inversion mirrors the
offset, the levels and the edge before they reach the driver, which is what
`configure` has always sent. Averaging a Single capture asks the scope for Normal.

`crates/core/src/setup.rs` turns `Settings` into a `Setup` (`setup`) and takes a `Setup` back
(`take`). `take` writes only what differs from `setup(settings)`, so settings that went
through unchanged stay as they were, to the last bit. The settings can only hold the
VDS1022's lists until phase 7: a rate the timebase list cannot give keeps the nearest
timebase.

### `Capabilities`

There is a base every scope has: channels, volts per division with the offset reach of
each, couplings, sample rates (a divided clock or a list), record length, converter
bits and the edge trigger. Optional groups say what else it has:
- the trigger kinds, each marked as trusted or not, so the core knows when to check
  the samples itself as it does for the VDS1022's edge trigger;
- the video channels, the external input and alternate triggering;
- holdoff and width ranges, and how far a level reaches;
- peak detect, roll mode (below a rate), streaming (up to a rate) and the counter;
- calibration, firmware from a file and the multi port.

`time_per_div` are the timebases offered, and `on_screen` the samples of a capture over the
screen's ten divisions: with the highest rate they give the rate of each timebase.

**How the program goes by them.** `Settings` (core) hold volts and seconds per division as
numbers, not places in a list, and carry `limits`: the capabilities of the scope opened
last (`crates/core/src/limits.rs`; the VDS1022's before any was). The core sets them when a
device is opened (`Shared::on_scope`) and calls `Settings::fit`, which brings every setting
to the nearest the scope has; the same after each change while running. While stopped it
does not: a file's view may show what this scope has not got. The window follows by itself
(`take_limits`), as the core gives no `Event::Settings` for it: that event says that
someone changed the settings, and closes an opened capture. `limits` are not saved and do
not count when settings are compared. A list or a range in the window comes from
`st().limits`; a choice the scope has not got is greyed with `controls::not_here()`, and a
whole feature is left out.

### `Scope`

- `apply(&Setup)` sets the scope as near as it can and returns what it took. Values
  are rounded to the scope's lists; what it has not got gives `Error::Unsupported`, and
  nothing of that setup is taken.
- `refresh()` returns the setup when it was changed on the scope itself.
- `start(Acquisition)` begins capturing: `Triggered`, `Roll` or `Stream`.
- `poll(wait)` arms, waits and fetches for at most `wait`. It returns one of:
  - a `Capture`: every channel's samples, where the trigger is in samples, which
    channels triggered (`None` where the scope was not asked), and the counted
    frequencies;
  - a `Chunk`: samples of roll mode or a stream, with `end`, the number of samples
    counted since `start` up to its last one. Roll chunks may hold samples of the one
    before again; a chunk that begins after the last one's end leaves a gap;
  - `Idle`.
- `force_trigger()`, `cancel_force()` (a force whose capture has not come yet is
  forgotten: the user stopped or chose Auto; added in run 48) and `stop()`.
- The external trigger is no channel's: a capture it made says every channel
  triggered.
- Samples are raw `i16` with `volts = raw × volts_per_step + volts_at_zero`. The
  VDS1022's 8 bits fit, and so do wider converters later.
- Extras are methods that return `None` where a scope has not got them:
  `calibration()` (zero, gain from a known voltage, back to the factory's values,
  whether the scope's own values are in use) and
  `multi_port()` (trigger pulse or a level out).

### Finding and starting a device

- A `Driver` is one family of scopes. It is shown what a search found (`Scan`: USB
  devices, and instruments reached by messages that answered `*IDN?`) and claims
  `Candidate`s, each with a connection string such as
  `owon-vds:usb` or `mock:0`. A candidate is `unique` when its string names that one
  device. Every VDS1022 gives "VDS1022" as its USB serial number, so its candidates are
  `owon-vds:usb`, and the serial number (from its flash) is known once it is open:
  `registry::named` gives `owon-vds:usb:<serial>`.
- The registry (`registry.rs`) goes through the drivers. A saved connection string fits
  a candidate when they are the same, when the saved one is shorter (`owon-vds` is any
  VDS1022), or when the candidate is not `unique` and the rest is a serial number that
  is checked once open (`Fit::Serial`). An address (`scpi:tcp:host:5025`, a VISA name;
  `registry::address`) is the connection string of the instrument there, in whichever
  form it was typed: nothing can be found at an address without asking, so the search
  asks the one wanted for `*IDN?` (`registry::identify`, `devices::search`) and the
  drivers claim it by its answer (`Scan::scpi`). One that does not answer, or that no
  driver claims (`Registry::unclaimed`), is the session's error, asked again every
  1.5 s. In the core, `crates/core/src/devices.rs` opens through it
  with the firmware and the device store, for the session and `--probe`.
- The session looks again when `usb::changes()` moves on (plug-in events from `nusb`),
  every 10 s in case one was missed, and every 1.5 s while a device is there that did
  not open (busy, firmware, an error) or where the system gives no events (FreeBSD).
- `open(candidate, env)` gives an `Opening`:
  - `Ready(scope)`;
  - `NeedsFirmware(request, resume)`: the file, its size, SHA-256 and where it is
    published. The core gets consent, fetches and checks the file, and calls `resume`
    with its bytes;
  - `Reconnect(match, time)`: the device comes back, perhaps under another USB id, and
    is opened again.
- `Env` holds the log, the clock and a `DeviceStore`: files the core keeps for the
  device under names the driver chooses (plain names, no folders).
  - `FolderStore` keeps them in a folder. For the VDS1022 that is the folder the
    calibration files are in now, with their names, so users' files stay where they
    are.
  - `MemoryStore` is for tests.
- Errors are `Gone`, `Busy`, `Timeout`, `Unsupported` or `Failed`. Text errors from the
  links become `Failed`.

### The mock scope

`scope::mock::MockDriver` opens a two-channel scope with its own lists: 2 mV to
10 V/div, 1-2-5 rates up to 1 GS/s, an offset reach of ±1 V or ±10 V, 1000-sample records,
DC and AC only, edge and (untrusted) pulse triggers, an external input, roll mode below
10 kS/s and streaming up to 100 kS/s. It captures sines on the `Env`'s clock with the
edge at the trigger, takes Normal, Auto, Single and Force as a scope does, and can
need firmware first (`FIRMWARE`). Its `Panel` changes the setting as a hand on the
scope would, for `refresh`, and shows the multi port.

### The mock SCPI scope and its reference driver

Since run 56 the same scope can be reached over the network, for development only
(ARCHITECTURE.md, decision 5):

- `mock_scpi/server.rs` (feature `fake`) puts the mock scope behind a SCPI command set
  and serves it over a raw socket and VXI-11 (`vxi11::server`). Its commands are listed
  at the top of the file: long and short forms, several in one message with `;` (a
  header without its colon is taken below the one before, as SCPI says), answers joined
  likewise, an error queue (-113, -221 for what the scope has not got, -224, -230),
  `:SINGle` and a capture held until it is read (`:TRIGger:STATus?` says `STOP`), each
  channel's `:WAVeform:PREamble?` and `:DATA?` as a block of signed bytes. What it is
  sent is rounded by the mock scope itself, whole, so it rounds as `scope::mock` does.
  `MockScpiScope::panel` changes it as a hand on the front panel would;
  `Options::delay` and `rate` make it slow.
- `cargo build --release --features mock` gives `--mock-scpi-scope` (`src/mock_scope.rs`):
  `--port` (5025), `--portmap` (111, a free port without root), `--delay <ms>`,
  `--rate <bytes/s>`, `--allow-network` (else this computer only). Lines typed into it
  are carried out as on its front panel (`:CHAN2:SCAL 1`). Without the feature the
  option says how to build it; release packages do not have it.
- `mock_scpi.rs` is its driver (`mock-scpi`, in the standard registry, claiming only an
  instrument whose `*IDN?` is `OWNO,Mock SCPI scope`), written as one for a real SCPI
  scope would be: capabilities from a table for the model; a setup checked against them
  before anything is sent, then sent in one message, the error queue read and the
  settings read back in one message; a capture is a `:SINGle`, `:TRIGger:STATus?` until
  `STOP`, then each channel's preamble and block (one capture, its number checked);
  changes made on the scope are found by reading the settings again once a second. No
  roll mode, no streaming.
- `--mock-scpi-scope --sds1104xe [--port n] [--allow-network] [--model SDS1202X-E]` serves the fake SDS1104X-E
  (or another model of the series, two channels for a name ending in 2)
  instead (see below); typing `hang` makes it stop answering, `on` switches it off and on.
- VXI-11 addresses may name the port mapper's port: `scpi:vxi11:host:1111:inst0`
  (written only where it is not 111).

### The SDS1104X-E and its sisters

The driver takes the four SDS1000X-E models of `MODELS` (0.6.7, 2026-12-15), with the channels
from the name; a two-channel one is asked nothing about C3 and C4. Only the SDS1104X-E was
surveyed: for the other three it rests on the programming guide giving them the same commands.

The first driver written from a recording (run 81). What the scope does is in
[tools/survey/FINDINGS.md](../tools/survey/FINDINGS.md), with a table of every command the
driver sends, the guide's page and what was recorded; where they disagree, the recording
counts. Comments in the driver name the section they rest on.

- `client.rs` ("SCPI instruments") sends nothing again and opens nothing again by itself.
  The driver decides both.
- Only differences are sent, `*OPC?` follows each, and what the scope made of them is read
  back. Channels go before the memory depth, as the depths there are depend on them.
- `INR?` is read in one place (`new_capture`): reading it clears the mark of a new capture.
- One answer lost: a new connection, then the settings are read again and compared. A second
  one within a minute, or silence on the new connection, ends with `scope::STOPPED` in the
  message; the session keeps that on the screen until the scope answers.
- `sds1104xe::PAUSE` lies between two fetches, whichever channel they are for
  (`Command::FetchPause`, `Capabilities::fetch_pause`).
- Records are `sds1104xe::RECORDS` (7K or 70K, run 84): `Command::RecordLength` makes the
  engine call `Scope::set_record` and take the capabilities again, which sends the depth.
  70K with both channels of a pair on is `MSIZ 70K`; with one, `MSIZ 140K` and every other
  point.
- `Capabilities::own_probe`: the probe factor is sent to the scope and taken from it
  (`Scope::probes`). Other drivers never see it.
- `sds1104xe/fake.rs` answers as the recording did, with its rounding, delays and silences,
  and fails on request (`Trouble`). A message the survey never saw is noted in `unknown`, and
  the tests insist on there being none. It is no evidence for anything the survey did not see.

### The VDS1022 behind `Scope`

`owon_vds::device` (run 47): `OwonVdsDriver` claims USB 5345:1234 as
`owon-vds:usb[:<serial>]`; `open_link` drains, reads the flash, takes the zero and
gain files from the device store (`calibration-<serial>.json`,
`gain-calibration-<serial>.json`, the names the program has always used) and asks for
the FPGA image by name, size, SHA-256 and URL when it is not loaded. `OwonVds`:

- `apply` rounds to the ranges and the 100 MHz clock's dividers; a setup taken while
  capturing is sent with the next `poll` or `start`, so that changing the setup and
  the acquisition together sends it once, as `configure` did.
- `poll` looks once and does not wait. Triggered: the same questions as the capture
  thread asks (ready, forced, which channel only for external, alternate and video);
  a capture holds all 5100 samples, the trigger at 50 + `trigger_at` × 5000. Roll: the
  trace since `start` without the junk and the lag. Stream: joined blocks, without the
  unsettled start; its count begins after it.
- Calibration (zero, gain, forget) writes to the device store; afterwards the scope
  is stopped until `start`. The multi port's use goes with the next setup, a level at
  once when it changes.

Checked by `vds1022::commands` (every setting sends through `Scope` what `configure`
sends; calibration through the extra) and `vds1022::blocks` (the recorded blocks of
the real scope through `Scope`), and by the crate's own tests on a made-up scope. On
the scope, with the generator wired up: `OWNOSCOPE_LIVE=1 cargo test --release
scope_interface_on_the_scope -- --ignored`.

### The demo signal and the sound input as devices

(Run 102b: the sound input records through `cpal` — `sound::Recorder`, any device and
rate, `sound::inputs`/`rates` for the lists — with `Command::SoundInput(sound::Choice)`
naming it; the recording programs below are the fallback. `SoundScope` takes its rate
from the input: `sample_rates` is that one rate, the timebase that fills the screen with
exactly it is in `time_per_div`, and `Acquisition::Stream` hands out every sample at
that rate and refuses another. `Streaming::up_to` of the open scope, not `MOST_RATE`,
is what the recording and the audio tests go by.)

Since run 49 the session opens them as it opens the scope (`SourcePref` Demo and Sound,
or Auto without a scope), and the engine captures from them through `Scope` like any
other; it has no path of its own for them. Both live in the app, not in the
instrument crate (they go to the core crate with it):

- `demo::scope::DemoScope`: the demo's signals as a VDS1022 that is not there would
  read them: 8 bits, 25 steps a division, the offset, AC and ground in front of the
  converter, the VDS1022's capabilities with no trigger trusted. Records are
  `2 × 5000 + 64` samples, the trigger's place `5000 × (0.5 + trigger_at)`: the signal
  begins at a random place, and the edge the program finds can lie up to half a period
  from it. Captures come at most every 25 ms (or the record's length, up to 2 s), by
  the session's clock; roll and stream count samples by it, so a test on a stepping
  clock gets the same samples every time. The scene comes through the shared
  `demo_scene`. The signal is at the scope's input: the probe setting acts as on the
  scope (with ×10 the 3.3 V square shows as 33 V).
- `sound::scope::SoundScope`: the recorder (or any `sound::scope::Input`) resampled
  to the rate set, 16 bits at 1/32768 V a step, the demo's record length, edge only,
  no streaming (so neither scrollback without gaps nor recording to a file); captures
  at most every 30 ms. A recorder that stops makes `poll` fail with `Gone`: the
  session lets it go and tries again after 1.5 s.

The engine turns samples into values with each `Samples`' own scale (and then the
probe, the current display and the inversion), so a device need not have the
VDS1022's steps.

### Changed from the draft in ARCHITECTURE.md

- The extras are two methods (`calibration`, `multi_port`) instead of one `extras()`,
  so each can borrow the scope on its own.
- `Capture` carries the trigger's place and the triggered channels. Checking the
  samples stays in the core, guided by `Triggering::trusted`.

## SCPI instruments

Since run 53 the instrument layer reaches message-based instruments through
`MessageLink` (`crates/instruments/src/link.rs`): `send` and `receive` whole messages,
`clear`, `reconnect`. Failures are a `Fault`: `Timeout`, `Lost` (closed, reset,
unplugged: `reconnect` may help) or `Failed`.

- `link::stream::StreamLink` makes messages of a byte stream: a line feed ends one (a
  CR before it is dropped, unless it is a block's last byte: fixed in run 56), except inside an IEEE 488.2 block (`#<n><length>`), whose
  bytes are counted. `#0` blocks end at the line feed. It waits by its `Clock`, so
  tests run on a `Stepping` one. What it sends ends with `end` (`\n`; the JDS6600
  wants `\r\n`).
- `transport::Address` reads what a user types (`host`, `host:port`, `[::1]:5025`,
  `/dev/ttyUSB0:9600`, `COM3`, `/dev/usbtmc0`) and connection strings
  (`scpi:tcp:host:port`, `scpi:serial:path:baud`), and opens it. A lost connection is
  opened anew from the address; reads wait 20 ms at a time. A socket whose
  question was not answered is closed with a reset, which a Rigol needs to take another.
  `rank` says which of an instrument's addresses is the best.
- `client::Client` is what drivers talk through: `send`, `ask`, `ask_bytes`,
  `ask_block` (`#<n><length>`, `#0`), `ask_line` (the first answer, empty or not) and
  `identify` (`*IDN?` as an `Identity`), with `number` for a value and its unit. It does
  nothing on its own: on a timeout or a lost connection it closes, so that a late answer
  cannot be taken for the next one's, and nothing more goes out until `reconnect`, which
  opens the address again and clears the device. A driver that wants more asks for it:
  `again_if_lost` (open again where closed or lost, and try once more: what was sent may
  arrive twice; a timeout is not tried again) and `errors` (`SYST:ERR?` until it is
  empty, at most 32). What one instrument needs beyond this is in its own file; what a
  vendor's instruments share goes in a file of their drivers, not in the client.
- The generators (`generators/`) are on it: the test generator and the JDS6600 on
  `StreamLink` over a serial line, the Siglent on `Client`. `generators::Source` is what
  the sweep and the card set (`stimulus::Stimulus` in the core): a `Signal` (shape,
  frequency, level, offset, …). What a source has not got is said by `stimulus::Kind`
  in the core.

Since run 54 there are two more message transports, both written here from their
specifications (no crate held up: ARCHITECTURE.md):

- `vxi11` (VXI-11): `vxi11/rpc.rs` is ONC RPC (XDR, record marking, calls over TCP and
  UDP, the port mapper's GETPORT and its broadcast); `Vxi11Link` asks the port mapper
  (port 111) for the core channel, creates a link to the device (`inst0`), writes in
  pieces the instrument takes with END on the last, reads until END, and has device
  clear and the status byte. The abort channel and service requests are not used.
  Device error 15 is a `Fault::Timeout`, an invalid link `Lost` (opening the address
  again makes a new one).
- `hislip` (HiSLIP 1.0, port 4880): `HislipLink` opens the synchronous channel
  (`Initialize` with the device, `hislip0`) and the asynchronous one
  (`AsyncInitialize`, the maximum message size); messages go as `Data`/`DataEnd` with
  ids from 0xFFFFFF00 up by two and the "RMT delivered" bit; device clear is the
  four-step exchange over both channels; the status byte is asked on the asynchronous
  channel. Encrypted connections (2.0) are not offered.

Both put a line feed after each message (the standard's end of a program message) and
take one off an answer outside a block (`link::stream::without_line_end`).
`vxi11::server` and `hislip::server` (tests and feature `fake`) are small instruments on
this computer that answer through a closure; the VXI-11 one has its port mapper on
ports of its own (`Vxi11Link::open_at`), as 111 needs root.

`transport::Address` also reads `scpi:vxi11:host[:portmap][:device]`,
`scpi:hislip:host[:port][:device]`, `scpi:usbtmc:vendor:product[:serial][@interface]`
and VISA resource names (`TCPIP…::INSTR`, `…::SOCKET`, `ASRL…::INSTR`,
`USB…::vendor::product::serial[::interface]::INSTR`; `GPIB…` is refused).

Since run 55, `usbtmc` (USBTMC 1.0 with USB488, written here from the class
specification: the crates found were old or on another USB library, ARCHITECTURE.md)
is the third. `UsbtmcLink` works on a `usbtmc::Bus` (bulk out and in, interrupt in, the
class requests, clearing a halt): `usb::tmc::TmcBus` on `nusb`, or libusb on FreeBSD,
claims the interface of class 0xFE subclass 3 (detaching Linux's `usbtmc` driver) and
`usb::tmc::list` finds them for `--list-devices`. Each message goes out with a 12-byte
header and a tag (1 to 255), split at 64 KiB with EOM on the last; an answer is asked
for with `REQUEST_DEV_DEP_MSG_IN` (up to 1 MiB) and read until its length is reached,
asking again until EOM. Answers with an old tag and empty transfers are passed over. A
read that times out is aborted (`INITIATE_ABORT_BULK_IN`, the rest read away,
`CHECK_ABORT_BULK_IN_STATUS`), a write likewise; a stall clears the endpoint's halt.
`clear` is `INITIATE_CLEAR`, `CHECK_CLEAR_STATUS` until done, then the OUT endpoint's
halt cleared. The status byte is USB488's `READ_STATUS_BYTE` (tags 2 to 127), from the
interrupt endpoint where the instrument has one. `MessageLink::status_byte` gives it for
VXI-11, HiSLIP and USB488 alike (no driver asks for it yet).
`usbtmc::fake::FakeTmc` (tests and feature `fake`) is the device side: answers cut into
several, held answers, stalls, an old answer, unplugging. There is no USBTMC device here:
it is tested against that fake only (CLAUDE.md, "Not yet verified").

`lan.rs` finds instruments on the LAN (`--list-devices --network`): mDNS through the
`mdns-sd` crate, the VXI-11 broadcast to every IPv4 interface's broadcast address
(`if-addrs`) and 255.255.255.255, then each host's LXI identification page (plain
HTTP/1.0 read here, the XML read by element name) and `*IDN?` for hosts that gave no
name. `lan::gather` takes what was seen, so tests feed it without multicast; the mDNS
test is ignored (`cargo test -p ownoscope-instruments -- --ignored lan`), as test
machines may have no multicast.

`link/log.rs` is the traffic log (`--scpi-log`, or the switch in Settings): every link
`Address::open` gives passes through it.

`--scpi-query` tries the client against an instrument, or against our own server
(`--scpi`, add `--allow-network` to reach it from another computer). From a test
machine (CLAUDE.md, "Package test machines"), the computer is `10.0.2.2`; to reach a
server in the machine, forward a port through its monitor socket
(`hostfwd_add tcp:127.0.0.1:5026-:5025`). For VXI-11 forward the port mapper and the
core channel's port under its own number (`ss -tlnp` in the machine), as the port
mapper names it: `hostfwd_add tcp:127.0.0.1:1111-:111`,
`hostfwd_add tcp:127.0.0.1:40813-:40813`, then `scpi:vxi11:127.0.0.1:1111:inst0`.

`tools/lanscope/` has `scope-info.sh` and `scope-info.ps1`, initial scripts that a user
with a scope we do not have runs to gather what a driver needs into a text file: the LAN
search, `*IDN?` over each transport, and the answers to queries of the larger makers'
command sets. They need only release 0.6.2 and the system's tools; see
[their README](../tools/lanscope/README.md). Their third round (version 3) was run
against a pretend SDS1104X-E and SDS2504X Plus, both scripts sending the same (PowerShell
7 on Linux, not Windows' 5.1).

## The core's API

Since run 51 the front ends (the window, the SCPI server, MCP, the headless commands,
`--capture` and the bench) reach the capture thread only through
`acquisition::Core` (`crates/core/src/acquisition/api.rs`), in the crate
`ownoscope-core` since run 52. The state behind it (`Shared`) is private to
`crates/core/src/acquisition`.

- **Commands in** (`Core::send(Command)`). Settings go one at a time: `Change` has a
  variant for every field of `Settings` except `running` (`Change::Channel(c,
  ChannelChange::Range(i))`, `Change::Trigger(TriggerChange::Level(v))`, …).
  `Command::Change` takes them as given. `Command::Checked` passes them through
  `Settings::sanitize`, and if that moves anything the sender is told too. SCPI uses
  `Checked`. `Command::Load(Settings)` takes a whole setup as given (auto set's and the
  self-test's steps, `*RST`, the bench). Run, Stop, Single and Force are commands of
  their own. The stores have commands too: the timeline, the logger, charge counting,
  the mask test, the software trigger, corrections, scrollback, calibration,
  recording, firmware, reconnect and quit.
- **Events out**: `Core::subscribe(wake)` gives a `Subscription`, a queue of the
  subscriber's own. `wake` is called on the core's thread after each event is queued:
  the window's asks egui to draw (after 200 ms for `Looked`; not at all for log lines).
  The events are `Frame`, `Looked`, `Status`, `Settings` (changed by someone else: take
  them over), `SingleDone` (the core has stopped by itself), `MaskHalted`,
  `Calibration`, `Record`, `Devices` and `Log`. An event that only says something
  changed replaces one of its kind still queued; log lines pile up to 1000.
- **Who sends**: a `Subscription`'s `core()` sends as that subscriber, and its own
  settings changes are not told back to it. `Core::another()` is a hold for another
  front end, such as the window's SCPI server: what that hold changes is told to the
  window.
- **Stores to read**: `Core::timeline()`, `recent()`, `logger()`, `charge()`, `mask()`,
  `soft_trigger()` and `log_lines()` are `Store`s. Anyone can call `read()` on them
  (a lock guard that only reads: keep it short). Only the core can call `lock()`, and
  tests can, to set up a state that no command makes: the app's tests through the
  core's `testing` feature, which only the app's dev-dependency turns on (it also
  opens `testutil` and the I2C test bus). Simple values come as copies:
  `settings()`, `latest()`, `status()`, `calibration()`, `record()`, `waiting()`, …
- **The window** keeps its own copy of the settings for its widgets. At the end of each
  frame `api::diff` turns what changed since the last push into commands, with Run or
  Stop last (tested to cover every field). On `Event::Settings` it takes over the
  core's settings and closes an opened capture, auto set and the self-test. On
  `SingleDone` it only shows that it has stopped.
- The capture thread takes no `egui::Context`. A single shot is stopped by the core on
  the capture that ends it, whether or not a front end is looking.

## Editor

Open the folder in VS Code or VSCodium and install the
recommended extensions (rust-analyzer, CodeLLDB, Even Better TOML).

Ctrl/Cmd+Shift+B builds; Terminal → Run Task offers Run, Test, Lint and "Check scope
over USB"; F5 starts the debugger.

## Trying things on hardware

| Command | Use |
| --- | --- |
| `ownoscope --list-devices` | The devices the registry finds, with their connection strings |
| `ownoscope --probe [connection]` | Open a scope through the registry and its driver, load its firmware, take one capture through `Scope` and print it with the USB conversation (`demo` for the demo signal) |
| `ownoscope --trigger-check` | Test the trigger at every timebase, with a signal on CH1 |
| `ownoscope --bench` | The [bench tests](advanced/test-generator.md#bench-tests) with the signal generator |
| `ownoscope --screenshot shots/now.png` | A picture of the window (`shots/` is ignored by git); `OWNOSCOPE_LIVE=1` uses the real scope, `OWNOSCOPE_SOURCE=<address>` with it another source (an address, `scpi:lan:host`), `OWNOSCOPE_SHOT_FRAMES=900` waits longer than 120 frames (a slow instrument) |

`OWNOSCOPE_VIEWS=fft,spectrogram,trend` opens views at the start (`breakdown` opens the
jitter window on that tab).
`OWNOSCOPE_DIALOG=firmware` shows the firmware dialog in a screenshot, as a scope of
board generation 5 asks for it.

See [the command line](advanced/command-line.md) for the rest. Bench tests and what is
still to be tried by hand are in [TESTPLAN.md](../TESTPLAN.md); planned work is in
[TODO.md](../TODO.md).

## Source layout

| Path | Contents |
| --- | --- |
| `crates/instruments/src/owon_vds.rs`, `owon_vds/` | The VDS1022 driver: USB protocol, calibration procedures, the FPGA images known, upload, data frames, joining streamed blocks |
| `crates/core/src/vds1022.rs`, `crates/core/src/vds1022/` | The driver as the program sees it; tests of its commands and recorded sessions |
| `crates/instruments/` | The crate `ownoscope-instruments`, the layer the program reaches instruments through (ARCHITECTURE.md) |
| `crates/core/` | The crate `ownoscope-core`, the program without a window (no egui): everything under `crates/core/src/` below; the app names its modules at its root, so the app's code says `crate::settings` |
| `crates/core/src/data_folder.rs` | The user's data folder (calibration, firmware), named by the front end at the start |
| `crates/instruments/src/link.rs`, `link/fake.rs` | The `Link` trait the driver talks through; fakes, recorder and replay for tests (feature `fake`) |
| `crates/instruments/src/usb.rs` | The USB transfers: `nusb`, or the system's libusb on FreeBSD |
| `crates/instruments/src/clock.rs` | The clock the capture thread and the driver go by |
| `crates/instruments/src/scope.rs`, `scope/`, `driver.rs` | The instrument interface (`Scope`, `Setup`, `Capabilities`, `Driver`) and the mock scope; see "The instrument interface" |
| `crates/instruments/src/mock_scpi.rs`, `mock_scpi/server.rs`, `src/mock_scope.rs` | The reference SCPI scope driver; the mock SCPI scope it reaches (feature `fake`; `--mock-scpi-scope` with the app's `mock` feature) |
| `crates/instruments/src/client.rs` | The thin client new SCPI scope drivers use: messages and blocks over one connection, opened again only when told to |
| `crates/instruments/src/sds1104xe.rs`, `sds1104xe/fake.rs` | The Siglent SDS1104X-E: its driver, and the fake scope made from the recordings (feature `fake`); see "The SDS1104X-E" |
| `crates/core/src/setup.rs` | The settings as a `Setup` and back; the driver set up from them |
| `crates/core/src/acquisition.rs` | Capture thread: the session, then the engine, each step; software trigger |
| `crates/core/src/acquisition/api.rs` | The core's API: commands, events, stores to read (see "The core's API") |
| `crates/core/src/acquisition/session.rs`, `engine.rs` | Having a device (finding the scope, opening it or the demo or the sound input, firmware, status, calibration); capturing from whichever is open |
| `crates/core/src/settings.rs` | Scope settings |
| `crates/core/src/analysis.rs`, `crates/core/src/measure.rs` | Everything derived from one capture: readings, delay, statistics |
| `crates/core/src/processing.rs` | Filters, averaging, high resolution |
| `crates/core/src/autoset.rs`, `crates/core/src/autorange.rs` | Auto set; ranges and level that follow the signal |
| `crates/core/src/softtrig.rs` | Triggers made in software |
| `crates/core/src/spectrum.rs`, `crates/core/src/spectrogram.rs` | FFT, held spectra, quality, channel power, zoom FFT; spectrogram |
| `crates/core/src/surface.rs` | The spectrogram in three dimensions: camera, drawing order, triangles |
| `crates/core/src/bode.rs`, `crates/core/src/sweep.rs` | Frequency response and the stepped sweep |
| `crates/instruments/src/link/stream.rs`, `transport.rs` | Messages over a byte stream (a line feed ends them; blocks are counted); raw sockets, serial lines, device files and their addresses |
| `crates/instruments/src/client.rs` | What drivers of instruments that take text talk through (see "SCPI instruments") |
| `crates/instruments/src/usbtmc.rs`, `usbtmc/fake.rs`, `crates/instruments/src/usb/tmc.rs` | USBTMC: the protocol, a fake instrument, the interface on the bus |
| `crates/instruments/src/generators.rs`, `generators/` | The test generator on its serial port, the Siglent SDG and the JDS6600 |
| `crates/core/src/stimulus.rs`, `stimulus/sound.rs` | The sources a sweep and the card set: the generators, and the sound output (`cpal`; `cargo test the_null -- --ignored` plays into ALSA's null device) |
| `src/scpi_query.rs` | `--scpi-query` |
| `crates/core/src/counter.rs`, `crates/core/src/correction.rs` | Frequency counter; probe and cable correction |
| `crates/core/src/eye.rs`, `crates/core/src/jitter.rs`, `crates/core/src/power.rs` | Eye diagram, jitter, power |
| `crates/core/src/decode.rs`, `crates/core/src/decode/` | Logic levels and the protocol decoders |
| `crates/core/src/search.rs`, `crates/core/src/timeline_search.rs`, `crates/core/src/mask.rs`, `crates/core/src/logger.rs` | Search (one capture; the whole timeline), mask test, logger |
| `crates/core/src/stream.rs` | Recording every sample: the file |
| `crates/core/src/timeline.rs`, `crates/core/src/acquisition/live.rs`, `crates/core/src/recent.rs` | The scrollback: what was seen with the captures marked on it, reading without gaps for it, and a short queue of new captures |
| `crates/core/src/formula.rs` | Math expressions |
| `crates/core/src/persistence.rs`, `crates/core/src/phosphor.rs` | Persistence; the light of the XY phosphor screen and the digital phosphor |
| `crates/core/src/export.rs`, `crates/core/src/convert.rs`, `crates/core/src/report.rs`, `crates/core/src/picture.rs` | Capture files, export, test report, SVG drawing |
| `crates/core/src/vendor.rs`, `crates/core/src/signal_files.rs`, `crates/core/src/sound.rs`, `crates/core/src/sound/scope.rs`, `crates/core/src/edit.rs` | OWON's files, WAV and `.oszi`, sound input (and its device), editing |
| `crates/core/src/calibration.rs`, `crates/core/src/selftest.rs`, `crates/core/src/probecomp.rs` | Where the self-calibration is kept, self-test, probe compensation |
| `src/scpi.rs`, `src/server.rs`, `src/mcp.rs` | Remote control and MCP |
| `src/capture.rs`, `src/headless.rs` | `--capture` and checks without the window |
| `crates/core/src/firmware.rs` | Download and storage of the firmware a driver asks for (`Request`), under its name |
| `crates/core/src/devices.rs` | The registry of the program, opening a scope with its firmware and store |
| `src/updates.rs` | The number of the latest release on GitHub |
| `src/output.rs` | `println!` that outlives a closed pipe |
| `src/awake.rs` | Holding off sleep |
| `crates/core/src/beep.rs` | Sounds |
| `crates/core/src/demo.rs`, `crates/core/src/demo/scope.rs` | Demo signal, and the device that reads it |
| `src/lang.rs` | Translations |
| `src/app/` | The window |
| `src/app/outputs.rs`, `generator_card.rs` | The sources the window drives (one device, one user), and the signal generator card |
| `src/bench/` | Bench tests |
| `tools/siggen/` | Test generator firmware ([its README](../tools/siggen/README.md)) |

OWON's FPGA images are never committed to the repository. The layout of OWON's files in
`crates/core/src/vendor.rs` was learnt from Oszi Waveform Analyzer, which is under the GPL: no code
or samples from it belong here.

## Graphics acceleration

Looked into on 2026-12-04, for FreeBSD and ARM Linux. In short: nothing has to be left
out there, as long as what we add is computed on the processor and drawn with egui's
own shapes and textures.

**How the window is drawn.** eframe's `wgpu` renderer, with the backends it picks by
default: Vulkan and OpenGL. OpenGL needs 3.3, or OpenGL ES 3.0. Of the adapters found,
a real GPU comes before a software one, and a software one is used when it is all there
is (`force_fallback_adapter` is not set).

| System | Hardware drawing | Without it |
| --- | --- | --- |
| Raspberry Pi 4 and 5 | V3D: Vulkan 1.2 (`v3dv`, in `mesa-vulkan-drivers`) and OpenGL ES 3.1 | lavapipe or llvmpipe |
| Raspberry Pi 3 and older | **None for us**: VC4 stops at OpenGL 2.1 / ES 2.0 and has no Vulkan | lavapipe (`mesa-vulkan-drivers`) |
| FreeBSD with `drm-kmod` | Intel, AMD through `mesa-dri` | `mesa-dri` brings llvmpipe, and lavapipe on x86-64 |
| FreeBSD without it, virtual machines | None | the same; the window ran so on Xvfb in the test machine |

Tried on an x86-64 Linux computer by taking drivers away (nothing was tried on a Pi):

| Environment | What it stands for | Result |
| --- | --- | --- |
| `VK_DRIVER_FILES=…/lvp_icd.json WGPU_BACKEND=vulkan` | software Vulkan | window drawn |
| `WGPU_BACKEND=gl LIBGL_ALWAYS_SOFTWARE=1` | software OpenGL | window drawn |
| `MESA_GL_VERSION_OVERRIDE=2.1 MESA_GLES_VERSION_OVERRIDE=2.0` and only `lvp_icd.json` | a Pi 3 with Mesa's Vulkan drivers | window drawn, by lavapipe |
| The same with `VK_DRIVER_FILES=/nonexistent` | a Pi 3 without them | **the program does not start** (`CreateSurfaceError`) |

So the fallback without acceleration is there already, and it rests on Mesa's software
drivers: the `.deb` recommends `mesa-vulkan-drivers`, the `.rpm` requires it, the
FreeBSD package depends on `mesa-dri`. The `.tar.gz` on an old Pi without them would
not start. eframe's `glow` renderer (OpenGL 2.0 is enough, so a Pi 3's own GPU would do)
could stand in there; it is not built in, and would be worth it only once someone has
such a Pi.

**Noticing it at run time.** `wgpu_render_state().adapter.get_info().device_type` is
`DeviceType::Cpu` for lavapipe and for llvmpipe (the OpenGL backend tells by the name).
From outside: `vulkaninfo --summary`, `glxinfo -B`, and the libraries the process has
loaded.

**What follows for new drawing.** Persistence, the XY phosphor screen and the digital
phosphor are counted on the processor and shown as one texture, so they work on every
renderer and need no shaders. The 3D spectrogram (`crates/core/src/surface.rs`) projects on the
processor into an `egui::Mesh`, drawn from back to front without a depth buffer, which
keeps that too: no code per system, nothing left out, and software drawing only costs
speed.

## Drawing load

Measured on 2026-12-04 to see what drawing the scope screen with shaders of our own
would add: release build, x86-64 laptop (12 threads, Radeon Vega), window 1360 × 820,
real scope at 34 captures a second, two channels, 200 µs/div. Processor load is of one
thread's worth; "frame" is what eframe reports per frame, tessellation included.

| Screen | Frame | Load, GPU | Load, software (lavapipe) |
| --- | --- | --- | --- |
| Lines | 1.8 ms | 8 % | 270 % |
| Dots | 2.3 ms | 11 % | 272 % |
| Persistence, last 10 (drawn as 20 lines) | 12 ms | 44 % | 270 %, **17 frames a second** |
| Persistence, graded, infinite | 4.4 ms | 18 % | 286 % |
| Digital phosphor | 6.5 ms | 25 % | 288 % |
| Digital phosphor, 5 ms/div, repainting at 35 a second | 7.4 ms | 29 % | 304 % |

Software OpenGL (llvmpipe) gave about the same as lavapipe, 300 to 450 %. The capture
rate was the same in every case, GPU or not: the scope and the USB link set it.

**Conclusion: not worth it for the plain traces.** Building their shapes takes 0.1 ms
and the whole window under 2 ms a frame; shaders could save a part of that, a few per
cent of one thread, and would bring code that has to work on every system above. Without
a GPU the cost is filling the window's pixels, which shaders would not lessen. The one
dear case, "Last 10 captures" without colour, is dear because 20 smoothed lines are
tessellated every frame; counting them into the persistence picture, as the other
choices do, would bring it to about the load of those, with no GPU code. That was done
the same day (run 35): in a headless frame (drawing and tessellation, demo signal) it
went from 9.7 ms to 2.6 ms, against 2.3 ms with persistence off. Not measured again on
the scope with the window.

To measure this, the window has to stay in sight: a covered one is not painted and
reads as almost no load.

**3D spectrogram** (2026-12-04, same computer, demo signal, 400 rows, the window in
sight; the whole program, one thread's worth):

| Spectrogram window | GPU | Software (lavapipe) |
| --- | --- | --- |
| Closed | 12 % | 330 % |
| Flat | 22 % | 390 % |
| 3D, surface | 25 % | 362 % |
| 3D, mesh | 28 % | 274 % |
| 3D, lines | 23 % | 397 % |

Without a GPU the figures swing with the frame rate the program reaches, so they only
say that nothing stands out. Working out the triangles of a full picture takes 5 ms
(surface, 176 000 triangles), 13 ms (mesh, 269 000) or 2 ms (lines), at most ten times
a second while nobody is turning it.

## Translations

The interface is in English, German and French. Every text the window shows goes through
`tr` (or `fill(tr("… {} …"), …)`) and needs a line in each file in `assets/lang/`.

Another language is a text file there with pairs of lines (the English text, then the
translation) and an entry in `src/lang.rs`. `cargo test translations` names the texts
that are missing.

## The manual

The manual is in `docs/`, with [its index](README.md). When a function changes, change
its page too, and the table of
[what has been tested](about.md#what-has-been-tested).

The pictures in `docs/images/` are made by `tools/docshots.py` on the real scope, with
the [test generator](advanced/test-generator.md) wired up: it sets the generator, opens
the window with a setup and some views, and crops the picture. `tools/docshots.py bode`
makes one; without names it makes all. Close every other program that uses the scope
first, and let the screen stay on (a picture takes a few seconds). With `--screenshot`
the views open inside the window, so that they are in the picture. Add a picture by
adding a `shot(...)` line, then refer to it from the page.

## Releases

Pushing a version tag (`v0.4.0`, matching the version in `Cargo.toml`) tests and builds
on macOS, Linux (x86-64 and ARM), Windows and FreeBSD and attaches the packages to that
release on GitHub. A failing FreeBSD build does not hold back the others.
`gh workflow run release -f tag=v0.3.2` does the same for a tag that already exists.
`gh workflow run release --ref <branch>`, without a tag, only builds and packages the
branch: nothing is published, and the packages are kept with the run
(`gh run download <run>`). Nothing else starts a cross-platform build.

`packaging/install.sh` is the one-line install script. `package.sh linux-x86_64` writes
`dist/install.sh`, with the version filled in, which is attached to the release. To try it,
put the packages and a `SHA256SUMS` of them in one folder, serve it, and set
`OWNOSCOPE_DOWNLOAD` to its address:
`curl -fsSL <address>/install.sh | OWNOSCOPE_DOWNLOAD=<address> sh`. `OWNOSCOPE_DOWNLOAD` can also be a
folder on this computer (an address starting with `/`), and `OWNOSCOPE_ROOT=<command>` names what runs
the installing as root. The program embeds this script (`updates::install_script`) and runs it for
"Update now" on Linux and FreeBSD, so a change to it changes the in-program update too.

`packaging/package.sh <platform>` makes the package of the system it runs on from the
release build, into `dist/`; the release workflow uses it for every system.

`packaging/native.sh <platform>` makes the native packages beside it: `.deb` and `.rpm`
on Linux (`cargo install cargo-deb cargo-generate-rpm`; the workflow pins their
versions), `.pkg` on FreeBSD. What they install is laid out by `packaging/stage.sh`;
what they depend on is listed by hand, in `Cargo.toml` and in `native.sh`, because the
window loads its libraries while it runs: a new library has to be added there. Packages
built on a new distribution need its glibc, so release ones come from the oldest
runners.
