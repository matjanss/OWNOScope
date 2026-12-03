# Development

[Manual](README.md) › Development

## Build and check

Install Rust with [rustup](https://rustup.rs), then:

    cargo build --release
    ./target/release/ownoscope

Before committing:

    cargo fmt
    cargo clippy --all-targets
    cargo test

`cargo test` includes headless drawing of the whole window. `cargo test -- --ignored`
also checks the firmware downloads (needs internet).

## Editor

Open the folder in VS Code or VSCodium and install the
recommended extensions (rust-analyzer, CodeLLDB, Even Better TOML).

Ctrl/Cmd+Shift+B builds; Terminal → Run Task offers Run, Test, Lint and "Check scope
over USB"; F5 starts the debugger.

## Trying things on hardware

| Command | Use |
| --- | --- |
| `ownoscope --probe` | Open the scope, load its FPGA, grab one capture and print the USB conversation |
| `ownoscope --trigger-check` | Test the trigger at every timebase, with a signal on CH1 |
| `ownoscope --bench` | The [bench tests](advanced/test-generator.md#bench-tests) with the signal generator |
| `ownoscope --screenshot shots/now.png` | A picture of the window (`shots/` is ignored by git); `OWNOSCOPE_LIVE=1` uses the real scope |

`OWNOSCOPE_VIEWS=fft,spectrogram,trend` opens views at the start.

See [the command line](advanced/command-line.md) for the rest. Bench tests and what is
still to be tried by hand are in [TESTPLAN.md](../TESTPLAN.md); planned work is in
[TODO.md](../TODO.md).

## Source layout

| Path | Contents |
| --- | --- |
| `src/vds1022.rs` | USB protocol, calibration, FPGA upload, data frames |
| `src/usb.rs` | The USB transfers: `nusb`, or the system's libusb on FreeBSD |
| `src/acquisition.rs` | Capture thread, software trigger, demo and scope switching |
| `src/settings.rs` | Scope settings |
| `src/analysis.rs`, `src/measure.rs` | Everything derived from one capture: readings, delay, statistics |
| `src/processing.rs` | Filters, averaging, high resolution |
| `src/autoset.rs`, `src/autorange.rs` | Auto set; ranges and level that follow the signal |
| `src/softtrig.rs` | Triggers made in software |
| `src/spectrum.rs`, `src/spectrogram.rs` | FFT, held spectra, quality, channel power, zoom FFT; spectrogram |
| `src/bode.rs`, `src/sweep.rs` | Frequency response and the stepped sweep |
| `src/generator.rs`, `src/stimulus.rs` | The test generator on its serial port; the sources a sweep can set |
| `src/counter.rs`, `src/correction.rs` | Frequency counter; probe and cable correction |
| `src/eye.rs`, `src/jitter.rs`, `src/power.rs` | Eye diagram, jitter, power |
| `src/decode.rs`, `src/decode/` | Logic levels and the protocol decoders |
| `src/history.rs`, `src/search.rs`, `src/mask.rs`, `src/logger.rs` | Capture history, search, mask test, logger |
| `src/stream.rs` | Recording every sample |
| `src/formula.rs` | Math expressions |
| `src/persistence.rs`, `src/phosphor.rs` | Persistence and the phosphor screen |
| `src/export.rs`, `src/convert.rs`, `src/report.rs`, `src/picture.rs` | Capture files, export, test report, SVG drawing |
| `src/vendor.rs`, `src/signal_files.rs`, `src/sound.rs`, `src/edit.rs` | OWON's files, WAV and `.oszi`, sound input, editing |
| `src/calibration.rs`, `src/selftest.rs`, `src/probecomp.rs` | Self-calibration, self-test, probe compensation |
| `src/scpi.rs`, `src/server.rs`, `src/mcp.rs` | Remote control and MCP |
| `src/capture.rs`, `src/headless.rs` | `--capture` and checks without the window |
| `src/firmware.rs` | Download, check and storage of the FPGA images |
| `src/updates.rs` | The number of the latest release on GitHub |
| `src/output.rs` | `println!` that outlives a closed pipe |
| `src/awake.rs`, `src/beep.rs` | Holding off sleep; sounds |
| `src/demo.rs` | Demo signal |
| `src/lang.rs` | Translations |
| `src/app/` | The window |
| `src/bench/` | Bench tests |
| `tools/siggen/` | Test generator firmware ([its README](../tools/siggen/README.md)) |

OWON's FPGA images are never committed to the repository. The layout of OWON's files in
`src/vendor.rs` was learnt from Oszi Waveform Analyzer, which is under the GPL: no code
or samples from it belong here.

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
`curl -fsSL <address>/install.sh | OWNOSCOPE_DOWNLOAD=<address> sh`.

`packaging/package.sh <platform>` makes the package of the system it runs on from the
release build, into `dist/`; the release workflow uses it for every system.

`packaging/native.sh <platform>` makes the native packages beside it: `.deb` and `.rpm`
on Linux (`cargo install cargo-deb cargo-generate-rpm`; the workflow pins their
versions), `.pkg` on FreeBSD. What they install is laid out by `packaging/stage.sh`;
what they depend on is listed by hand, in `Cargo.toml` and in `native.sh`, because the
window loads its libraries while it runs: a new library has to be added there. Packages
built on a new distribution need its glibc, so release ones come from the oldest
runners.
