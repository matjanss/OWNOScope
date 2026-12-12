# OWNO Scope test plan

Two kinds of tests: those run without anyone at the bench (results recorded here),
and those that need you, the scope and some signals (section "Your tests").

## How to run the automated checks

    cargo fmt --check
    cargo clippy --all-targets
    cargo test
    cargo test -- --ignored          # firmware downloads, needs internet
    ./target/release/ownoscope --probe
    (cd tools/siggen && pio test -e native && pio run)   # signal generator
    OWNOSCOPE_LIVE=1 ./target/release/ownoscope --screenshot shots/live.png

## Automated checks

| Date | Check | Result |
| --- | --- | --- |
| 2026-12-12 | Runs 78 and 79, four channels: `cargo test --workspace`, clippy, fmt (new: a mock scope of four inputs through the capture thread, files of two channels read, the OWNO block of four, panes of four, auto set and self test by the scope's channels; recorded commands and sessions unchanged); a picture of the window with `OWNOSCOPE_DEMO_CHANNELS=4`; on the VDS1022 `--probe`, `--selftest`, `--autoset` (bench not run) | Pass on the mock and the demo; nothing on real four-channel scopes |
| 2026-12-12 | Run 77, lists and controls from the scope: `cargo test --workspace`, clippy, fmt (new: the window, auto set and captures on the mock SCPI scope; greyed and hidden controls clicked; auto range off on a slow mock; old saved settings read; recorded commands and sessions unchanged); a picture of the window on the mock; on the scope with the generator `--bench` 175 of 178 in 866 s: the three "delay at" cases asked for 300 µs/div, which the bench no longer rounded; corrected, they pass (3 of 3), as do auto set and auto ranging run again. "scpi over tcp" read CH2 at 4.0 Vpp in one run of its own (marginal, as before) | Pass on the VDS1022 and the mock (nothing about real scopes of other makes) |
| 2026-12-11 | Run 75, the Siglent drivers from two owners' logs: `cargo test --workspace`, clippy, fmt (the logs' samples scaled; a simulated SDS1000X-E that multiplies the level, stops at a second arming and gives empty blocks); `--probe --scpi-log` and the window against a pretend SDS1104X-E on a TCP socket (17 captures, each forced, about 1.2/s); `scope-info.sh --signal` and `scope-info.ps1 -Signal` against it and a pretend SDS2504X Plus: the same commands sent, settings put back (PowerShell 7.5.1 on Linux, not Windows' 5.1). No scope plugged in | Pass (nothing about real scopes) |
| 2026-12-11 | Run 74, Siglent's new command set: `cargo test --workspace`, clippy, fmt (the description's scaling against the real one in an SDS2504X Plus's report); `--probe --scpi-log` and the window against a pretend SDS2504X Plus on a TCP socket (square read right through a 10× probe, 1.1 s a capture with the 50 ms spacing); picture of the log question. No scope plugged in | Pass (nothing about real scopes) |
| 2026-12-11 | Run 73 on the VDS1022: `--probe`, and `--bench trigger` (30 cases) | Passed |
| 2026-12-11 | Run 73: command sets against fake scopes; `--probe` against a pretend Rigol and Hameg on a TCP socket, with `--scpi-log` | Passed (tells that the program agrees with the guides as read, nothing about real scopes) |
| 2026-12-11 | Run 72, movable text: `cargo test --workspace`, clippy, fmt (new: a moved box stays in its graph and is put back; with the demo signal, a box dragged off a cursor without moving it, a double click back, a cursor dragged in the zoom window); pictures of the Appearance settings and the zoom popup, and one on the scope (inputs idle; no bench run: capture is untouched) | Pass |
| 2026-12-11 | Run 71, an icon rail of your own: `cargo test --workspace`, clippy, fmt (new: ids and icons of the shortcuts unique, the rail put together in the settings with clicks and a drag, the rail in a layout file, the pointer readout's switch); pictures of the tab, the screen popup and the main window with the demo signal. No scope plugged in | Pass |
| 2026-12-10 | Run 68, every setting in one place: `cargo test --workspace`, clippy, fmt (new: layout, setup and preference lists, layout files and both resets, the scrollback popup from the strip and the Tools menu, popup widths with Bode and scrollback, one place per setting); pictures of the scrollback, spectrogram and Bode popups with the demo signal. Not on the scope: another window held it | Pass |
| 2026-12-10 | Run 68 on the scope with the generator, after the user closed their window: `--bench` 178 of 178 in 854 s; all manual pictures retaken (`tools/docshots.py`); live pictures of Bode's sweep popup, the roll mode notice with its "Scrollback settings", the XY view with its own look and the spectrogram on CH2. Found and fixed: a screenshot's `--setup` file no longer opened views or set looks | Pass |
| 2026-12-09 | Identify (`crates/core/src/identify.rs`, `src/app/identify_window.rs`): `cargo test --workspace`, clippy, fmt; simulated signals of every kind it names, a missing pulse not read as a UART, random edges named no protocol, two clocks not read as SPI, the demo signal in a screenshot; on the scope with the generator: CH1 1 kHz square named a clock (50 %), CH2 sine named a sine at 892 Hz (the scope itself reads 890 Hz; found and fixed: a sine of a period and a half was called noise) | Pass |
| 2026-12-09 | Identify, second part: 1-Wire (reset, presence, ROM command), CAN FD with a faster data rate (and classic frames not called FD), pulse-width triggers for a narrow and a missing pulse, applying a pulse trigger in the window; `cargo test --workspace`, clippy, fmt. On simulated lines only | Pass |
| 2026-12-09 | Identify, tried by the user on the scope with the generator: sine and square (clock), a CAN frame (DE AD BE EF read), SPI mode 3 (read right, 510 kHz for the 500 kHz sent: the generator's timing). The idle input read "noise": now "No signal" beside a signal (automated test; cases: a clean small sine stays a sine, the switch off, probes ×1 and ×10) | Pass |
| 2026-12-10 | GND coupling showed the signal (user report). On the scope with the generator (offset waves on both channels): coupling codes 2 and 3 read as AC. The driver now puts a grounded channel at 0 V in triggered, roll and gapless capture, without a frequency count; `cargo test --workspace`, clippy, fmt; `--bench couplings` and "dc levels" | Pass |
| 2026-11-29 | `cargo test`: 54 tests (measurements, trigger, auto set on simulated signals, filter, FFT, UART, CSV, setups, drawing every view without a display) | Pass |
| 2026-11-29 | `cargo test -- --ignored`: all five firmware images download and match their SHA-256 | Pass |
| 2026-12-07 | Run 57: connecting to network instruments from the window: `cargo test --workspace`, clippy (also `--features mock`), fmt; the new session, devices, registry and transport tests also unoptimised on two cores. The mock by host alone (`scpi:lan:`) here and over the Ubuntu test machine's network both ways (`--probe` and the window); a slow one (400 ms per answer) shown as "slow: 2.4 s per capture"; a host that does not answer, an unknown name and a refused port each said in one sentence; the capture thread not waiting for the answer (test). The mock's 1 kHz reads 1.000 kHz (was 1.25 kHz); the VDS1022 on the window unchanged (full screen, 36 fps), command lists and recorded sessions unchanged; `--bench` 164 of 164 in 573 s | Pass |
| 2026-12-07 | Run 56: the mock SCPI scope and its reference driver: `cargo test --workspace`, clippy (also `--features mock`), fmt; the new tests also unoptimised on two cores. End to end through the registry over a raw socket and VXI-11 on this computer: rounding the same as the in-program mock scope, captures with the edge at the trigger, Normal waiting until forced, Single, a channel off, a change on the front panel read back within a second, a slow instrument (20 ms, 20 kB/s, 256-byte VXI-11 pieces), a dropped VXI-11 link, another make left unclaimed, an address where nothing answers; the capture thread opening it from a `scpi:tcp:` source. Over the test machine's network (Ubuntu 26.04): the mock in the machine (port mapper on 111, 20 ms answers) reached from this computer by `--probe` and the window over both transports; the mock here reached from the machine by `--probe` over both. Found and fixed: a block whose last byte is a carriage return (sample step 13) lost it on the raw socket and VXI-11 | Pass |
| 2026-12-06 | Run 54: `cargo test --workspace` (577), clippy, fmt; the instrument tests 20 times over and unoptimised on two cores; the mDNS test (ignored by default) on this computer | Pass |
| 2026-12-08 | Run 62, the rest: `cargo test --workspace`, clippy, fmt. A 10 MB block through the stream link in under 50 reads with no spare room; `--probe` of the mock SCPI scope over TCP. "% seen" in the pill on the scope with the strip hidden: 6.9 % at 200 µs/div, 34 captures a second, as the strip says | Pass |
| 2026-12-08 | Run 63, period only where the gaps between rising edges agree: `cargo test --workspace`, clippy, fmt. Bench on the scope 165 of 167: the new "no period of serial data" read the tail of a message (two edges), fixed with a holdoff, then 3 of 3 alone; "auto ranging" ("quiet inputs" not at the finest range) failed, then passed 2 of 3 alone | Pass; "auto ranging" is flaky |
| 2026-12-08 | Run 64, analysis and filters of long records: `cargo test --workspace`, clippy, fmt; the new loops compared with the old ones in tests. Bench on the scope 166 of 167: "auto ranging" ("quiet inputs") failed, and then in all of 8 runs alone; `main`, built without run 64, failed it the same way in 3 of 4 (ranges [7, 7] or [0, 2]). Old and new `levels::find`, which auto ranging calls, gave the same on 200,000 made-up records | Pass; "auto ranging" fails with or without this run |
| 2026-12-08 | Run 65, auto ranging: `cargo test --workspace`, clippy, fmt. On the scope the eight "auto ranging" cases 20 times in a row (160 of 160), then the whole bench 174 of 174 in 789 s. Details under "Run 65: the results" | Pass |
| 2026-11-29 | `cargo clippy --all-targets`, `cargo fmt --check` | Clean |
| 2026-11-29 | Demo CH1 rise time, 400 ns sample spacing, Average 16 | Bug confirmed: 649 ns against 320 ns without. After the fix: 336 ns |
| 2026-11-29 | `cargo test`: 56 tests, including rise time and trigger position with averaging | Pass |
| 2026-12-03 | Run 28: `cargo test` (404), clippy, fmt. Build-only release run on the branch: all five systems built, nothing published. ARM package: aarch64, glibc 2.35; macOS app has its `.icns`; all seven icon sizes are in the Windows `.exe` | Pass |
| 2026-12-03 | Run 28: FreeBSD package in the virtual machine: `--autoset --demo` works, `install-desktop-entry.sh` installs the entry and both icons | Pass |
| 2026-12-03 | Run 29, locally built: `.deb` on a bare Ubuntu 26.04 virtual machine: `apt install` pulls the libraries, `--autoset --demo` and a window on Xvfb work, `desktop-file-validate` passes, removing leaves nothing | Pass |
| 2026-12-03 | Run 29: the same `.deb` with the scope passed through: an ordinary user got "permission denied" before; installing opened up the plugged-in scope and `--probe` captured | Pass |
| 2026-12-03 | Run 29: `.rpm` on Fedora 44: the same checks as the `.deb` (not with the scope); removing at first left empty manual folders, fixed | Pass |
| 2026-12-03 | Run 29: `.pkg` in the FreeBSD 15.1 machine: `pkg install ./…` fetches missing libraries (`pkg add` does not), `--autoset --demo` and a window on Xvfb work, removing leaves nothing. Without any font the font thread panicked: `dejavu` added to the dependencies | Pass |
| 2026-12-03 | Run 29: `cargo test` (404), clippy, fmt; the installed manual's 199 relative links resolve | Pass |
| 2026-12-03 | Run 29: build-only release run (47082272251): all five systems built, nothing published. `.deb`, `.rpm` and `.pkg` came out; the Linux ones are amd64 and arm64 / aarch64 and need glibc 2.35 or newer; the ARM program is aarch64; the FreeBSD catalogue gave all eleven dependencies | Pass |
| 2026-12-03 | Run 29, the CI's x86-64 `.deb` (Ubuntu 26.04) and `.rpm` (Fedora 44), scope passed through: installing works, `--autoset --demo`, a window on Xvfb, `desktop-file-validate`, an ordinary user's `--probe` captures; removing leaves only that user's own data folder | Pass |
| 2026-12-03 | Run 29, the CI's `.pkg` in the FreeBSD 15.1 machine: `--autoset --demo` and a window on Xvfb work; after `service devd restart` and plugging the scope in again an ordinary user's `--probe` captures; `pkg delete` removes it | Pass |
| 2026-12-03 | Run 28: Linux windows give the app id `OWNOScope` (Wayland and X11 class), as in the desktop entry; the X11 window carries a 256×256 icon | Pass |
| 2026-12-01 | Run 8: `cargo test` (333 tests), `cargo clippy --all-targets`, `--bench` on the scope (140 of 140) | Pass |
| 2026-12-01 | Run 12: `cargo test` (342), `--bench k-line` 2 of 2, `--bench uart` all | Pass |
| 2026-12-01 | Run 14: `cargo test` (356), `--bench` cases infrared, magnetic stripe, smartcard, CAN FD, USB low speed (3 times each) and the classic CAN cases | Pass |
| 2026-12-01 | Run 15: `cargo test` (369), `arecord` null device (`cargo test arecord -- --ignored`), screenshots of the phosphor view with a WAV file and of the sound source | Pass |
| 2026-12-01 | Full `--bench` after run 15: 145 of 147. "can extended" (known to be shaky) and "auto ranging" (once: a change to settings that fitted). Alone, of the runs that opened the scope, "can extended" passed 9 of 11 and "auto ranging" 8 of 8; 5 of 24 starts in quick succession ended in "device disconnected" | Known cases |
| 2026-12-01 | Run 13: `cargo test` (337 tests: every text has a German and a French entry, the window draws in each language), screenshots in both | Pass |
| 2026-12-03 | Run 30, install script (files of build-only run 47082272251, `install.sh` filled in by hand, served from this computer), Ubuntu 26.04 virtual machine with the scope: as an ordinary user install, `--probe`, again, uninstall, `--tar` and its update while the program runs, `.tar.gz` to `.deb`, desktop file valid; refusals (wrong checksum, missing file, no terminal for the password) install nothing; password typed at `sudo`'s prompt through the pipe; `shellcheck` notes only the two quoted root scripts (meant) | Pass |
| 2026-12-03 | Run 30, Fedora 44: install with the scope (`--probe`), again, uninstall, `--tar`, `.tar.gz` to `.rpm`. `dnf -y` at first removed 166 libraries with the program; now only the program goes | Pass |
| 2026-12-03 | Run 30, FreeBSD 15.1: as an ordinary user with `doas` and `fetch`, and as root with base tools only: install, again, update to a stand-in 0.4.1, `--tar`, `.tar.gz` to `.pkg`, uninstall; after plugging the scope in an ordinary user's `--probe` captures | Pass |
| 2026-12-03 | Run 30: with stand-in `uname` and `getconf`: ARM picks the `aarch64` files; 32-bit, old glibc, other processors, FreeBSD 14 and macOS are refused; a script cut off in its last line runs nothing. `cargo test` (404), clippy, fmt. | Pass |
| 2026-12-03 | Run 30: build-only release run on the branch (47096708619): all five systems built, nothing published; the `linux-x86_64` files hold `install.sh`, the same as `packaging/install.sh` with the version filled in. Attaching it to a release is first seen at 0.5.0 | Pass |
| 2026-12-03 | Run 31: documentation only. All relative links and anchors in the manual and the top-level pages resolve; `cargo test` (404), clippy, fmt | Pass |
| 2026-12-03 | Command line fixes: `--version`, `-V`, refused arguments; `--autoset`, `--autoset --demo` and `--probe` (scope) piped into `head` end with status 0. `cargo test` (404 and 3 on the built program), clippy, fmt | Pass |
| 2026-12-03 | Before release 0.5.0: `--bench` 151 of 152; "scpi over tcp" failed once (CH2 Vpp 4.0 V for 3.3 V), then passed five times in a row alone. Build-only release run on `main` (47102181136) and the tag's run (47105922391): all five systems built | Pass |
| 2026-12-03 | Release 0.5.0, the README's one-liner against GitHub, Ubuntu 26.04 and Fedora 44 virtual machines with the scope: install, `ownoscope --version`, again, `--probe`, uninstall. On Ubuntu the kept image's old package list first gave 404s; the script stopped and said to run `sudo apt update`, after which it passed | Pass |
| 2026-12-03 | New-version notice: a build numbered 0.4.0, changed only to keep checking in screenshot mode, asked GitHub and showed "OWNO Scope 0.5.0 is available" | Pass |
| 2026-12-04 | Run 32: `cargo test` (407), clippy, fmt | Pass |
| 2026-12-04 | Run 32, real scope, two squares 1 kHz and 1.003 kHz (CH2 filtered): digital phosphor in all three colours and on a light screen: drifting paths faint, steady levels bright, 34 captures a second kept; the settings popup in a screenshot | Pass |
| 2026-12-04 | Run 32: software drawing forced on x86-64 (lavapipe, llvmpipe, GL held to 2.1): the window draws; without Vulkan drivers and OpenGL 3.3 it does not start. Load figures in `docs/development.md` | Noted |
| 2026-12-04 | Run 36: `cargo test` (431 and 3 on the built program), clippy, fmt: the timeline, reading without gaps on the demo signal, the window looking back | Pass |
| 2026-12-04 | Run 36, scope and generator: bench case "scrollback" (every period of a square on the timeline at 5, 20, 200 ms/div, 1 s/div with and without peak detect; trigger at 0; Normal mode with and without a trigger), "gapless recording" | Pass |
| 2026-12-04 | Run 36: all of `--bench` with the scrollback switched on for the bench by a temporary change: 152 of 153; "roll" found samples from before the settings at the start of a new trace. Fixed (the first 40 ms and 8 samples are left out); the roll cases passed again | Pass |
| 2026-12-04 | Run 36, window on the scope at 5 ms/div with FFT, spectrogram and trend open: no samples lost; a fetch brought at most 1783 of the 3560 samples it may. The hardware frequency counter reads right while streaming (8 Hz, 1 kHz) | Pass |
| 2026-12-04 | Run 33: `cargo test` (410 and 3 on the built program), clippy, fmt; popups clicked through in the tests, none wider than meant in any language | Pass |
| 2026-12-04 | Run 33: each popup in screenshots at 1360×820 and 900×560 (demo); the manual's pictures retaken on the real scope with the generator | Pass |
| 2026-12-04 | Runs 37 and 38: full `--bench` on the scope: 159 of 161 in 555 s. "ps2" failed on the test's own expected text (the bytes read were right); corrected, then passed 3 of 3 alone. "scpi over tcp" read CH2 Vpp 3.92 V for 3.3 V once (limit 3.9), then passed 5 of 5 alone | Pass; "scpi over tcp" marginal |
| 2026-12-05 | Scope's against program's trigger on single pulses (temporary bench case, not kept): Normal mode, 5 ms/div (0.2 to 300 µs, 12 pulses each) and 50 ms/div (1 to 300 µs, 6 each), peak detect off and on, edge and pulse-width. With peak detect all caught by both; without it, below a sample only the scope's pulse-width trigger caught all | Measured |
| 2026-12-06 | Run 43: `cargo test` (484), clippy, fmt; `cargo check --features libusb`. The driver through the `Link` trait: `--probe` captures, bench cases roll, scrollback (5 cases), gapless recording pass with the capture thread on the clock. Command lists (`tests/data/commands.txt`, 10 083 lines), data blocks and nine recorded sessions written from the scope and played back; a roll lag one sample longer changed the output of the three sessions that use it | Pass |
| 2026-12-06 | Run 53: SCPI client, raw socket and serial line; generators in the instrument layer. `cargo test --workspace` (69 instruments + 355 core + 131 app + 3; 19 new: block-aware framing, the client's blocks, `*IDN?`, `*OPC?`, error queue, reconnecting, late answers, pauses; addresses; a socket dropped and opened again; the generators on fake links), clippy (also Windows, macOS, FreeBSD), fmt. `--scpi-query` against `--scpi --demo`: here, from an Ubuntu 26.04 test machine to this computer, and from here to a server in the test machine (identity, a 20000-byte block, a setting written and read back, the error queue). The test generator on the new serial link: `--siggen`, the sweep's source (ignored test) and full `--bench` 164 of 164 in 584 s | Pass |
| 2026-12-06 | Run 52: the core crate. `cargo test --workspace` (361 core + 131 app + 3 + 50, as many as before the move; also unoptimised on two cores), clippy (also for Windows, macOS and FreeBSD), fmt; `cargo tree` shows no egui under `ownoscope-core`. The command lists and the nine recorded sessions blessed anew with no difference. On the scope: `--list-devices`, `--probe` (the self-calibration kept on this computer found through the folder the app names), the window (34 captures/s). Full `--bench` 164 of 164 in 586 s | Pass |
| 2026-12-06 | Run 51: the core's API. `cargo test --workspace` (492 + 3 + 50; also unoptimised on two cores), clippy (also for Windows), fmt. New tests: every setting a change of its own, the window's diff turning one setup into the other (both ways), events to everyone but the sender, `Core::another`, a checked change the core moved told to its sender, the log queue's limit; the recorded sessions play back with the same commands and frames (the single shot's summary now ends with its flag set: blessed). On the scope: the window (34 captures/s), `--autoset --demo`, `--probe`. Full `--bench` 164 of 164 in 578 s | Pass |
| 2026-12-06 | Run 50: finding devices. `cargo test --workspace` (487 + 3 + 50; also unoptimised on two cores), clippy (also with `libusb`), fmt. New tests: the registry with a fake driver (claiming, opening by driver name, a device coming back under another id), connection strings fitting, the old saved source values, `Request::verify`, the firmware file names. On the scope: `--list-devices`, `--probe`, `--probe demo`, `--probe` with another serial refused, `--autoset`, the window opening the scope pinned by its serial, the firmware dialog in a picture. Full `--bench` 163 of 164 in 580 s; "probe corners" failed once (two edges too close together in one capture), alone 8 of 10 passed, the build before run 50 4 of 4 | Pass; "probe corners" marginal |
| 2026-12-06 | Run 49: the demo signal and the sound input as devices behind `Scope`: `cargo test --workspace` (485 + 3 + 47; also unoptimised on two cores), the command lists and the nine recorded sessions unchanged with samples turned into values by their own scale. New tests: the demo device (records, pace, stream, roll, AC/ground/offset), the sound device on a fake input (waiting for a full record, roll, a stopped recorder), the demo opened by the session, recorded to a file, the sound input captured, refused for recording and let go of when it stops. Screenshots of the demo (triggered, roll, 5 ms/div gapless, spectrogram scene) compared with before: the same. `--autoset --demo` as before. On the scope: full `--bench` 164 of 164 in 583 s, every case as in the run 43 baseline | Pass |
| 2026-12-06 | Run 48: the capture thread as a session and an engine on `Scope`: `cargo test --workspace` (476 + 3 + 47), the command lists and eight of the nine sessions unchanged; the "recording" session recorded anew and blessed (the stream's unsettled start left out, decided in run 47; the screen fills with recorded samples only). New tests on the mock scope (Auto, Normal, Single, force, roll, calibration refused, a failing scope let go of) and a force taken back after Stop. On the scope: `--autoset` locked at 50 Hz; full `--bench` 164 of 164 in 581 s, every case passing as in the run 43 baseline; the window live at 34 captures a second, 1 kHz square triggered at the trigger point | Pass |
| 2026-12-06 | Run 43: full `--bench` before the layered rebuild: 164 of 164 in 594 s; every case's line is kept below as the baseline | Pass |
| 2026-12-06 | Run 44: Cargo workspace, `usb`, `Link`, its fakes and the clock in `crates/instruments`: `cargo test --workspace` (480 + 7), command lists and the nine sessions unchanged; clippy with `-D warnings` for Linux (nusb and `--features libusb`), Windows, macOS and FreeBSD; `--probe` captures on the scope; `packaging/package.sh` and `native.sh linux-x86_64`: tarball, .deb and .rpm with the program and the udev rule, the .deb's files the same as 0.4.0's but for new manual pictures | Pass |
| 2026-12-06 | Run 47: the VDS1022 behind `Scope` (`owon_vds::device`): `cargo test --workspace` (471 + 3 + 46), the nine sessions and the command lists unchanged; every case of the command lists sends the same through `Scope`; the recorded blocks played back through `Scope`; on the scope with the generator (`the_scope_interface_on_the_scope`, three times): Normal capture with the edge at the trigger's place, forced capture, roll mode at 500 S/s (a 7 Hz square: 1 kHz aliases to a level there), 0.5 s streamed at 100 kS/s without a gap and with every 1 kHz rise. Full `--bench`: 164 of 164 in 582 s, every case passing as in the run 43 baseline (the capture thread itself is not on `Scope` yet: run 48) | Pass |
| 2026-12-06 | Run 46: the VDS1022 driver takes `configure(&Setup, Acquisition)` and is `owon_vds` in `ownoscope-instruments`: `cargo test --workspace` (468 + 3 + 36), the nine sessions unchanged; command lists unchanged but for two deliberate changes (blessed: a level exactly halfway between two steps rounds away from zero; self-calibration keeps the multi port's mode); clippy with `-D warnings` for Linux (nusb and `--features libusb`), Windows (after boxing `Port::Usb`), macOS and FreeBSD; `--probe` and `--autoset` on the scope with the generator. Bench not run (planned after run 47) | Pass |
| 2026-12-05 | Release 0.5.1: `cargo test` unoptimised on two cores, `cargo test sigrok -- --ignored`. Two tests depended on the first drawing being quick (the scrollback one here, the roll mode one only on the Windows runner, build-only run 47537401121); fixed, build-only run 47539083021 and the tag's run 47540654857 built all five systems. `--bench`, the one-liner and the packages were not tried for this release | Pass |
| 2026-12-07 | Release 0.6.0: `cargo test` unoptimised on two cores found a capture kept after "Keep: Nothing" (it came between the clearing and the core being told); fixed in the core (the switch and the adding both under the timeline's lock) and the window (told before clearing), then the slow and normal runs passed. `cargo test sigrok -- --ignored`; clippy for Windows, macOS and FreeBSD with a stand-in compiler. `--bench` was not run for this release | Pass |
| 2026-12-09 | Jitter breakdown: `cargo test` (known tone, duty error, pattern and noise on simulated 100 MS/s captures) and `cargo test breakdown -- --ignored`: no part claimed in 600 clock and 450 data signals without any (periods, edge speeds, noise, 8 to 500 captures); slow wander gave a false tone in at most 2 of 60 | Pass |
| 2026-12-09 | Jitter breakdown on the scope, `--bench jitter`: hardware square 0.54 ns RMS, nothing claimed; put in: tone 160 ns at 40 kHz read 156 ns, duty 200 ns read 213 ns, random 60 ns read 58 and 66 ns in two runs, late edges 150 ns read 144 ns | Pass |

| 2026-11-29 | `cargo test`: 65 tests, including force trigger, inverted channel range, math readings and noise, negative duty, keyboard shortcuts | Pass |
| 2026-11-29 | `cargo test`: 70 tests, including conversion to amps, math units, a capture following a new sensitivity, amps in CSV, window with a current channel | Pass |
| 2026-11-29 | Probe output (5 V) on CH1 shown as current at 100 V/A: top 50.4 mA, Vpp 51.2 mA, triggered at 25 mA, 1.000 kHz (screenshot) | Pass |
| 2026-11-29 | `cargo test`: 78 tests, including crest and power factor, frequency list on tones and square waves, linear spectrum with cursors in the window | Pass |
| 2026-11-29 | Probe output (5 V, 1 kHz) on CH1, 2 ms/div: crest factor 1.457 (peak 5.04 V / RMS 3.46 V) | Pass |
| 2026-11-29 | Same, Hamming window: peak 999.9 Hz, 6.6 dBV (an ideal 5 V square wave: 7.0 dBV); the frequency list holds the odd harmonics 1, 3, 5 ... 17 kHz with falling levels (screenshot) | Pass |
| 2026-11-29 | `cargo test`: 82 tests, including settings and overload kept in capture files, old files fitted to the screen, an opened capture replacing the live signal until Run | Pass |
| 2026-11-29 | `cargo test`: 84 tests, including reading a trace between samples and the pointer's levels and cursor distances | Pass |
| 2026-11-29 | Pointer readout on an opened file, pointer position fixed for the picture: time, levels and signal values agree with the traces (screenshot) | Pass |
| 2026-11-29 | `cargo test`: 86 tests, including area zoom, moving and going back with simulated mouse input, cursors and trigger level still dragging, old zoom factors | Pass |
| 2026-11-29 | Probe output on CH1 captured from the scope, saved and read back (temporary test), Average 1 and 16 and an overloaded range: 5000 samples; frequency, Vpp, mean, rise time and overload agree with the live readings | Pass |
| 2026-11-29 | `--autoset` on the scope after run B: locks at 1.000 kHz, 5.04 Vpp, triggered | Pass |
| 2026-11-29 | `--open` on a CSV file without a settings line: whole signal on screen, readings and delay as in the file (screenshot) | Pass |
| 2026-11-29 | `cargo test`: 95 tests, including thresholds set by hand, every word length with both stop-bit counts and bit orders, the list as CSV, and two-channel decoding in the window | Pass |
| 2026-11-29 | Demo signal decoded on both channels, CH1 threshold by hand: logic traces, character boxes, controls and list look right (screenshots) | Pass |
| 2026-11-29 | `cargo test`: 116 tests, including I2C (repeated start, broken bytes, a record begun mid-transfer), SPI (four modes, 4 to 32 bits, both orders, cut records) and both in the window | Pass |
| 2026-11-29 | `cargo test`: 124 tests, including persistence times and counts, restart on a new view, holding while stopped, dots, old settings carried over | Pass |
| 2026-11-29 | `cargo test`: 125 tests, including eight references from files and the screen, a full list and a missing file | Pass |
| 2026-11-29 | `cargo test`: 137 tests, including the old timebase list converted, trigger words and widths, holdoff encoding, software pulse and slope triggers, the two slope markers | Pass |
| 2026-11-30 | `cargo test`: 141 tests, including every symbol used having a glyph in both fonts, light and dark followed while running and chosen by hand, and each view closed by a click on its X | Pass |
| 2026-11-30 | Window in dark and in light with zoom, spectrum, statistics, math, cursors and decoding (demo screenshots): readable, nothing left dark in light | Pass |
| 2026-11-30 | `pio test -e native` and `pio run` in `tools/siggen` after the rename (comments only, nothing uploaded) | Pass |
| 2026-11-30 | `cargo test`: 151 tests, including the rolling trace, what starts it again, roll mode in the window, and Normal, Single, Force and pulse triggers on a rolling trace | Pass |

| 2026-11-30 | Run 0: `cargo test`: 205 tests, including history, series files, search, mask, logger, trend files, held spectra and quality, CAN, LIN and 1-Wire decoders, `--capture`, and the new windows drawn without a display | Pass |
| 2026-11-30 | Run 0: `cargo test sleep_is_held -- --ignored` (Linux: `systemd-inhibit` lists the program while logging, and no longer after) | Pass |
| 2026-11-30 | Run 0: `pio test -e native` (14 tests) and `pio run` with the CAN, LIN and 1-Wire commands. **Not uploaded** | Pass |

| 2026-11-30 | Run 6: `cargo test`: 289 tests, including the external and alternate trigger words, alignment of alternating channels, multi port words and the gain calibration in simulation | Pass |
| 2026-11-30 | Run 6: `--bench` on the scope: 131 cases, 130 passed in 416 s; "averaging" read the averaged 100 kHz sine at 94.4 % (limit 95 %), then 95.3 to 97.2 % in four runs alone | Pass but for that |

| 2026-11-30 | Run 7: `cargo test`: 305 tests, including the waterfall, the zoom FFT against a direct sum, bit clock recovery, eye and jitter on simulated data, mains frequency, harmonics and power, and the new windows drawn without a display | Pass |
| 2026-11-30 | Run 7: `--bench` on the scope: 136 cases, 133 passed in 432 s. "power readings" read 49.86 Hz for 50 (the fit is now weighted; passed 3 of 3 after it, 50.00 Hz), "scpi over tcp" read CH2 at 4.32 Vpp once (passed 3 of 3 alone), "auto set on CH2" is the known bug in TODO.md | Pass but for those |

**Averaging and rise time.** An edge faster than the sample spacing always gave a
trigger point halfway between two samples. Averaging then moved each capture by that
half sample with linear interpolation, which turned a one-sample step into two. It now
moves captures by whole samples only. The remaining uncertainty of up to one sample in
the alignment can still widen an edge that is about as long as the sample spacing.

### Bench baseline for the layered rebuild (run 43, 2026-12-06)

The bench as it stood before the rebuild began (`multi` at `ac77ea9`, the release
build, scope board V5.0.1, generator wired as in CLAUDE.md). After runs 47, 48, 50
and 52 the bench is run again and compared with this case by case
(ARCHITECTURE.md): a case that passed here and fails then is a fault of the rebuild
until shown otherwise; the readings may move within each case's limits.

```
PASS  dc levels              read 0.08, 0.07, 0.84, 2.37, 2.41, 0.82 V
PASS  square 50 Hz           CH1 4.9998e1 Hz 3.28 V, 50.0 %, CH2 4.9998e1 Hz 3.26 V, 50.0 %
PASS  square 1000 Hz         CH1 9.9997e2 Hz 3.28 V, 20.0 %, CH2 9.9997e2 Hz 3.28 V, 80.0 %
PASS  square 100000 Hz       CH1 9.9997e4 Hz 3.28 V, 50.0 %, CH2 9.9997e4 Hz 3.32 V, 50.0 %
PASS  square 1000000 Hz      CH1 9.9996e5 Hz 3.34 V, 50.0 %, CH2 9.9998e5 Hz 3.32 V, 50.0 %
PASS  square 10000000 Hz     CH1 9.9998e6 Hz 3.07 V, CH2 9.9986e6 Hz 3.34 V
PASS  square independent     CH1 1.0000e3 Hz 3.28 V, 50.0 %, CH2 2.9999e3 Hz 3.24 V, 25.0 %
PASS  delay at 1000 Hz       delay 1.0001e-4 s (set 1.0001e-4), phase 36.0°
PASS  delay at 100000 Hz     delay 1.9889e-6 s (set 1.9922e-6), phase 71.6°
PASS  delay at 1000000 Hz    delay 2.5119e-7 s (set 2.5000e-7), phase 90.4°
PASS  sine                   891.1 Hz, crest 1.464, phase 178.8°, 3.20 V and 1.60 V
PASS  ranges square          CH1 3.280, 3.320, 3.280; CH2 3.300, 3.300, 3.360 V at [0.5, 1.0, 2.0] V/div
PASS  ranges small sine      CH1 0.118, 0.119, 0.120; CH2 0.141, 0.142, 0.141 V at [0.1, 0.2, 0.5] V/div
PASS  spectrum               994 Hz 0.0 dB, 3006 Hz -9.5 dB, 4994 Hz -14.0 dB
PASS  uart 1200 8N1          12 words in 8 captures, 1200 baud, 21 samples per bit
PASS  uart 9600 8N1          12 words in 8 captures, 9600 baud, 10 samples per bit
PASS  uart 115200 8N1        12 words in 8 captures, 115200 baud, 22 samples per bit
PASS  uart 460800 8N1        12 words in 8 captures, 460800 baud, 22 samples per bit
PASS  uart 1000000 8N1       12 words in 8 captures, 1000000 baud, 25 samples per bit
PASS  uart on CH2            12 words in 8 captures, 19200 baud, 13 samples per bit
PASS  uart 5N1               7 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 6E2               7 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 7E1               7 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 8O2               7 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 9N1               10 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 9E1 msb           10 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 8N1 msb           7 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart 8N1 idle low      7 words in 8 captures, 9600 baud, 26 samples per bit
PASS  uart parity fault      12 words in 8 captures, 9600 baud, 10 samples per bit
PASS  uart stop fault        12 words in 8 captures, 9600 baud, 10 samples per bit
PASS  uart both channels     both messages in 8 captures
PASS  modbus rtu             1 messages in 8 captures
PASS  modbus ascii           1 messages in 8 captures
PASS  nmea                   1 messages in 8 captures
PASS  at commands            2 messages in 8 captures
PASS  midi                   3 messages in 8 captures
PASS  k-line                 request and reply in 8 captures
PASS  k-line from both ends  request and reply in 8 captures
PASS  i2c write              S 50W+ 00+ A5+ FF+ P in 8 captures
PASS  i2c read 400k          S 68R+ 12+ 34+ 56- P in 8 captures
PASS  i2c repeated start     S 50W+ 10+ Sr 50R+ DE+ AD- P in 8 captures
PASS  i2c no answer          S 3CW- 01+ 02+ P in 8 captures
PASS  spi mode 0             A5 01 80 FF 3C in 8 captures, clock 100.0 kHz
PASS  spi mode 1             A5 01 80 FF 3C in 8 captures, clock 100.0 kHz
PASS  spi mode 2             A5 01 80 FF 3C in 8 captures, clock 100.0 kHz
PASS  spi mode 3             A5 01 80 FF 3C in 8 captures, clock 100.0 kHz
PASS  spi 1 MHz              A5 01 80 FF 3C in 8 captures, clock 1.000 MHz
PASS  spi 12 bits            ABC 123 FFF 000 801 in 8 captures, clock 100.0 kHz
PASS  spi 16 bits            BEEF 0001 8000 in 8 captures, clock 100.0 kHz
PASS  spi 4 bits lsb         01 08 0F 03 in 8 captures, clock 100.0 kHz
PASS  spi long pauses        55 AA 0F in 8 captures, clock 100.0 kHz
PASS  can 125k               identifier 123 length 4 DE AD 00 00 CRC (ok) acknowledge (yes) in 8 captures
PASS  can 500k               identifier 123 length 4 DE AD 00 00 CRC (ok) acknowledge (yes) in 8 captures
PASS  can extended           identifier 18DAF110 (extended) length 8 02 10 03 00 00 00 00 00 CRC (ok) acknowledge (yes) in 8 captures
PASS  can remote             identifier 321 (remote) length 2 CRC (ok) acknowledge (yes) in 8 captures
PASS  can no answer          identifier 123 length 2 55 AA CRC (ok) acknowledge (no) in 8 captures
PASS  can bad crc            identifier 123 length 2 55 AA CRC (bad, should be 1095) acknowledge (yes) in 8 captures
PASS  can error frame        identifier 123 stuff error (six equal bits) in 8 captures
PASS  lin 19200              break sync identifier 23 12 00 FF checksum 4A (enhanced, ok) in 8 captures
PASS  lin 9600 classic       break sync identifier 05 A5 5A checksum 00 (classic, ok) in 8 captures
PASS  lin bad check sum      break sync identifier 23 12 00 FF checksum 4B (bad) in 8 captures
PASS  lin bad parity         break sync identifier 23 (bad parity, byte 23) 12 00 FF checksum CA (enhanced, ok) in 8 captures
PASS  lin header only        break sync identifier 23 no answer in 8 captures
PASS  1-wire                 reset presence ROM command CC (skip ROM) 44 in 8 captures
PASS  1-wire no presence     reset no presence ROM command CC (skip ROM) BE in 8 captures
PASS  quadrature             forward (12 counts in 8 captures
PASS  ps2                    1C (A down) F0 (release) 1C (A up) in 8 captures
PASS  wiegand                facility 18 (26 bit, parity ok) card 34567 in 8 captures
PASS  infrared nec           NEC address 00 command 45 (CH−) check BA (ok) in 8 captures
PASS  magnetic stripe        start 3B (;) 34 (4) 30 (0) 31 (1) 32 (2) in 8 captures
PASS  smartcard pps          CLA 00 INS A4 (select) P1 04 P2 00 P3 02 in 8 captures
PASS  can fd                 identifier 123 (FD, fast data) length 4 DE AD BE EF stuff count in 8 captures
PASS  usb low speed          PID C3 (DATA0) 80 06 00 01 CRC in 8 captures
PASS  pulse 200 ns           2.250e-7 s (sent 2.000e-7)
PASS  pulse 2000 ns          2.050e-6 s (sent 2.000e-6)
PASS  far trigger levels     +4.9 div ↑, +4.9 div ↓, +5 div ↑, +5 div ↓, -4.9 div ↑, -4.9 div ↓, -5 div ↑, -5 div ↓
PASS  holdoff                first pulse in 22 of 30 captures without holdoff, 30 of 30 with 1 ms
PASS  trigger positive pulse > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger negative pulse > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger rising slope   edges of 214.2 µs fire and stay quiet as set
PASS  trigger falling slope  edges of 207.8 µs fire and stay quiet as set
PASS  trigger positive pulse on CH2 > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger negative pulse on CH2 > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger rising slope on CH2 edges of 209.8 µs fire and stay quiet as set
PASS  trigger falling slope on CH2 edges of 217.5 µs fire and stay quiet as set
PASS  trigger positive pulse inverted > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger negative pulse inverted > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger rising slope inverted edges of 208.1 µs fire and stay quiet as set
PASS  trigger falling slope inverted edges of 212.2 µs fire and stay quiet as set
PASS  trigger positive pulse CH2 inverted > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger negative pulse CH2 inverted > 40.00 µs, > 10.00 µs, < 10.00 µs, ≈ 5.000 µs, ≈ 20.00 µs, ≈ 80.00 µs; nothing at < 2 µs
PASS  trigger rising slope CH2 inverted edges of 209.4 µs fire and stay quiet as set
PASS  trigger falling slope CH2 inverted edges of 217.7 µs fire and stay quiet as set
PASS  in phase               phase 0.00°, +duty and -duty make 100.0 %
PASS  crest of a square      1.048
PASS  power factor           1.000 and -1.000
PASS  linear spectrum        peak 1.094 V, RMS 1.089 V
PASS  averaging              noise 13 → 4 mV, rise 3.13e-7 → 3.13e-7 s, fast sine 98.5 % of its size
PASS  uart wrong settings    wrong parity: all 96 characters marked; half the rate: 30 marked
PASS  saved capture          5002 lines; frequency, Vpp and delay agree
PASS  auto set 2 Hz          Locked to CH1 at 2.000 Hz. 4.0 periods on screen
PASS  auto set 50 Hz         Locked to CH1 at 50.00 Hz. 5.0 periods on screen
PASS  auto set 1000 Hz       Locked to CH1 at 1.000 kHz. 5.0 periods on screen
PASS  auto set 100000 Hz     Locked to CH1 at 100.00 kHz. 5.0 periods on screen
PASS  auto set 1000000 Hz    Locked to CH1 at 1.000 MHz. 5.0 periods on screen
PASS  auto set 10000000 Hz   Locked to CH1 at 10.00 MHz. 5.0 periods on screen
PASS  auto set on CH2        Locked to CH2 at 1.000 kHz. 5.0 periods on screen
PASS  single while running   30 of 30 stopped on a new capture
PASS  force trigger          nothing without a trigger, one capture when forced
PASS  roll                   CH1 1.0000 Hz, CH2 2.0000 Hz, a step shows after 0.05 s
PASS  roll changes           2.000 Hz at 2 s/div, 10 samples after 3.7 s at 100 s/div, then 1000.0 Hz
PASS  roll triggers          captures 7.01 s apart, Single after 7.1 s, forced after 0.05 s
PASS  one channel            500.0 ns/div: 34 captures/s with both, 45 CH1 alone, 45 CH2 alone; 200.0 µs/div: 34 captures/s with both, 45 CH1 alone, 45 CH2 alone
PASS  readings between cursors -850.0 µs to -650.0 µs: 100.00 µs, -350.0 µs to 50.00 µs: 300.0 µs
PASS  capture history        8 kept, 200.2 ms apart, 1302 kB as a file
PASS  search                 8 short, 16 long pulses, 48 edges
PASS  slow log               6 rows of 90 captures, 0.84 V then 2.41 V
PASS  mask test              the same signal passed 51 times, with 30 % duty it failed 51 times
PASS  spectrum quality       sine THD 0.60 %, SINAD 31.3 dB, SFDR 49.2 dB; square: Peak hold 3.4 dB, Average 3.4 dB, Min hold 3.4 dB
PASS  channel power          1.482 V RMS, third harmonic -9.55 dBc, 90 % from 1945 to 10066 Hz
PASS  counter                12.344 64 kHz (-31 ppm), ± 0.0250 Hz; one capture ± 0.112 Hz
PASS  probe correction       3.28 V read as 6.56 V
PASS  compare with reference same level: RMS 0.025 V; 1.7 V lower: RMS 1.57 V, all outside
Locked to CH1 at 2.000 kHz.
5 captures written to /tmp/ownoscope-bench-capture.csv
PASS  capture for scripts    auto set, 5 captures in the file, 2 kHz in each
PASS  gapless recording      500000 samples, 4999 periods of 100.0032 samples each, none off by more than 2
PASS  scrollback             5.000 ms/div: 3999 periods, 20.00 ms/div: 599 periods, 200.0 ms/div: 79 periods, 1.000 s/div: 23 periods, 1.000 s/div peak: 23 periods
PASS  timeline search        21 short pulses in 4 s, 200 ms apart
PASS  frame search           21 of byte 5A in 4 s; write to 50 in 17 of 18 captures
PASS  charge count           every sample: 164.2 mA over 6.0 s, 100 % seen; captures: 163.9 mA over 6.0 s, 67 % seen
PASS  peak detect            10 ms/div: 24 pulses with peak detect, 0 without; 1 s/div: 123 pulses with peak detect, 0 without
PASS  high resolution        noise 0.39 counts rms, 0.10 with high resolution; mean 1.513 and 1.512 V
PASS  bode sweep delay       13 points 20 Hz to 100 kHz in 10 s: gain within 0.13 dB, phase within 0.27°
PASS  bode sweep sine        127 Hz -5.92 dB 180.0°, 891 Hz -5.92 dB -180.0°, 4968 Hz -5.92 dB -180.0°, 19990 Hz -5.90 dB -179.9°, 79972 Hz -5.86 dB -179.4°
PASS  bode sweep silent      Sweep stopped: no signal on CH2 at any frequency. Is it on the output?
PASS  bode sweep unrelated   ended after 10 s: Sweep done: 2 of 3 points. 1 left out, first at 100000 Hz: the ranges do not settle.
PASS  bode from captures     18 points up to 27.92 kHz from 16 captures
PASS  bode by hand           3 points at 1, 2.5 and 4 kHz
PASS  math formulas          XOR 2000 Hz, AND 0.250, integral 966.5 µVs peak to peak
PASS  longest pattern        4000 changes play: 99914 Hz
PASS  filters                high-pass mean -0.030 V, band-pass 3000 Hz, third harmonic stopped to 0.002
PASS  xy phase               45.00° for 45.00°
PASS  probe corners          corners off by -0.07 % and -0.17 % at most
PASS  software runt trigger  nothing of 49 without one; 1 runt at 91.4 µs
PASS  software window trigger nothing of 49 below the top; leaving and entering kept
PASS  software timeout trigger nothing of 49 while it ran; the stop of a burst kept
PASS  software timeout rolling caught 3.56 s after the stop, the last edge 1.00 s before
PASS  software pattern trigger kept and refused by how long the pattern held (100.0 µs)
PASS  software zone trigger  kept and refused by the area (50 looked at)
PASS  software uart trigger  byte 5A kept, 46 without it refused
PASS  software i2c trigger   address 42 kept, 49 to another refused, and as a read
PASS  software can trigger   identifier 123 kept, 49 with another refused
PASS  auto ranging           2 changes in, 3 out, then steady at 1 and 1 V/div
PASS  scpi over tcp          Locked to CH1 at 1.000 kHz. CH1 1.0000000000000002e3 Hz 3.44 V, CH2 4.999986979119861e3 Hz 3.44 V; 5000 samples
PASS  mcp tools              auto set, readings of both channels and 200 values
PASS  self-test              PASS: zero within 0.7 counts (limit 3), noise up to 6.4 counts RMS (limit 2, or 1.500 mV where that is more)
PASS  alternate trigger      both traces on their edges, pulse and slope conditions held on CH2
PASS  external trigger unwired no trigger from the unwired port, force and auto work, CH1 triggers again after it
PASS  multi port             captures go on with each use of the port and both levels (level not measured)
PASS  long holdoff           captures 1.997 s apart with 2 s holdoff
PASS  spectrogram            16 rows peaked at 1000 Hz then 3000 Hz, 16 stretches at 3 kHz
PASS  zoom spectrum          1234.0014 Hz found within 0.05 Hz, bins 25 Hz apart
PASS  eye diagram            9599.5 bit/s, 3.22 V, 93.5 % open, jitter 888.5 ns RMS; rate given: 9599.4 bit/s, 3.20 V, 93.1 % open, jitter 903.4 ns RMS
PASS  jitter                 square: period jitter 13.06 ns RMS; 200 and 204 µs in turn: 2.011 µs RMS
PASS  power readings         50.00 Hz, 1.480 V, THD 47.1 %; 4.29 W of 5.37 VA
164 of 164 passed in 594 s
```

### Run 6: probing the USB protocol (2026-11-30, board V5.0.1)

Done with a temporary test that sent raw commands, generator 1 kHz and 1370 Hz.

| Tried | Result |
| --- | --- |
| External trigger word (bit 0), multi port as input, nothing wired | Normal and Single: no captures; Auto: untriggered captures; Force works |
| The same with the multi port left as trigger output | One trigger, then none |
| Alternate words (bit 15), rise/rise and rise/fall | Both channels on their own edge in 16 of 16 captures, `GET_TRIGGERED` 3 |
| Alternate with one level out of reach, with both | Captures keep coming; `GET_TRIGGERED` names the channels that triggered (1, 0) |
| Trigger word bits 8 and 14, with and without bit 9 | Edge and pulse trigger; video (bit 14) and slope without levels do not. No further type found |
| Holdoff 0 to 30 s | Captures exactly the holdoff apart (0.1, 0.5, 1, 3, 10 s); first after 29.9 s with 30 s |
| `SET_DEEPMEMORY` 2600 to 65535 | Accepted, the block stays 5100 samples: no longer record |
| Trigger buffer, 5 ns to 2 µs/div | A copy of samples 2490 to 2589 of the record: no finer trigger time |
| Converter codes with a sine, 200 captures, five ranges | No code missing (8 bits); even codes 1.7 times as often as odd on CH1, 0.75 on CH2 |

Gain calibration on the scope, dry run without saving (CH1 held high by the generator,
read as 3.2830 V with the factory values):

| Asked for | 1 V/div (factory 849) | 2 V/div (factory 719) |
| --- | --- | --- |
| 3.2830 V | 849, 0.01 % | 719, 0.06 % |
| 3.4143 V (+4 %) | 857, 0.14 % off after | 728, 0.02 % |
| 3.1188 V (−5 %) | 838, 0.18 % | 710, 0.30 % |

The value's effect: 20 steps up read 10 % more, 60 steps 35 % more (about 125 to 140
steps double the reading).

### Run 10: video, coupling and roll mode (2026-11-30, board V5.0.1)

Done with a temporary test that sent raw commands.

| Tried | Result |
| --- | --- |
| Edge trigger word bit 9 set and clear; 0 to 3.3 V squares of 20 Hz, 1 kHz (DC and AC input), 200 kHz, 2 MHz; seven levels from below to above the signal | No difference: same captures, same trigger place. A level just below a DC-coupled signal never triggers, so the trigger is not AC coupled either way |
| Video trigger word (bit 14 and 8100-form), PAL and NTSC, five syncs, line register 0x32, on 15625 Hz pulses 4.7 µs wide of both polarities, and on a field with broad pulses (20 ms), DC and AC, many levels and ranges | Never triggered: `GET_TRIGGERED` and register 0x02 stay 0; captures finish untriggered |
| Roll mode at 5, 25, 100 and 250 kS/s with `SET_DEEPMEMORY` 5103 and 5120, polled every few milliseconds | With 5120 the block's cursor counts samples modulo 5120 to within ±7, and comparing blocks gives the exact count (59 of 59 polls unique; at 250 kS/s polls came too late in a third). With 5103 the cursor stands still from 25 kS/s up |

### Run 8: processor load (2026-12-01, release build, Linux, wgpu)

Percent of one core, all threads, with the scope capturing about 34 to 45 times a second
at 200 µs/div and the window on screen; measured over 10 s with the views opened by
`OWNOSCOPE_VIEWS=…`. "Before" is the build from before the run.

| Views open | Before | After |
| --- | --- | --- |
| none | 10 | 8 |
| spectrum | 16 | 12 |
| spectrum and frequency list | 24 | 21 |
| spectrogram | 59 to 61 | 14 |
| one of trend, logger, Bode, eye, jitter, power, counter, mask, search | 13 | 9 |
| spectrum, zoom, spectrogram, trend, counter, jitter, mask, search | 77 | 22 |
| fourteen views | not measured | 25 to 28 |

With fourteen views open the main window still drew every capture (45 a second). Causes
found: every capture drew the main window twice, each separate window was drawn with it,
and the spectrogram rebuilt its whole picture. Drawing the traces does not dominate (8 %
with the window alone), so no GPU shaders were written.

### What a long record costs (run 63, 2026-12-08)
Release build, AMD Ryzen 5 PRO 4650G, no scope, made-up sines; best of up to five runs.
Timed again with `cargo test --release timing_of -- --ignored --nocapture` (core:
`acquisition/timing.rs`; window: `app/screen.rs`). "Few" is 10 periods in the record,
"many" a period of 100 samples. Milliseconds; both channels where a step says so, and
5,000 samples is what the VDS1022 gives. Where run 64 changed a step the cell reads
"before → after" (12 hardware threads; long records are filtered on a thread a channel):

| Step | 5k | 1M few | 1M many | 10M few | 10M many |
|---|---|---|---|---|---|
| Codes to volts (`values`, both) | <0.01 | 0.9 | 0.9 | 48 | 48 |
| the same into buffers used again | <0.01 | 0.9 | 0.9 | 9 | 9 |
| A copy of the volts (both) | <0.01 | 0.6 | 0.6 | 44 | 44 |
| `make_frame`, no filter (with that copy) | 0.01 | 1.4 | 1.4 | 52 | 53 |
| `make_frame`, low-pass | 0.06 → 0.05 | 16 → 12 | 11 → 6 | 185 → 124 | 186 → 125 |
| `make_frame`, band-pass | 0.08 → 0.07 | 25 → 15 | 17 → 8 | 248 → 150 | 245 → 145 |
| `make_frame`, high resolution | 0.03 → 0.02 | 15 → 4 | 15 → 4 | 186 → 98 | 179 → 97 |
| `make_frame`, average of 16 | 0.05 | 13 | 13 | not averaged | 275 |
| Software trigger (runt), one channel | 0.01 | 1.6 | 1.7 | 17 | 18 |
| Onto the timeline (both) | 0.04 | 9 | 9 | 105 | 101 |
| `levels::find`, one channel | 0.04 | 9 → 8 | 9 → 8 | 88 → 77 | 88 → 77 |
| Measurements, one channel | 0.14 → 0.08 | 28 → 17 | 66 → 17 | 278 → 172 | 4,200 → 170 |
| Analysis (both, with phase and delay) | 0.6 → 0.2 | 121 → 40 | 377 → 40 | 1,207 → 395 | 27,000 → 399 |
| of it the phase | 0.02 → 0.01 | 4 → 2 | 108 → 2 | 40 → 23 | 10,500 → 25 |
| of it the delay | 0.3 → 0.01 | 60 → 2 | 137 → 2 | 600 → 23 | 8,500 → 23 |
| Trace points, one channel, 1000 pixels | 0.02 | 1.1 | 1.1 | 10 | 11 |
| Persistence: cells of a trace | 0.03 | 0.03 | 0.03 | 0.03 | 0.03 |
| Persistence: counting in and out | 0.02-0.06 | 0.02 | 0.5 | 0.02 | 0.5 |

("Not averaged": the noise on so slow an edge put the trigger outside its window.)

What follows from them:
- **At 5,000 samples nothing matters**: all of a capture's work is under 1 ms.
- **The analysis was by far the slowest** (run 63), and it runs in the window's thread
  (`OscApp::analyze`). Run 64 took out the two loops that grew with the square of the
  number of edges, and the second measuring in `delay`: it now grows with the record
  alone, about 40 ms at 1M and 0.4 s at 10M.
- **Raw-codes `Frame`: not for speed.** The conversion is 48 ms of a 10M capture whose
  filters cost 100-150 ms and whose analysis 0.4 s. What it would still give is
  memory: 80 MB of volts for two channels against 40 MB of codes (`i16`; 20 MB as bytes) for
  every capture kept.
- **Buffer pool: small, later.** At 10M, 39 of the 48 ms of a conversion are the system
  giving fresh memory; at 1M buffers are already used again. Worth doing with a
  multi-million record, not before.
- **Difference-array persistence fill: little to gain here.** 0.5 ms at the very worst,
  and bounded by the screen's cells, not by the record. Kept in TODO.md all the same,
  with the narrow-window trigger search (not timed by itself): neither has been tried
  with a real scope (user, 2026-12-08).
- Not timed: the spectrum, math traces, decoders and the transfer from the instrument.

## Looked at in screenshots (demo signal)

Measurement table with statistics, math division, averaging, low-pass, zoom, spectrum
and XY. Roll mode at 500 ms/div, live in Auto and demo in Normal. **Not yet looked
at:** the zoom
after an area was dragged (the screen was blanked), the delay histogram, the File,
Views and Measurements menus (the screen was blanked), the Settings window, and the XY
plot, histogram, persistence, references and decoded list in light.

Run 0, 2026-11-30, dark, 1360 x 820: channel off and names, cursor raster and gating,
spectrum quality and marker, trend, search, mask test, logger, history bar and decoder
lanes.

## Done on the real scope

| Date | Test | Result |
| --- | --- | --- |
| 2026-11-29 | First start after a power cycle: firmware question, download, upload (board V5.0.1) | Pass (done by you) |
| 2026-11-29 | `--probe` with checked command replies: all settings accepted | Pass |
| 2026-11-29 | Live view: open CH2 input (about 4 counts of noise) shows no frequency or delay | Pass |
| 2026-11-29 | Live view: signal above the screen range marks CH1 readings in red | Pass |
| 2026-11-29 | `--autoset` with CH1 on the probe output: locks at 1.000 kHz, 5 Vpp, triggered, 3 of 3 runs | Pass (about 3 s) |
| 2026-11-29 | `--trigger-check`, probe output on CH1, 20 ns … 2 ms/div | First run: 22 of 40 triggered at 20 ns/div. After the fix: 40 of 40 at all 16 timebases |
| 2026-11-29 | Probe output on CH1, mean of 20 CH1 rise times, 400 ns sample spacing: Average 1 / Average 16, two runs each | Old: 720, 682 / 825, 819 ns. Fixed: 698, 688 / 762, 734 ns |
| 2026-11-29 | Same at 40 ns and 10 ns sample spacing (edge about 535 ns) | Average 16 within 1 % of Average 1, before and after the fix |
| 2026-11-29 | Probe output on CH1, trigger level out of reach, Normal and Single at 200 µs and 200 ms/div: nothing arrives; after a force, exactly one capture, and Single stops (temporary test through the capture thread) | Pass |
| 2026-11-29 | Probe output on CH1, Normal mode, plain and inverted, rising and falling: triggered every time, edge in the right direction at the trigger point, inverted readings −5.04 … 0 V, no overload | Pass |
| 2026-11-29 | `--autoset`, open CH2: picks 50 mV/div because the input picks up about 60 mV of slow noise | Expected, see below |
| 2026-11-29 | After run C: `--probe`, `--autoset` (1.000 kHz, 5.04 Vpp, triggered) and `--trigger-check` (40 of 40 at all 16 timebases), probe output on CH1 | Pass |
| 2026-11-29 | Live decoding, 2 ms/div (screenshots): CH1 reads 55 "U" at 2000 baud, automatic and hand-set threshold; "Both" with CH2 open says "no signal" for CH2 | Pass |
| 2026-11-29 | Probe output, 60 captures per format (temporary test): 5 to 9 data bits, parity, two stop bits, both bit orders, idle low give the values and framing / parity errors a 1010… line should give; list as CSV correct | Pass |
| 2026-11-29 | Same, wrong bit rate: 1200 baud reads nothing; 4800 baud reads CE without any error, which a plain square wave allows | Noted |
| 2026-11-29 | Same, thresholds by hand: 0.3 to 4.7 V and 0 to 4 V hysteresis read 55; level 6 V or hysteresis 6 V give "too few changes" | Pass |
| 2026-11-29 | Same, automatic rate: right from 200 µs to 50 ms/div (0 characters at 200 and 500 µs/div, where no whole one fits after idle); 100 ms/div says too few samples per bit | Pass |
| 2026-11-29 | Probe output, Normal and Single at 20 ns, 1 µs, 200 µs, 20 ms and 200 ms/div: triggered captures; Single with Average 16 stops after 16 captures | Pass |
| 2026-11-29 | **Single pressed while the scope runs** (Auto or Normal before): stops on a capture from before the press in 16 of 60 tries at 200 µs/div, 37 of 60 at 2 ms/div (from Auto), 4 of 60 at 20 ms/div, none at 200 ms/div | **Fail** (see TODO.md) |
| 2026-11-29 | Probe output, 50, 100 and 200 ms/div: no capture repeats the one before; Average 16 lowers the noise on the high level from 40 mV to 12–14 mV | Pass |
| 2026-11-29 | Probe output, 200 µs/div, low-pass 10 kHz: noise 33 → 3.9 mV, 50 % point of an edge moves 0.06 µs at most against the unfiltered samples (30 captures) | Pass |
| 2026-11-29 | Probe output with AC coupling: crest factor 1.06 (ideal square wave 1.0; the peak includes noise) | Pass |
| 2026-11-29 | Signal generator (`tools/siggen`): 11 PC tests of waveforms and commands, firmware builds (not yet uploaded) | Pass |
| 2026-11-29 | `cargo test`: 103 tests, including Single waiting for a capture made in that mode, the generator protocol and the bench test helpers. `--bench` not yet run | Pass |
| 2026-11-29 | Signal generator uploaded and wired to CH1 and CH2 (probes found swapped by a steady level on GPIO25, then corrected) | Pass |
| 2026-11-29 | `--bench`, first run: 30 of 41. All failures were test errors (UART repetitions on one screen; sine limit too tight) | Fixed |
| 2026-11-29 | `--bench`: levels, square waves 50 Hz to 10 MHz (frequency within 0.03 %), delay and phase at 1 kHz, 100 kHz and 1 MHz, sine, spectrum harmonics, UART at 1200 to 1M baud in all formats with faults and on both channels, I2C and SPI clock counts, 0.2 and 2 µs pulses | Pass |
| 2026-11-29 | `--bench`: phase 0.00° in phase, +duty plus −duty 100 %, crest 1.47 (sine) and 1.08 (square), power factor 1.000 and −1.000 with sines, linear spectrum peak 1.092 V for 1.088 V RMS | Pass |
| 2026-11-29 | `--bench`: Average 16 lowers noise from 16 to 5 mV, rise time 310 → 313 ns, 100 kHz sine at about 10 samples per period keeps 97 % of its size; wrong parity and half the bit rate are marked; saved capture reads as live | Pass |
| 2026-11-29 | `--bench`: auto set locks at 2 Hz, 50 Hz, 1 kHz, 100 kHz, 1 MHz and 10 MHz with 4 to 5 periods; Single while running 30 of 30; Force | Pass |
| 2026-11-29 | **Auto set with the signal on CH2 and CH1 idle**, 20 runs: 12 right, 4 CH1 overloaded, 4 triggered on CH1 | **Fail** (see TODO.md) |
| 2026-11-29 | `--bench` complete, two runs: 49 of 49, then 48 of 49 (auto set on CH2) | See above |
| 2026-11-29 | `--trigger-check` with the generator's 1 kHz square: 40 of 40 at all 16 timebases | Pass |
| 2026-11-29 | Live window, two serial lines from the generator at 9600 baud: boxes, logic traces and status lines right (screenshot) | Pass |
| 2026-11-29 | Run D, `--bench i2c` and `--bench spi`: write, read at 400 kHz, repeated start, unanswered address at 10 kHz; SPI modes 0 to 3, 1 MHz, 4, 12 and 16 bits, LSB first, long pauses; 8 captures each | 13 of 13 pass |
| 2026-11-29 | Live window, I2C write and read from the generator at 100 µs/div: boxes, logic traces and status line right (screenshot) | Pass |
| 2026-11-29 | Run E: infinite colour-graded persistence of a 1 kHz square and an unsynchronised 3 kHz sine, and dots with changed colours (screenshots) | Pass |
| 2026-11-29 | Two reference files loaded over the demo signal: colours and names right (screenshot) | Pass |
| 2026-11-29 | `--trigger-check`, generator 1 kHz square on CH1, 5 ns … 2 ms/div | 40 of 40 triggered at all 18 timebases |
| 2026-11-29 | `--bench far`: Normal mode at +4.9, +5, −4.9 and −5 divisions, both edges, edge at the trigger point. With the arming level at −128 the scope never triggered; ±126 works | Pass |
| 2026-11-29 | `--bench holdoff`: bursts of five pulses, Normal mode: first pulse after the trigger point in 20 of 30 captures at 100 ns, 30 of 30 with 1 ms holdoff | Pass |
| 2026-11-29 | Probing the trigger encoding with 5, 20 and 80 µs pulses and a sine: positive pulse conditions 0 to 2 work as documented; negative need 4 to 6, not 3 to 5; the slope trigger needs mode bit 8, not 14 (with 14 it never fired on a sine) | Fixed in `trigger_word` |
| 2026-11-29 | `--bench "trigger "`: positive and negative pulses longer, shorter and about 5, 20 and 80 µs; nothing below 2 µs; rising and falling slope of about 200 µs, longer, shorter and equal, quiet when out of range | Pass |
| 2026-11-29 | Live window, "+pulse ≈ 20 µs" on three pulse widths: triggers on the 20 µs pulse (screenshot) | Pass |
| 2026-11-29 | After run F, full `--bench`: 64 of 66. The sine phase read 134° because readings of +179° and −179° were averaged with their signs (test fixed); auto set at 100 kHz left CH1 overloaded | See next lines |
| 2026-11-29 | "auto set 100000 Hz" 30 times each: 4 failures with the program from before run D, 3 with the new one | Older weakness, see TODO.md |
| 2026-11-29 | Full `--bench` again | 66 of 66 pass |
| 2026-11-29 | After run F: `--probe`, `--autoset` (1.000 kHz, triggered) and `--trigger-check` (40 of 40 at all 18 timebases) | Pass |
| 2026-11-30 | `--probe` and a live screenshot in light after run I (CH1 and CH2 idle): scope connects, both traces and the spectrum draw | Pass |
| 2026-11-30 | Roll mode probed on the scope at 1000, 25 and 5 samples per second: every read returns the newest 5100 samples, moved on by single samples; the header's cursor counts in eights and restarts when settings are sent; the first 3 samples are junk | Basis of run G |
| 2026-11-30 | Live roll mode (screenshot): the first 4 samples of a trace were older ones and spoiled minimum and frequency. After leaving out 8: 1.000 Hz on both channels | Fixed |
| 2026-11-30 | `--bench roll`: 1 and 2 Hz squares at 500 ms/div (frequency within 0.02 %, duty), 1000 samples after about 1 s, a step shows after 0.05 s; 2 s/div; trace kept at a new trigger level and begun again at a new range; first samples at 100 s/div after 3.7 s; back to 500 µs/div | Pass |
| 2026-11-30 | `--bench "roll triggers"`: Normal at 500 ms/div captures a pulse every 7 s (6.96 to 7.01 s apart) with the edge at the trigger point and nothing rolling in between; Single stops on a pulse from after it was chosen; with the level out of reach the trace rolls and Force takes it | Pass |
| 2026-11-30 | The CH1 and CH2 probes were found swapped on the generator (corrected before the full run) | Noted |
| 2026-11-30 | After run G: full `--bench` | 68 of 69: "square 10000000 Hz" fails each time, CH2 swinging −1.6 to 5.7 V (CH1 −0.4 to 3.7 V) for a 3.3 V square and so overloaded. Passed before the probes were moved: check the CH2 probe and its ground clip, then run it again |
| 2026-11-30 | One of four back-to-back `--bench` runs of a single case ended in "USB read failed: device disconnected"; the next run connected | Noted |
| 2026-11-30 | After run G: `--probe`, `--autoset` (1.000 kHz, triggered) and `--trigger-check` (40 of 40 at all 18 timebases) | Pass |
| 2026-11-30 | The CH2 ground clip was the cause of the "square 10000000 Hz" failure; after fixing it the case passes (run by you) | Pass |
| 2026-11-30 | Peak detect probed on the scope: pairs are the minimum and maximum, which comes first differs between captures; nothing changes at 100 MS/s. 1 µs pulses at 10 ms/div: in every capture with it, in few without. 150 ns pulses at 20 µs to 1 s/div (roll mode included): all shown. An idle input reads up to 0.48 V peak to peak at 1 V/div (0.24 V without) | Basis of run H |
| 2026-11-30 | `--bench "peak detect"`: 150 ns pulses at 10 ms and 1 s/div, evenly spaced with peak detect, 1 and 0 without; no frequency on the idle channel | Pass |
| 2026-11-30 | `--bench "high resolution"`: steady 1.5 V, noise 0.37–0.39 counts rms, 0.10 with it; same mean; frequency on CH2 unchanged | Pass |
| 2026-11-30 | `--calibrate` with the generator holding both inputs at 0 V (a trial, deleted afterwards): three runs of 22 s within one converter step of each other; zero line up to 1.5 counts off with factory values, within 0.5 after; offset values within 1 % of the factory's. The first capture after a change of offset was made while it moved, and has to be dropped | Pass |
| 2026-11-30 | After run H: full `--bench` | 70 of 71: "auto set on CH2" triggered on CH1, the known bug in TODO.md |
| 2026-11-30 | `--calibrate` with the probes disconnected: zero line up to 1.5 counts off with factory values, within 0.5 after; the same values as the trial. Checked independently through normal captures at all ranges, positions −3.5, 0 and +3.5 div: furthest from 0 V 1.41 counts before and 0.52 after in DC, 1.38 and 0.50 in AC | Pass; calibration kept |

| 2026-11-30 | Run 0: full `--bench`, 99 tests, twice | 99 of 99 both times (309 and 308 s), the auto set cases included |
| 2026-11-30 | Generator firmware with `can`, `lin`, `onewire` uploaded (14 native tests first); bus bench cases moved to those commands and fault frames added; full `--bench`, 106 tests | 106 of 106 (306 s) |
| 2026-11-30 | Views not seen before, in screenshots (light, 900 x 560, live CAN and LIN, history box). Found and fixed: a LIN frame cut off by the screen read as a bad check sum; the delay row drew its panel over the side panel; tool windows covered the toolbar; spectrum title and quality box overlapped; quality figures for a flat signal. After the fixes `cargo test` (206) and `--bench` (106 of 106, 313 s) | Pass |
| 2026-11-30 | `cargo clippy --all-targets` for `x86_64-pc-windows-gnu` and `aarch64-apple-darwin` (type check only, a stand-in for the C compiler; nothing linked or run), before those fixes | Pass |
| 2026-11-30 | One channel on against both (bench "one channel") | 45 captures/s against 34; a 1 MHz square reads right either way. Timebase divider 0 (a try at 200 MS/s) gives no captures |
| 2026-11-30 | Run 1: `cargo test`: 222 tests (transfer function on noise and square waves through a simulated filter, sweep with ranging, margins, the Bode window in its three modes, dB units); `cargo clippy` clean | Pass |
| 2026-11-30 | Run 1, `--bench bode`: sweep with CH2 2 µs late, 20 Hz to 100 kHz: gain within 0.13 dB, phase within 0.41° (13 points in 9 s); sine sweep with CH2 at −6 dB and upside down: −5.9 dB and 180° from 127 Hz to 80 kHz; from captures of a 1 kHz square: 18 points to 28 kHz; by hand: 3 of 3 points | 4 of 4 pass |
| 2026-11-30 | Run 1, live window: a sweep from the window with CH2 not driven runs and shows its points (screenshot); a margin from noise at −100 dB was shown, since fixed (crossings below −60 dB ignored). Demo "From captures" screenshot | Pass |
| 2026-11-30 | Run 2: `cargo test`: 233 tests (formula parser, evaluation, units and limits, filters' responses and phase, XY phase, the SVG drawing); `cargo test blanking_is_held -- --ignored` and `sleep_is_held`; `cargo clippy` clean | Pass |
| 2026-11-30 | Run 2 on the scope, `--bench`: formulas on two squares a quarter period apart (XOR 2000 Hz, AND 0.250, integral 966 µVs), 1 kHz square through the filters (high-pass mean −0.03 V, band-pass 3000 Hz, band-stop leaves 0.2 % of the third harmonic), XY phase 45.01° for 45° | Pass |
| 2026-11-30 | Run 2: the live window holds off screen blanking (listed by `gnome-session-inhibit`) and no longer after it ended; screenshots of the XY phase and of a formula with a high-pass (demo); a drawing of a demo capture rendered with Inkscape | Pass |
| 2026-11-30 | Run 2, full `--bench` on its final build | 113 of 113 (331 s) |
| 2026-11-30 | Run 3: `cargo test`: 249 tests (OWON's BIN, CAP and CSV including damaged files, export formats, report, probe compensation); `cargo clippy` clean on Linux, and as type check for Windows and macOS (stand-in C compiler) | Pass |
| 2026-11-30 | Run 3: Oszi Waveform Analyzer's BIN, CAP (40 frames) and CSV samples read with plausible levels and scales (temporary test, files not kept in the repository) | Pass |
| 2026-11-30 | Run 3: exported `.xlsx` converted by LibreOffice, `.wav` read by Python's wave, `.npy` by NumPy | Pass |
| 2026-11-30 | Run 3: a report saved from the live window (scope connected, generator off): settings and readings right, picture embedded (temporary hook) | Pass |
| 2026-11-30 | Run 3, `--bench "probe corners"`: square from the generator reads −0.1 % on both channels | Pass |
| 2026-11-30 | Runs 1 to 3 together: full `--bench` on the final build | 114 of 114 (325 s) |
| 2026-11-30 | Bode "From captures" with `--siggen "pair 1000 delay=20us"` in the window (by you): works. A sweep with CH2 not driven gives useless points (see TODO.md); a real filter is still to be tried | Pass |
| 2026-11-30 | OWON 1.1.5-cf19, files saved by you in `shots/owon/` (500 µs/div, 1 and 3 kHz squares, trigger at the middle and 0.5 div from the left, CH2 ×10): BIN and CSV give identical samples (all 5000, both channels) and times; scales, probe, zero lines and 20-division record agree with the screenshots; trigger position found (fiftieths of a division from the middle). CAP: frames are max/min pairs, first read as samples (spikes, CH1 1222 Hz in one frame), fixed: all 100 frames of both files read 999.4–1000.0 Hz and 2999–3002 Hz. A clipped channel reaches ±125 counts and is now marked | Pass after two fixes |
| 2026-11-30 | Runs 4 and 5: `cargo test`: 280 tests (software triggers of every kind, also in roll mode; auto-ranging on simulated captures; SCPI, the TCP port, the MCP tools here and over TCP, the self-test, the new windows drawn); `cargo clippy` clean on Linux; `examples/remote.py` `scpi` and `mcp` against the demo signal | Pass |
| 2026-11-30 | Runs 4 and 5, new bench cases, first try on the scope: 9 of 13 passed. Found and fixed: with a software trigger the rolling trace itself ended a Single shot; a timeout longer than the screen left of the trigger point could never be caught in roll mode; auto-ranging stayed a range too coarse on a square with overshoot; the self-test's noise limit failed 5 and 10 mV/div with the generator holding 0 V (4.7 counts, 0.9 mV RMS) | Pass after fixes |
| 2026-11-30 | The same session, each seen once and not again: `--bench "scpi over tcp"` read CH2 as 4.32 Vpp for 3.3 V after auto set; "square independent" missed CH2's frequency in 2 of 8 captures; opening the scope straight after another bench run ended in "device disconnected" | Unexplained |
| 2026-11-30 | Runs 4 and 5, full `--bench` on the final build | 127 of 127 (404 s) |
| 2026-11-30 | Screenshots (demo, dark): the software trigger window with zones and with a pattern, both kinds of zone on the screen, the remote control settings with the network warning, the self-test window with a report (made up for the picture) | Looked right |

| 2026-11-30 | Run 9, new bench cases: channel power (square 2 kHz: fundamental 1.482 V RMS, third harmonic −9.55 dBc), counter (12.345 kHz read −31 ppm, ± 0.025 Hz over 20 captures, ± 0.11 Hz from one), probe correction (a flat −6 dB curve reads 3.28 V as 6.56 V) | Pass |

| 2026-11-30 | Run 10, gapless recording: 20 s at 100 kS/s, both channels, twice: 2 000 000 samples, no gaps, every CH1 period 100 samples but 63 of 19 999 at 101 (31 ppm between the clocks); also no gaps at 50 kS/s, 10 kS/s and 500 S/s. First try without leaving out the start of each block: 714 gaps (CH2's oldest 720 samples are written over while CH1 is fetched) | Pass after a fix |
| 2026-11-30 | Run 10: **CH2 was found wired to the probe compensation output** (5 V, 1 kHz whatever the generator sends), so cases that need the generator on CH2 fail; CH1 cases pass | Wiring |

| 2026-11-30 | After run 11, all 140 bench cases (in two parts), CH2 still on the probe compensation output: 74 passed, 64 failed and 2 ("bode sweep delay", "bode sweep sine") never ended. Every failure needs the generator on CH2, as a signal or (serial cases) as the trigger marker. Seen twice between runs started at once, one after a stopped run: "unexpected flash header 0xd6d6", "device disconnected" | Rerun with CH2 wired |
| 2026-11-30 | Run 11: the sweep's new source interface set the test generator (square 2 kHz, sine 1 kHz at 6 dB down, off) | Pass |

| 2026-11-30 | After runs 9 to 11 with CH2 back on GPIO26, full `--bench` on the final build: 137 of 140 (441 s). Failed: "auto set 100000 Hz", "auto set on CH2" (both known) and "can extended" | Pass but for known and shaky cases |
| 2026-11-30 | "can extended" repeated, in turn on a build from before runs 9 to 11 and on the new one: 15 of 30 and 10 of 30 end in "the bit rate was not found" (another 8 of 20 on the new build). So not from these runs | Shaky (see TODO.md) |

| 2026-12-03 | Run 23, auto set with 1 kHz on CH2 and CH1 idle, 20 runs: before the fix 12 triggered on CH2 with the sizes seen above (crosstalk on CH1 up to 240 mVpp), after it 20 of 20, CH1 never overloaded | Pass |
| 2026-12-03 | Run 23, auto set on 100 kHz, 30 runs: 30 locked, none overloaded (about 1 in 8 before). `--bench "auto set"` five times: 35 of 35, now failing on an overloaded idle channel too | Pass |

| 2026-12-03 | Run 24, program killed (`kill -9`) while it streamed, then started again: before the fix 4 of 10 starts said "unexpected flash header" (left-over samples, whole blocks of 5211 bytes waiting); with the pipe drained on opening, 20 of 20 and 15 of 15 started | Pass |
| 2026-12-03 | Run 24, "device disconnected": not seen in 30 `--capture` and 24 `--bench` starts in a row, so the retry has not been seen to act on the hardware (unit test only). A scope another program holds is still reported, after about 3 s | Pass |

| 2026-12-03 | Run 25, `--bench "bode"`, 6 of 6: output 2 held low is reported as "no signal on CH2 at any frequency" (CH2 read under 0.1 mV up to 100 kHz, 22 mV of crosstalk at 4.8 MHz); with an unrelated 1234 Hz square on CH2 the sweep ended after 10 s, one point left out as "the ranges do not settle" | Pass |

| 2026-12-03 | Run 25, generator firmware: `run` with 2400 and 4000 changes reproduced "no answer" (reboot); after the memory fix 4000 changes play on one and on both channels, and `--bench "longest pattern"` reads them at 100 kHz. Uploaded 2026-12-03 | Pass |

| 2026-12-03 | Run 26, each shaky case 20 times before: "can extended" 4 failed, "averaging" 3, "power readings" 5. After the fixes "can extended" 40 of 40, "averaging" 30 of 30, "power readings" 30 of 30 | Pass |
| 2026-12-03 | Full `--bench` after runs 23 to 26: 150 of 150 in 482 s. The two cases added after it ("ranges square", "ranges small sine") passed 5 of 5; CH2's small sine reads 0.14 V RMS against CH1's 0.12 at every range, a difference between the generator's DACs | Pass |

**The generator as a reference.** Frequencies, duty cycles, delays and serial data are
reliable. Levels are not: the DAC read 0.08 V for 0 and 2.40 V for 2.5. Its sine runs
from an internal oscillator (891 Hz for 1000 Hz). Pulses read 25 to 50 ns wide of what
was sent. Above a few MHz the ×1 probes limit what amplitudes say.

**Force trigger on the hardware.** `SET_FORCETRG` with value 3 makes
`GET_DATAFINISHED` report a capture after the post-trigger time (about 10 ms at
200 µs/div, 1.7 s at 200 ms/div). `GET_TRIGGERED` stays 0, so a forced capture must
not wait for it.

## Your tests

### Runs 78 and 79 (2026-12-12): four channels
None of this has met a real scope with four inputs:
- [ ] Siglent SDS1104X-E / SDS1204X-E: CH3 and CH4 on, probe compensation on each in turn; volts, offset and trigger on CH3 and CH4 agree with the scope's screen; Auto set
- [ ] Rigol DS1104Z: the same; four channels on at once and the capture time
- [ ] Hameg HMO3054: any capture at all, then the four
- [ ] VDS1022: the window is as before (two cards, keys 1 and 2, saved settings from 0.6.4 open)

### Run 77 (2026-12-12): lists and controls from the scope
On the VDS1022, a look at the window (the automated tests and the bench say the same):
- [ ] The program starts with the ranges, timebase and trigger you left it with
- [ ] Volts/div and timebase by the arrows, the list, the wheel and the keys, to both ends
- [ ] Unplug the scope and plug it in again: the settings stay, the external trigger and
      video too

For the owners of other scopes, 0.6.5:
- [ ] Siglent, Rigol, Hameg: the smallest and largest volts/div, the fastest and slowest
      timebase: what the program shows is what the scope's screen says
- [ ] Auto set finds the probe compensation signal, and how long it takes
- [ ] Auto range: goes off on the Rigol after a few captures; on the Siglents too?

### Run 76 (2026-12-12): the Rigol and the Hameg (nobody here has one)
For the owners, 0.6.5 with the log on, CH1 on the probe compensation signal.
- [ ] Rigol DS1104Z: **Search the LAN** and the address alone both open port 5555; it
      captures for minutes in Auto, Normal and Single, with the level in the signal and
      off it; Force
- [ ] Rigol, trigger level moved to the top and the bottom: it stops at 5 divisions from the
      centre, and nothing stalls; the same over `scpi:vxi11:<address>:inst0`
- [ ] Rigol, trigger on CH2 with CH2 switched off in the program: still triggers
- [ ] Rigol at 100 ms/div and slower, forced: the trace is at the right place, or the log's
      "samples of 1200" line says what came
- [ ] Rigol: pulling the network cable and putting it back; the program goes on
- [ ] Hameg: connects and captures at all; volts, time, trigger level and place agree with
      the scope's screen; Auto, Normal, Single, Force; a recognised probe
- [ ] Hameg: the log's "counts the other way" line, if there is one, and its first
      `at the start:` lines (what the model does not know)
- [ ] `scope-info.sh --signal` or `scope-info.ps1 -Signal` (version 4) from both owners

### Run 75 (2026-12-11): the Siglents, corrected from the logs (nobody here has one)
For the owners, 0.6.5 with the log on, CH1 on the probe compensation signal.
- [ ] SDS1104X-E, SDS1204X-E: keeps capturing for minutes, in Auto with the level in the
      signal and off it, and in Normal and Single; Force
- [ ] The trigger level on the scope's screen is where the program has it, with the
      scope's probe factor at 10X and at 1X
- [ ] Trigger position at a quarter and three quarters: the edge is there after a few
      captures (the log says whether the delay was "as taken" or "turned")
- [ ] Volts and time agree with the scope's screen, also with the position moved
- [ ] Both channels off in the program: one stays on, nothing stalls
- [ ] SDS2504X Plus and HD models: the same; HD ones show more than 8 bits
- [ ] `scope-info.sh --signal` (version 3) sent back; `scope-info.ps1 -Signal` runs at all
      on Windows
- [ ] The window's message when the scope has a probe factor of its own, by eye

### Run 74 (2026-12-11): the newer Siglents (nobody here has one)
All of this is for the owners, with the log on.
- [ ] SDS2504X Plus, SDS814X HD (and any other newer model): connects, CH1 and CH2; volts,
      time and trigger place agree with the scope's own screen
- [ ] Moving the trigger position goes the right way (`:TIMebase:DELay`'s sign is a guess)
- [ ] The offset's sign and size, with a position well off the middle
- [ ] The depth went to 10k, or what the log says the scope did not take
- [ ] Single and Force; whether `FTRIG` ends in `Stop` by itself
- [ ] How long a capture takes; whether less than 50 ms between commands loses any
- [ ] SDS2104X (old set, a guess): the same as for the SDS1000X-E
- [ ] The question about the log, by eye, the first time one is connected

### Run 73 (2026-12-11): other makes' scopes (nobody here has one)
Nothing was tried on a real instrument; all of this is for the owners, with the log on.
- [ ] Each make: found by **Search the LAN** and by its address, connects, shows CH1
      and CH2; volts, time and trigger place agree with the scope's own screen
- [ ] Ranges, offset, coupling, timebase, trigger level, slope and position follow
- [ ] Rigol: only the port that answers is offered (no 5025)
- [ ] Hameg: moving the trigger position goes the right way (`TIMebase:POSition` is a
      guess); an HZ355 probe recognised by the scope reads right
- [ ] Rigol and Hameg: how soon `STOP` is said after arming, and whether Auto's forced
      capture comes
- [ ] **Settings → Scope connection**: the log switch and the path under it, by eye

### Run 72 (2026-12-11): movable text on the graphs
The user had it merged (2026-12-11); which of these were tried was not said.
- [ ] Drag the boxes: cursor ΔT and ΔV, reference differences, decoder status, zoom and
      XY titles, the spectrum's title, marker, quality, cursor, channel and pointer boxes,
      the spectrogram's readout. A double click puts one back; nothing under it moves
- [ ] Split screen, stacked and side by side: a moved box stays in its pane
- [ ] **Put all text back** in each graph's popup; the places still there after a restart
- [ ] Cursors in the zoom window: time and level, dragged there, with the zoomed area
      also zoomed in height
- [ ] **Settings → Appearance → Look**: the two switches; **Tools → Measurements** and
      **Scrollback strip**
- [ ] Fixed in place, as you chose: channel scales, time/div, time, capture number, DEMO
      and warning tags, axis labels (also the scrollback strip's two times, the
      spectrogram's and the eye diagram's). Anything of these you want to move after all?

### Run 71 (2026-12-11): an icon rail of your own
The user had it merged (2026-12-11); which of these were tried was not said. Close other
OWNO Scope windows first. No scope was plugged in: seen here with the demo signal, in pictures and
automated tests.
- [ ] **Settings → Appearance → Icon rail**: drag entries up and down (also past the
      bottom of the list: does it scroll along?), the arrows, **×**, **+**, a separator,
      **Standard rail**; the rail still yours after a restart
- [ ] Put on the rail **Run**, **Single**, **Force**, **Auto set**, **Export** (its list
      opens beside the icon), a few of Open and Save, **Settings**: each does what the
      button or menu item does
- [ ] A layout saved with your rail, loaded again; **Reset UI** brings the standard one
- [ ] The **Tools** menu's groups and the new icons (gear, Mask test, Trigger hunt,
      Decoded log, Power, Search): to your liking?
- [ ] **Readout at the pointer** in the scope screen's settings popup switches it
- [ ] The Icon rail tab in German or French: names cut short show whole on hovering
- [ ] The window of its own: is **Standard rail** visible without scrolling?

### Run 70 (2026-12-10): panels that look alike
The user had it merged (2026-12-10); which of these were tried was not said. Seen here
only in pictures of the demo signal (dark, light, German), not on the scope.
- [ ] Zoom window, spectrum and XY plot: edges in line with the scope screen, the settings
      icon in the same place, and **×** closes each
- [ ] **×** on the measurements and on the scrollback strip; the tool rail's icons bring
      them back
- [ ] The spectrum's axis numbers, now inside the graph: still readable with the phases,
      the logarithmic axis, linear scale and cursors, and with all three graphs open
- [ ] Dragging the borders between the graphs; the strip's drag and wheel
- [ ] A window as small as 900×560

### Run 69 (2026-12-10): the right panel
The user had it merged (2026-12-10); which of these were tried was not said. Close other
OWNO Scope windows first.
- [ ] Channel cards: the arrow under either folds and unfolds both; still folded after a
      restart; coupling reads AC, DC, GND
- [ ] Fold Timebase and Trigger; are the lines enough? Still folded after a restart
- [ ] **ƒ** and **01/10** on the screen: open both, drag them aside, set thresholds and
      cursors while watching; **×** and the icon close; the place is kept after a restart;
      the icons are lit while math, cursors or Decode are on
- [ ] Switch Decode off, then **Decode settings** in the software trigger and in Search
      (from the Search window the main window should come to the front: Wayland may not
      allow that)
- [ ] The arrow on the panel's edge, both ways; dragging the edge still resizes
- [ ] A window as small as 900×560, and the German or French interface

### Run 68 (2026-12-10): every setting in one place
The user found the run OK and had it merged (2026-12-10); which of these were tried was
not said. Close other OWNO Scope windows first.
- [ ] Preferences: parts of the window, the dark screen switch; no Scrollback section,
      no Tools > Show
- [ ] The sliders button on the scrollback strip; Keep = Nothing and back; hide the strip,
      then Tools > Scrollback settings. In roll mode with "Captures only" the notice's
      button opens the same
- [ ] XY view: its own traces, grid, colour, persistence; the screen's stay
- [ ] Spectrogram on the other channel than the spectrum; its popup. Bode's popup in all
      three ways, with a sweep on the generator
- [ ] Software trigger and Search on "Protocol": the decoder's name and "Decode
      settings"
- [ ] Save layout, change things, Reset UI, Load layout. Save setup, Reset setup, Load
      setup. An old setup file of yours changes the measurement and not the look

### Run 67 (2026-12-10): another computer's scope, and the FFT of the math trace
Done here: both in the automated tests; one program driving a second one's demo signal
over TCP, here and from an Ubuntu 26.04 test machine (a trigger level set from it showed
on the server); the client's window connected at 39 captures a second.
- [x] With the real scope on the server: it works (by the user, 2026-12-10; which of the
      settings below were tried was not said). The steps: close every OWNO Scope window, run
      `ownoscope --scpi 5025 --allow-network` on the computer with the scope, and type
      its address into the source box on a second computer. Try ranges, timebase (also
      500 ms/div), trigger types, Single, Force, inversion and probe on each side, and
      unplugging the scope. Both need 0.6.2.
- [ ] FFT of CH1 − CH2 and CH1 × CH2 with the generator on both inputs.

### GND coupling (2026-12-10)
- [x] In the window: GND is a flat line on the zero marker on both channels, below and
      above 5 ms/div, and AC and DC come back as before. (By the user, 2026-12-10.)

### Run 66 (2026-12-09)
- [ ] The macOS **Window** menu, on a Mac (built and type-checked for aarch64-apple-darwin
      only): is it in the menu bar next to the app's, does it list the main window and the
      open views (also a minimized one), and does choosing one bring it forward? Does
      Minimize (Cmd+M) work?
- [ ] The Trigger hunt window by hand (dark, light, German, French): Start, the progress
      line, Stop, "Until caught", a holdoff list; leave it running for an hour on a real
      intermittent fault and see whether it catches it.
- [ ] The Decoded log window by hand (dark, light, German, French): the controls, a
      live list with the generator's NMEA sentences (`clear`, `uart 1 9600 8N1 <hex>`,
      `run period=500ms`), the filter box, Stop and a second log in a new file.
- [ ] The Decoded log with a real GPS receiver (4800 and 9600 baud, 3.3 V logic; an
      RS-232 level needs the idle level Low) over an hour or more: any missing or
      partial sentences, the file's size, the computer kept awake.
- [ ] `--log-decoded` stopped with Ctrl-C: the file's last lines are there.
- [ ] High resolution with a chosen mean (Mean of 64, 200) on a real noisy signal: do the
      noise and the readout (≈ bits, rate) match the screen?

### Identify (2026-12-09)
- [ ] The Identify button on real signals: the generator's UART, I2C, CAN, LIN, pulse
      trains and sines; a real bus from a board (UART of an Arduino, I2C of a sensor,
      SPI of a display). Is the name right, and does Apply give a readable decoding?
- [ ] The pulse-width triggers Identify offers (missing pulse, narrow pulse, 1-Wire reset, LIN break): do they catch the thing on the scope? Not tried on the scope.
- [ ] Two probes on the same bus line, or one input open: what does it say?
- [ ] Preferences → Run and auto set → "Auto set also identifies the signals": the
      window opens when auto set is done, and not when the switch is off.
- [ ] The window dark and light, in German and French.

### Jitter breakdown (2026-12-09)
- [ ] The "Breakdown" tab in the window, dark and light, narrow too: the controls, the
      card and all four charts; type an intended duty and a bit rate.
- [ ] A clock of your own (a crystal oscillator): what floor does it show at several
      time bases?
- [ ] A signal with interference you know (next to a switching supply): is the tone at
      the supply's rate?
- [ ] Plain generator data claimed a data-dependent part of 9 to 12 ns (2026-12-09). It
      is not known whether the generator's player really does that: try a clean serial
      source.

<!-- added per feature below -->

### No period of an unsteady signal (run 63, 2026-12-08)
Tried: automated tests, bench "no period of serial data", auto set simulated on serial
data, bursts and two tones. Still to do by hand:
- [ ] A noisy or weak signal from a real circuit: the frequency is there when the trace
      looks steady, and does not blink in and out
- [ ] Auto set on a serial line: a timebase that shows the data, "Set up for the signal"

### Auto ranging (run 65, 2026-12-08)
Tried: simulated converter (`crates/core/src/autorange/sim.rs`), the eight
`--bench "auto ranging"` cases with the generator's waves (results under "Run 65"). This
replaces the checks of run 62. Still to do by hand, in the window:
- [ ] **Auto** on, a signal from a real source turned down and up by hand: the range
      follows within about 3 s, the position does not wander, no going back and forth
- [ ] A probe really pulled off a circuit and put back (the generator can only let its pin
      float, which the probe then holds quiet): one move to a fine range, position kept,
      and the right range again on return
- [ ] Mains hum on an open probe tip, at 200 µs/div and at 5 ms/div: it comes to rest
- [ ] Turn volts/div, drag the position, drag the level, press Auto set: the matching
      "Auto" or "Keep on the signal" switches off, and stays off
- [ ] Stop and Run with Auto on: nothing changes if the signal has not
- [ ] A slow signal (2 Hz), and a signal of a few tens of millivolts

### Run 65: the results (2026-12-08, on the scope)
Eight `--bench "auto ranging"` cases (about 227 s together), with the generator's `wave`,
`ramp` and `float`: coarse, overload, steady, turned down, quiet, return, pickup,
position and level. "Settled" there is: within 3 s, and nothing changes for 4 s after.
- First 20-round attempt: stopped in round 15. "pickup" still changed after 3.3 s: a
  closer look that clipped was no longer treated as a look. Fixed, with a test
- Second attempt: stopped in round 12. "overload" took 4.2 s, CH2 going 1, 2, 1 V/div.
  One odd capture had chosen the range (inferred from the log; the cause of the odd
  capture, perhaps the other channel's relay, is not confirmed). Fixed, with a test
- Third attempt: 20 of 20 rounds, 160 of 160 cases. Whole bench on the same program:
  174 of 174 in 789 s
- Simulated converter: every scenario passes with its fixed noise seed. With 30 other
  seeds, under 1 % of starts settled later than 3 s or took one step back, all of them
  mains pickup of 40 to 100 mV or a swing about the "no signal" value
- Not tried: the window by hand ("Your tests", "Auto ranging")

### Run 65, step 2: why auto ranging does what it does (2026-12-08, on the scope)
`OWNOSCOPE_AUTORANGE_LOG=1` makes the window and the bench say why, on standard error.
Bench "auto ranging" alone: 1 of 8 passed. "Quiet inputs" failed at [7, 7] (5 runs,
148 to 184 changes), at [0, 2] with 10 changes and at [0, 0] with 42. Also, with a
throwaway case: a square from each of the 10 ranges, a sine turned down and up in 6 dB
steps, a slow square.

Found:
- **Noise is a signal at 1 V/div and coarser.** One converter step is 40 mV there, over
  the 30 mV threshold. "Keep on the signal" moves the level after that noise, between
  two values a few times a second
- **Every move of the level empties what was seen** (suspect 3, real), so the range never
  gets finer: [7, 7]. With fewer level moves it gets there, but the count of changes
  fails the case ([0, 2], [0, 0])
- **Overshoot** (suspect 5, real): from 100 mV/div a 3.3 V square goes to 0.5, 5, then
  1 V/div; from 5 mV/div it took 3.6 s
- **A slow square** (1 and 0.5 Hz at 200 µs/div): the level jumps between the low part,
  the high part and the middle (39 and 42 changes in 12 s)
- Going finer on noise moves the position (CH2 from -3.40 to -1.05 divisions), which
  then stays
- A sine around 1.65 V turned down stays at 0.5 V/div: at a finer range the position knob
  (±4 divisions) cannot bring it on screen. A limit, not a fault; auto range asks again
  every 1.2 s and gets the same range
- Turned up again, CH1 ended at 1 V/div and CH2 at 0.5 V/div for the same signal
  (6.4 divisions, within the band)

Not seen: suspect 1 (pickup looping at the finest range: needs the generator's hum of
step 4), 2 (a capture over 30 mV restarting the quiet wait), 4 (a position moved by
clipped extremes), 6 (a slow signal zoomed in: the moving level may have hidden it).
Not tried in the window by hand.

### Release 0.6.0 (2026-12-07)
- [ ] macOS: the 0.6.0 `.zip` starts and reads the scope
- [ ] The new-version notice from a 0.5.1 build, and the one-liner updating to 0.6.0

### Run 61: the pin's place, the rail's two parts, Run starting in Auto (2026-12-07)
Tried: automated tests (Run from Stop gives Auto, Stop and Single leave the mode, the
switch off keeps Single); pictures of the rail and of Preferences → Run and auto set.
Still to do by hand:
- [ ] A view in its own window (trend, Bode plot, logger…): the pin at the top right
      sits on the first card without covering anything, and still works (X11, macOS,
      Windows; greyed on Wayland)
- [ ] The film strip and table icons in the rail hide and show the strip and the
      measurements, lit while shown
- [ ] With the scope: Normal mode, Stop, then Run (button and space bar): Auto, traces
      come with no signal; with the switch off Run keeps Normal; Single still takes one
      capture

### What the window shows, the wheel, moving about the history (run 60, 2026-12-07)
Tried: automated tests for each item (the window with every part hidden; the three
choices of what the scrollback keeps, Nothing putting nothing on the timeline; the roll
notice; wheel events with Shift and Ctrl; the scrollback keys; the pin). On the scope the
bench cases "scrollback", "roll" (5), "roll triggers" and "gapless recording" passed
(the full bench was not run). Still to do by hand:
- [ ] Preferences → Parts of the window: hide each part, then all; the screen takes the
      room, nothing overlaps; Tools → Show brings them back
- [ ] Preferences → Scrollback → Keep: **Nothing** with the scope: the strip goes, memory
      in use drops to 0 MB, mask test and logger still count; **Captures only** at
      1 s/div in Auto: the line above the strip, and **Keep everything** works
- [ ] A real mouse: Shift+wheel over each trace changes that channel's V/div; Ctrl+wheel
      moves the trigger point; on a touchpad the steps are not too fast. On macOS
      Shift+wheel (the system turns it sideways) and ⌘+wheel
- [ ] Keys while looking back: End, PgUp/PgDn, Shift+PgUp/PgDn at 5 ms/div (a continuous
      trace: a screen's width) and at 200 µs/div (captures), Home and Esc; Esc with a
      menu open only closes the menu
- [ ] The pin of a view's own window on macOS, Windows or an X11 desktop (here, on
      Wayland, it is greyed with its tooltip); also after a restart

### USBTMC in the source picker and backlog items (run 59, 2026-12-07)
Tried: tests with made-up USB descriptors and answers (the list's labels, "no
driver", order); the window with nothing USBTMC plugged in (nothing new listed).
"probe corners" (bench): edges cut off at the record's ends are left out, the bench
judges the samples on the screen as the window does: 10 of 10 passed alone (2 of 10
failed in run 50); a failing capture is kept as `shots/bench/<case>-<time>.csv`.
Peak detect timing: cause found on the scope (the pair at a falling edge read −0.32 V,
then 1.68 V, just over the middle at 1.64 V: an extra rising edge); new bench case
"peak detect timing" (100 kHz, 30 % and 50 %, 10 µs/div) failed 3 of 3 before, passed
5 of 5 after; "auto set", "square" and "pulse" cases all passed.
Noise floor line: tests (ten times the noise is 20 dB higher, the tone's size does not
move it); a picture with the demo signal.
Decoder labels: tests of the three forms; a picture of the demo's I2C as text.
Scrollback zoom: the app's scrollback test zooms on a stretch (strip's span and place,
at least a screen, gone after Back to live); the drag itself not tried.
Pass/fail over SCPI (`:MASK:CREate`, `STATe`, `RESult?`, `COUNt?`, `CLEar`): a test with
the demo signal; on the scope through `--scpi` and `--scpi-query` with the generator
(1 kHz passed, 1.3 kHz failed, counts and clearing right); new bench case "scpi pass
fail" passed 3 of 3 alone, but failed in the full bench (165 of 166 passed; the rest
all passed, "probe corners" and "peak detect timing" included): good single shots
failed now and then 0.2 µs after the trigger, where the 1 kHz square's overshoot was
caught by a sample (3.47 and 3.66 V against 3.35 V). The mask makes no mistake there:
the case's mask now has a division of room, 8 of 8 passed after "scpi over tcp"; the
manual advises more room on ringing edges. `:MASK:CREate` now also waits for a
triggered capture.
Still unverified, for want of an instrument:
- [ ] A USBTMC instrument plugged in while the window is open: within a second it is
      in Preferences → Scope connection's list as maker and model (with Linux's
      `usbtmc` driver loaded, by its USB name, as the driver is not displaced to ask
      it), marked "no driver"; `/dev/usbtmc0` stays usable meanwhile
- [ ] Decode → Labels on the generator's UART ("Hello!") and I2C: Hex, Text and Both
      read as expected, and the boxes are wide enough for "41 A" at the usual timebase
- [ ] Scrollback strip: Shift+drag and right-button drag across it pick a stretch
      (drawn while dragging); on release the strip shows only it and the list names its
      length; plain dragging still scrubs; the wheel or picking 10 s goes back
- [ ] Spectrum → Noise floor line on the scope with the generator's sine: the line lies
      on the grass between the harmonics, and drops to the scope's own noise when the
      generator is switched off

### A steadier and handier window (run 58, 2026-12-07)
Tried: tests (keys, translations, the inspector's width), pictures with the demo
signal and the scope (status pill, jitter and trend windows, logarithmic spectrum).
Still to be looked at by hand:
- [ ] The status pill and the time chips at the top right of the screen stay put while
      the scope runs, stops, waits for the trigger and while scrolling back
- [ ] Drop-down arrows: the arrow part of a typed box (Probe, volts/div) is easy to hit
      and lights in the accent colour; the arrow of the other drop-downs lights too
- [ ] Preferences → Appearance → Sliders "Half speed" and "Fine": the position and
      level sliders move slower than the pointer; is "Fine" fine enough?
- [ ] Dragging the offset and trigger markers on the screen steps by 0.1 division
- [ ] The level button: 50 %, 0 %, −50 % in turn on a square from the generator; the
      meaning chosen (per cent of the half swing from the middle) is what was wanted
- [ ] Ctrl+PgUp / PgDn, Ctrl+1 / 2, Ctrl+← → on the scope; on macOS with ⌘
- [ ] The counter lines in the jitter and trend windows with the generator's square
      at a timebase with several periods on screen
- [ ] Spectrum: the logarithmic axis on a sweep; the quality box dragged aside, kept
      after a restart, a double click puts it back

### Scopes on the network from the window (run 57, 2026-12-07)
Tried: see the table above. Still unverified, for want of an instrument on the LAN:
- [ ] Preferences → Scope connection → Search the LAN with a real LXI instrument on
      the network: it is listed (marked "no driver" unless it is the mock), and
      picking it says that there is no driver for it
- [ ] Optional: the mock on another computer of the LAN (`--mock-scpi-scope
      --allow-network`, as root for VXI-11), its address typed into the box here; pull
      the network cable while it captures and put it back: the status says so and it
      comes back by itself

### The mock SCPI scope (run 56, 2026-12-07)
Tried: everything in the automated tests and over the test machine's network (see the
table above). For development only; nothing for users to test. Seen and left for
run 57 (TODO.md): the window works out time from the rate its own timebase asked for,
not the one the scope took, and shows a 1000-sample record over a fifth of the screen.
- [ ] Optional, on a real LAN: `cargo build --release --features mock`, then on one
      computer `ownoscope --mock-scpi-scope --allow-network` (as root for VXI-11's
      port 111) and on another `ownoscope --probe scpi:tcp:<host>:5025` and
      `--probe scpi:vxi11:<host>:inst0`

### USBTMC (run 55, 2026-12-07)
Tried: the protocol against a simulated instrument in the automated tests (headers
as the class lays them out, answers in pieces at 64- and 512-byte packets, messages
over 64 KiB, an old answer and an empty transfer passed over, a held answer aborted,
a stall cleared, device clear, the status byte with and without an interrupt endpoint,
unplugging and opening again); `--list-devices` on this computer (no USBTMC device
here, none listed); `--scpi-query scpi:usbtmc:1ab1:04ce` and a VISA `USB0::…::INSTR`
name with nothing plugged in (a clear message); type checks for Windows, macOS and
FreeBSD. Still unverified, for want of an instrument (none here, user 2026-12-06):
- [ ] A real USBTMC instrument on Linux with a udev rule (docs/installation.md):
      `ownoscope --list-devices` lists it with its serial number;
      `ownoscope --scpi-query <its connection string> "*IDN?" "SYST:ERR?"` answers,
      also a long block (a scope's waveform query); `/dev/usbtmc0` is gone while the
      program holds it and comes back after plugging in again
- [ ] The same instrument through the kernel's driver: `--scpi-query /dev/usbtmc0 "*IDN?"`
- [ ] Unplug it during a long query and plug it back: the next command opens it again
- [ ] On macOS (nothing to install) and on Windows with WinUSB (Zadig)

### VXI-11, HiSLIP and finding instruments on the LAN (run 54, 2026-12-06)
Tried: both protocols against small servers in the automated tests (messages in
pieces, blocks, timeouts, device clear, status byte, dropped connections opened again,
the VXI-11 broadcast, the LXI page, `*IDN?` for a name); mDNS against an announcement
on this computer (`cargo test -p ownoscope-instruments -- --ignored lan`, passes);
`--list-devices --network` on this LAN (nothing answers, 3 s); `--scpi-query` with
`TCPIP0::127.0.0.1::5099::SOCKET` against `--scpi --demo`. Still unverified, for want
of the instruments:
- [ ] A real VXI-11 instrument: `ownoscope --scpi-query scpi:vxi11:<host> "*IDN?"
      "SYST:ERR?"`, and a long block (a scope's waveform query)
- [ ] A real HiSLIP instrument: the same with `scpi:hislip:<host>`
- [ ] `ownoscope --list-devices --network` with an LXI instrument on the LAN: it should
      be listed with maker and model, once for each of its transports

### SCPI client, raw socket and serial line (run 53, 2026-12-06)
Tried: our own SCPI server and `--scpi-query`, on this computer and between this
computer and an Ubuntu 26.04 test machine both ways; the test generator on the new
serial link (`--siggen`, the bench). Still unverified, for want of the instruments:
- [ ] A real SCPI instrument on the LAN: `ownoscope --scpi-query <its address> "*IDN?"
      "SYST:ERR?"`; pull its network cable during a long query and plug it back: the
      next command should open the connection again
- [ ] A SCPI instrument on a serial line (`/dev/ttyUSB0:9600` or its speed)
- [ ] The Siglent SDG and the JDS6600 as a Bode sweep's source (as before run 53, only
      tried against fakes)

### The core's API (run 51, 2026-12-06)
Tried: tests (every setting is a change of its own, the window's diff turns one
setup into another, events go to everyone but the sender, `Core::another`, a window
taking over what its SCPI server set, single shots ended by the core), the replay of
the recorded sessions, `--autoset --demo`, the window on the demo and on the scope,
and the bench. Still to be tried by hand:
- **Remote control with the window open:** Preferences → Remote control on, then
  from another terminal `printf ':TIM:SCAL 2ms;:SINGle\n' | nc localhost 5025`: the
  window shows 2 ms/div, takes one capture and shows Run (stopped). `:RUN` starts it
  again. A capture opened from a file stays open while a single shot started in
  the window ends (before, the server's stop closed it).
- **Single while minimised:** press Single, minimise the window before the trigger
  comes, then feed a trigger: on restoring, the capture is there and the window shows
  stopped.
- **Mask test:** make a mask, start the test with "Stop on a failure" and "Beep",
  then change the signal: it stops on the failed capture as before; the toggles,
  Reset counts and Remove the mask still work.
- **Logger and charge counting:** a log with a gate (cursors) still logs only the
  gated stretch; charge counting starts, pauses with its window closed and
  stopped, and Zero and Clear work.

### Finding devices (run 50, 2026-12-06)
Tried: tests (the registry with a fake driver, connection strings, the old saved
source values), `--list-devices`, `--probe`, `--probe demo` and `--probe` with a wrong
serial on the scope, the window opening the scope pinned by its serial, the firmware
dialog in a picture, auto set and the bench. Still to be tried by hand:
- **Plugging in:** Auto without the scope (demo), then plug it in: the scope should
  take over at once now (before: up to 1.5 s plus opening); unplug it: the demo comes
  back. The same with Scope only ("Looking for the scope…").
- **Busy:** with OWON's program holding the scope, OWNO Scope shows the error; once
  OWON's program is closed it opens the scope within about 1.5 s, with no replugging.
- **Firmware:** with the cached image renamed away, unplug and plug in the scope: the
  dialog names `VDS1022_FPGAV5_gaoyun.bin` and raw.githubusercontent.com/florentbr/
  OWON-VDS1022; Download opens the scope. `--probe --download-firmware` does the same
  without the window.
- **Your settings carried over:** the choice made before (Auto, Scope only, Demo or
  Sound input) is still selected after the update.
- **Pinning:** Preferences → Scope connection → Scope only, then pick
  `owon-vds:usb:<serial>` in the list below; after a restart that scope opens. (A
  second VDS1022 to see it ignored is not at hand.)

### The demo signal and the sound input as devices (run 49, 2026-12-06)
Tried: tests, demo screenshots, the bench. Tried by hand by the user (2026-12-06), all
fine, including the ×10 probe on the demo, which stays:
- **Sound input** with a real microphone or line input: triggered and roll mode show
  the signal as before; with no recorder installed the status says why and it is
  tried again every 1.5 s.
- **Auto source**: start without the scope (demo), then plug it in: the scope takes
  over within a few seconds; unplug it: the demo comes back.
- **Demo with Probe ×10**: now shows 33 V for the 3.3 V square (as a scope would);
  decide whether that is wanted.

### The capture thread on `Scope` (run 48, 2026-12-06)
Tried: Normal, Single, Auto, roll, scrollback and recording through the recorded
sessions; the bench; auto set and the window on the scope. Still to be tried by hand:
- **Firmware:** unplug the scope (it forgets its FPGA image) and plug it in again: it
  opens with the cached image. With the cached image renamed away, the window asks
  for it, and after the download the scope opens without replugging. An image file
  chosen in the settings is now checked against OWON's size and SHA-256: a different
  file is refused (before, it was uploaded unchecked).
- **Calibration from the window** (inputs disconnected; not run by Claude): the zero
  calibration and "back to the factory values" give the same messages as before; the
  gain from a known voltage now says how far the worst range was off, before and
  after, with each range in the log.
- **Force, then Stop** in Normal with nothing triggering: Run again brings no capture
  until a trigger.

### Linear traces and sample marks (run 42, 2026-12-06)
Checked by unit and headless tests (a step overshoots with Sin(x)/x, not with Linear or
peak detect; the old "dots" setting is carried over) and in demo pictures (the popup in
English and German). No bench case: only the drawing changed.
On the scope (pictures, `square 1 1M` and `100k`): at 100 ns/div **Sin(x)/x** draws a dip
before each edge with no mark in it, **Linear** none, and the overshoot after the edge is
in the samples; **Dots** as before; a peak-detect capture zoomed ×200 is straight lines,
the same in sample mode is curved; marks readable on dark and light screens. Settings
stored by 0.5.1 with Dots load as Dots (read through the program's loading code).
Marks: size and spacing (from 8 points apart) found fine by the user on 2026-12-06.

### Searching decoded frames (run 41, 2026-12-05)
The whole bench after the run: 164 of 164.
Checked by unit and headless tests (UART over parts, back to back and with idle time;
every decoder's rows drawn; the protocol trigger's tests) and on the scope by `--bench
"frame search"` (byte 5A 21 times in 4 s of continuous recording; I2C write to 0x50 in
captures). A capture the scope triggered within a transfer holds no address, which the
case allows for.
- [ ] By hand: **Decoded frame** in Search, then N / Shift N; the match marked on the
      screen where the decoder shows it
- [ ] **Errors** with a signal that has some (`uart ... fault=parity` on the generator)
- [ ] A long recording of a real bus (I2C, CAN) searched: nothing missed at the seams?

### One store for looking back (run 40, 2026-12-05)
The whole bench after the run: 163 of 163.
Checked by unit and headless tests (marks cut out of the samples, memory, roll mode,
stepping, playing, series saved and opened, mask failures, search over stretches and
captures), seen in pictures with the demo, and on the scope by `--bench` "timeline
search" (21 short pulses in 4 s of continuous recording, 200 ms apart), "capture
history", "scrollback", "search" and "mask test".
- [ ] By hand: drag the strip, click on captures (faster than 5 ms/div), step with PgUp /
      PgDn, Play; stepping in roll mode with a Normal trigger
- [ ] Preferences → Scrollback off: the strip holds captures only, and the multi port
      gives trigger pulses again at 5 ms/div and slower (needs a second look at the port)
- [ ] **Save series…** (both ranges) and **Open series…**, then Run
- [ ] A long recording: leave it running until 256 MB are full (about 20 min at 100 kS/s),
      then once with 2 GB. Is the window still quick? Search **Everything** then: how long
      does it take, and do progress and Cancel behave?
- [ ] The mask test: failures red on the strip, **Look at the failures** steps through them
- [ ] A narrow window: the strip's buttons wrap

### Charge counting (run 39, 2026-12-05)
The whole bench after the run: 161 of 162; "probe corners" failed once with "Too few
samples between edges" and passed 3 of 3 alone.
Unit tests, a headless test on the demo (captures and every sample), and `--bench
"charge count"` on the scope: 164.4 mA every sample, 164.0 mA from captures (67 % of the
time seen), 165 mA expected, with 10 Ω entered and no real shunt.
- [ ] A real shunt and load against a meter (current, and mAh over ten minutes or so)
- [ ] A battery discharge over hours: curve, **Save CSV…**, the computer stays awake
- [ ] **Zero** with the load disconnected, at a small V/div; does the count then stand
      still?

### Split screen (run 39, 2026-12-05)
Checked by unit and headless tests (layout; drawing with phosphor, persistence, decoding
and cursors; dragging zero marker, trigger level, voltage cursor and a zoom area in the
panes with simulated input) and seen in pictures, with the demo and the scope.
- [ ] By hand: **Split** in the screen settings; drag the markers, levels, trigger
      position and cursors in both layouts; draw a mask zone in a pane
- [ ] Side by side in a narrow window: do the labels along the top stay readable?

### Quadrature, PS/2, Wiegand, VCD and sigrok export (run 38, 2026-12-04)
Checked by unit and headless tests, and against `sigrok-cli` 0.7.2 on made-up signals
(`cargo test sigrok -- --ignored`): UART, I2C, SPI from the demo; PS/2 (device to host),
Wiegand 26, Modbus RTU and MIDI. sigrok's PS/2 decoder reports a frame only at the next
clock edge and reads that next frame a bit late. **The bench was not run** (a window of
the program held the scope).
- [ ] `./target/release/ownoscope --bench quadrature`, `ps2`, `wiegand` (played by the
      generator), then the whole bench (see run 37 below)
- [ ] A real encoder, keyboard or mouse, or card reader, if there is one (PS/2 and
      Wiegand are 5 V: ×1 probes are fine)
- [ ] Export a capture as VCD and open it in GTKWave; as `.sr` and open it in PulseView

### Thresholds, message layers, one drag handle (run 37, 2026-12-04)
Checked by unit and headless tests and a demo screenshot. **The bench was not run**: a
window of the program held the scope.
- [ ] `./target/release/ownoscope --bench` with the generator wired up: the new
      thresholds touch every decoder, auto set, auto ranging and search, and there are
      new cases "modbus rtu", "modbus ascii", "nmea", "at commands" and "midi"
- [ ] A signal with real spikes (a relay or motor nearby, a long ground lead): decoding,
      auto set and "50 %" put the threshold and level on the signal
- [ ] Drag the side panel's border and a border between two graphs: the same short green
      handle on both, and no long white line
- [ ] A real Modbus, NMEA, AT or MIDI source, if there is one

### Always-on scrollback (run 36, 2026-12-04)
Reading without gaps is checked on the scope by the bench case "scrollback". The window
was only pictured and driven by tests, not used by a person.
- [ ] Drag along the strip with the mouse while a signal runs: whether it feels right
      (a click or drag jumps to that moment; the strip stands still meanwhile), the wheel
      (zooms the strip; sideways moves it), ◀ ▶, "Back to live"
- [ ] Whether the strip takes too much height (about 75 points), especially in a small
      window, and whether 10 s is a good span to start with
- [ ] Let it run for 25 minutes at 5 ms/div with both channels: memory stays near 256 MB
      plus the rest, the window stays quick with "All" shown, the oldest leave
- [ ] Normal mode at 5 to 200 ms/div: the trace moves until the first trigger, then holds
      the last capture while the strip goes on. Is that what you meant by "shown also
      while nothing triggers", or should the screen go back to the moving trace after a
      while?
- [ ] Single mode, pulse and slope triggers and a software trigger at 5 ms/div or slower
      with a real signal: they are made by the program there
- [ ] Change time/div and volts/div while looking back
- [ ] Preferences → Scrollback: off (everything as before), on again, Clear
- [ ] Take the manual's pictures of the main window again: they have no strip yet
      (`tools/docshots.py`), and add one of looking back to history-testing.md

### Spectrum fixes, graph heights, persistence (run 35, 2026-12-04)
Tried with the demo signal in tests (simulated clicks and drags) and screenshots; not
with the scope (a window of the program held it) and not by a person. The bench was not
run: capture, trigger, readings, decoding and auto set are unchanged.
All confirmed working by the user on 2026-12-04.
- [x] Marker buttons on a signal with several peaks. You reported that their behaviour
      "seems off" without saying what: fixed are stepping that stopped at the 20th
      strongest peak, the arrows doing nothing with no marker, and "Δ" (now lit while on,
      click again to stop; "R" and "M" no longer on top of each other). If something else
      was meant, say what
- [x] The popups' scroll bar (spectrum, spectrogram, screen): far enough right now?
- [x] Spectrogram window, other channel while the spectrum holds a peak or average: the
      held spectrum starts again
- [x] Drag the borders between screen, zoom window and spectrum with the mouse: easy to
      take hold of, not in the way of the trigger handles; double click; kept after a
      restart
- [x] Persistence "Last 10 captures" without colour: it no longer fades with age (each
      earlier capture is equally faint). Whether that is good enough, and whether it is
      lighter on the processor with the real scope

### 3D spectrogram (run 34, 2026-12-04)
Tried with the demo signal in screenshots and by simulated mouse input in the tests; not
with the scope (a window of the program held it) and not by a person.
- [ ] "3D" in the spectrogram window with a real signal (a square wave whose frequency is
      stepped shows harmonics): whether the surface reads well, also "Within the capture"
- [ ] With the mouse: turning, Shift and right drag, the wheel (the window must not
      scroll), double click, pointing and holding the cursor; also in the window of its
      own, not only inside the main window
- [ ] Whether the direction of dragging and the speed of the wheel feel right, and
      whether time should run the other way (newest is in front)
- [ ] The five colour schemes, the three ways of drawing, logarithmic frequencies, a
      light screen; whether the axis labels stay readable at every angle
- [ ] Take `docs/images/spectrogram-3d.png` again if a real signal makes a better
      picture (`tools/docshots.py spectrogram-3d` uses the demo signal)
- [ ] Take `docs/images/spectrogram.png` again with the scope and generator: it predates
      the "Flat" / "3D" switch and the settings icon (`tools/docshots.py spectrogram`)

### Settings on the views (run 33, 2026-12-04)
Tried by simulated clicks in the tests and in screenshots; not by a person with a mouse.
- [ ] Each icon (screen, reference traces, spectrum, XY, zoom): the popup opens and
      closes, its lists and boxes work, it scrolls where it is long, also at the least
      window size. Whether the spectrum's popup covers too much of the spectrum there
- [ ] Reference traces: "Load…" and "Save…" leave the popup open once the file dialog
      is closed (dialogs cannot be tried in the tests); typing a name
- [ ] Whether the jagged-line icon says "reference traces" to you, and the padding of
      popups, menus and drop-down lists looks right

### The scope screen's settings and digital phosphor (run 32, 2026-12-04)
Tried in screenshots on the scope; fading in motion and the mouse not by a person.
- [ ] The button in the screen's top left corner: the popup opens and closes, the colour
      pickers and the persistence list work inside it, also with the window at its least
      size; the trigger position and channel markers still drag as before
- [ ] Digital phosphor on a live signal: whether the fading looks smooth, whether the
      default decay (0.5 s) and brightness suit, the three colour schemes, a light
      screen, and whether steep edges are visible enough

### Documentation review (run 31, 2026-12-03)
Text only: the update and removal commands for macOS and Windows have not been tried.
- [ ] Read `README.md` and `docs/installation.md` (on GitHub, or as a preview): order,
      length, anything missing; then the new rows in `docs/troubleshooting.md` and
      `docs/about.md`

### Release 0.5.1 (2026-12-05)
- [ ] macOS: the 0.5.1 `.zip` starts and reads the scope

### Release 0.5.0 (2026-12-03)
- [ ] The notice in a window: run `~/.cache/ownoscope-0.4.0-notice/ownoscope` (built from
      `main` before the version was raised), allow the check if asked; a card in the
      corner offers 0.5.0. Delete that folder afterwards
- [ ] macOS: the 0.5.0 `.zip` starts and reads the scope

### Install script (run 30, 2026-12-03)
- [ ] On a desktop: the one-liner; `sudo` asks in the terminal, the
      icon is in the menu, the scope opens after plugging it in again
- [ ] On this computer first delete `~/.local/share/applications/OWNOScope.desktop` (an
      older entry of your own, which the script warns about)
- [ ] Raspberry Pi: the one-liner in place of the ARM `.deb` by hand

### Native packages (run 29, 2026-12-03)
- [ ] On a desktop: install the `.deb` (or `.rpm`); icon in the menu, dock and window;
      the scope opens without further steps.
- [ ] Raspberry Pi: the ARM `.deb` in place of unpacking (see below).

### Packages and icons (run 28, 2026-12-03)
- [ ] Raspberry Pi 4, 64-bit Raspberry Pi OS (in use on 2026-12-03, to be tried later):
      unpack the ARM package; window, speed, udev rule with the scope, file dialogs,
      screen blanking, beeps; `./install-desktop-entry.sh`, then the icon in the menu,
      the task bar and the window
- [ ] GNOME, KDE, Xfce (each that is at hand): after `./install-desktop-entry.sh` the
      icon is in the menu, in the dock or task bar, and on the window (also on the
      windows of the views)
- [ ] macOS: the icon in Finder, in the Dock and in the app switcher
- [ ] Windows: the icon of `ownoscope.exe` in Explorer, in the task bar and on the window

### Crosstalk switch (2026-12-03)
Unit tests only, not tried on the scope.
- [ ] A 1 kHz signal on CH2, CH1 idle: with Preferences → Auto set → "Ignore crosstalk on
      an idle channel" on, auto set triggers on CH2 and leaves CH1 coarse; off, CH1 may
      be magnified and triggered on.

### Small signals (run 26, 2026-12-03)
The ranges from 5 to 50 mV/div have not been compared with each other: the generator's
smallest signal is too large. With a divider of 10 kΩ from a generator output and 100 Ω
to ground (probes ×1, `ownoscope --siggen "square 1 1000"`), about 33 mV reach the input.
- [ ] 10, 20 and 50 mV/div read the same swing within 10 %, and about 33 mV.
- [ ] With 1 kΩ in place of the 10 kΩ (about 0.3 V), 50 and 100 mV/div agree.
- [ ] Auto set finds the 33 mV square (it counts swings from 30 mV).

### Bode sweep (run 25, 2026-12-03)
- [ ] In the Bode window, Sweep with the test generator and **Self-test on both outputs**
      on, square and sine: 0 dB and 0° throughout. Look at the new switch.
- [ ] With the switch off and CH2 on a real filter: the response, with no false
      "no signal on CH2".

### Opening the scope (run 24, 2026-12-03)
- [ ] Close OWON's own program and start OWNO Scope straight away: it connects without
      an error.
- [ ] Start OWNO Scope while OWON's program holds the scope: after a few seconds it says
      the scope is busy.

### Notice of a new version (run 27, 2026-12-02)
Automated: version comparison, reading GitHub's answer, the question, card and
Preferences rows drawing, a setup file not switching the check on. The real request to
GitHub passed (`cargo test github_names -- --ignored`). Screenshots of the question,
the card (made-up version) and the Preferences rows.
- [ ] Start the program: the question comes after two seconds. Answer it, restart: it
      does not come back. Switch it in Preferences → About OWNO Scope, restart, and see
      that it is kept
- [ ] With the check on, "This is the latest version." shows in Preferences; both links
      open in the browser
- [ ] After the next release, start an older build: the card appears and its link opens
      that release
- [ ] The firmware, calibration and self-test dialogs have the new margin and title
      size: look at each

### Demo signals for the windows (2026-12-02)
Without a scope, windows get a demo signal and timebase of their own (`crates/core/src/demo.rs`
`Scene`, `src/app/demo_scene.rs`; table in docs/overview.md). Automated: the counter,
eye, jitter, power, UART, I2C, SPI, mask and search each read their signal; settings
come back and are not saved. Screenshots of the windows on the demo signal.
- [ ] With the scope unplugged: open and close windows in turn, also two at once. Do
      the settings come back? With the scope plugged in, opening a window changes
      nothing.

### Review of run 22 (2026-12-02)
Live readouts keep their width (fixed number of characters in the fixed-width font):
spectrum boxes and pointer, cursor boxes, measurement table and delay line, power, eye,
jitter, counter, trend, Bode, mask, frequency list. Trigger card: Ext/Multi with edges
only, a channel that is off greyed, pulse width and edge time worded out. Drop-downs in
the buttons' font size. Automated: `cargo test`; screenshots on the demo signal.
- [ ] With a live signal, watch the spectrum's peak and pointer boxes, the delay line
      and the power, eye and jitter windows: does anything still move? (Mask counts and
      a counter changing from kHz to MHz can.)
- [ ] Ext/Multi source: the rows below stay the same whatever CH1 and CH2 wait for.

### The other windows on `ui_kit` (run 22, 2026-12-02)
Analysis and tool windows, inspector tabs, preferences, dialogs, device log and
shortcuts. Automated: `cargo test` (382), the inspector's width test included, new
tests for the searchable list and the typed sensitivity. Screenshots on the demo
signal: every window dark, a selection in light, light with dark screen, the other
accents, compact, and 900x560 in German; inspector tabs in English, German and French.
All manual pictures retaken on the scope with the generator. Capture, trigger and
decoding code unchanged; no bench run.
- [ ] With the mouse, in a few windows: the drop-downs (the list of readings in trend
      and search has a search box: type, Enter takes the first), switches by their
      words, chips (Auto, Draw a zone, the logger's traces and readings).
- [ ] Boxes that are typed into and have a list: the math formula, the power window's
      fundamental, a current probe's sensitivity (in the channel's "..." menu).
- [ ] Windows of their own (not inside the main one, as in the pictures): do their
      sizes fit, also when made narrower?
- [ ] The multi port's list and "High" switch, in the Trigger card's "..." menu.
- [ ] German and French: a look over the windows. Readouts built from numbers inside
      them are still English.

### Review fixes to the inspector (2026-12-02)
Channel cards (greyed when off; filter and cut-off on one line; probe ratio and cut-off
typed into their drop-down box or picked from it), acquire and average on the Timebase card, the type on
the Trigger card, Alternate in two columns. Automated: `cargo test` (380), with the
width and click tests brought up to date. Screenshots on the demo signal (English,
French, German). Nothing in capture or trigger code changed; no bench run. The
manual's pictures that show the side panel were retaken with the generator wired up.
- [ ] With the mouse: type a probe ratio and a cut-off into their boxes (Enter takes
      it, Escape does not), pick from their arrows, and the new lists (filter kind,
      acquire, average, the types in Alternate).
- [ ] The channel's name box in the "..." menu: is it aligned now?
- [ ] Are the cards' height and the scroll to the tabs at 1360x820 acceptable now that
      filter and cut-off share a line?

### The fix list (run 21)
Automated: `cargo test` (379), new among them: a drop-down in a "..." menu keeps the
menu open (`ui_kit`), the inspector is never wider than 320 points (all tabs, trigger
kinds, protocols, three languages), the Trigger card's tabs, every source, mode and edge
and the menus worked by clicking through the window
(`the_trigger_card_and_the_menus_work_by_clicking`), pointer readout widths.
On the scope with the generator (2026-12-02): `--bench trigger`, 29 of 29; a sweep over
SCPI, 60 of 60: CH1 and CH2 with edge, pulse and slope, both directions, in Auto, Normal
and Single, each triggered with the expected edge at the trigger point; the unwired
external input (Normal and Single wait); video without a video signal; alternate with
opposite directions on the two channels. Screenshots: demo signal at 1360x820 (English,
German, French) and 900x560.
- [ ] With the mouse: the drop-downs in all three "..." menus (probe correction, filter,
      cut-off, acquire, average, video sync, multi port), the V/div and time/div lists.
- [ ] Is the inspector's new width right, and is a scroll to the tabs acceptable at
      900x560?
- [ ] Trigger card, Software tab: each kind with a real signal; draw zones on the screen.
- [ ] Top bar: Run/Stop does not move its neighbours; **Help** → **Documentation** opens
      the browser.
- [ ] Move the pointer over the screen: the readout keeps its size.
The manual's pictures were all retaken on 2026-12-02 with the generator wired up
(`tools/docshots.py`, now also overview, spectrum, zoom and decoding); saved pictures
ignore the mouse, so no tooltip gets into them.

### Top bar, rail, screen overlay, measurements (run 20)
Automated: `cargo test` (374: drawing the whole window, the mouse drags on the screen's
new geometry, translations). Screenshots on 2026-12-02: demo signal at 1360x820 and
900x560, light theme, pulse trigger with statistics, and the real scope with open inputs
(status pill, "No trigger" on the Trigger card). The generator was not connected, so no
bench run (nothing in capture, trigger or readings changed).
- [ ] Drag the flags at the screen's edges (channel zero on the left, trigger level on
      the right) and the triangle at the top; zoom by dragging an area elsewhere.
- [ ] The two icon menus (Open; Save and export), the Tools menu with Self-test and
      Calibration, and each tile of the rail (XY switches zoom off and back).
- [ ] Rail in a low window (900x560) scrolls with the mouse wheel; it shows no scroll bar.

### New window layout (run 18)
Automated: `every_tab_and_preference_section_draws_in_every_look` (all five tabs, all
preference sections and search, three accents, both densities, scales 80 and 150 %, at
1360x820, 1366x768 and 900x560), the palette contrast test over all eight palettes
(dark and light, four accents), the translation tests. Frame time: `cargo test --release
frame_time -- --ignored --nocapture` gave 0.76 ms per frame on the demo signal
(2026-12-02, Linux; target 1 ms for everything drawn by the window).
- [ ] macOS and Windows: look at the window at 100 % and 200 % (UI scale in Preferences);
      judge whether Inter Medium reads as heavy as the system font. Send screenshots.
- [ ] Phosphor icons on macOS and Windows: top bar, rail, card carets, steppers.
- [ ] A real 1366x768 screen: is the inspector's lower part (tabs) reachable by scrolling,
      is anything cut off at the right edge of the Trigger card.
- [ ] Keyboard only: Tab through the top bar, rail, cards and tabs; the focus ring shows
      on icon buttons and switches; Space/Enter press them.
- [ ] A screen reader (VoiceOver, NVDA, Orca) reads the icon buttons by their tooltip
      text; the switches say "check box" with their state.
- [ ] Preferences: change accent, density and size, restart: they are kept. "Reset the
      window preferences" puts them back. Folder where file dialogs start: used by
      Open, Save CSV, Export, Save setup, Load setup.

### Sources, files and display (run 15)
- [ ] Sound input: choose it, feed the line input or speak into the microphone: both
      channels move, trigger and spectrum work (a 1 kHz tone reads 1 kHz). Switch to
      Auto: the system's microphone light goes out. Try macOS and Windows.
- [ ] Phosphor screen with an oscilloscope music file (WAV): "Replay the record" at ×1
      looks like on a scope; adjust afterglow and brightness. Processor load.
- [ ] Open an .oszi file written here in Oszi Waveform Analyzer (Windows).
- [ ] Edit a capture with the mouse: cut, paste, undo, save, Run.

### Exotic decoders (run 14): real signals
Tried with synthesized signals (most also through the generator) and, on 2026-12-01,
by a temporary test on the sample captures of Oszi Waveform Analyzer (GPL, not kept
here): classic CAN, J1939, CAN FD, K-line, PN532 over I2C and SPI, USB full speed
(937 packets), magnetic stripes (as "Read head") and a smart card session all read
without errors, after fixing the CAN FD rate switch, false USB packet ends and two
smartcard rate faults. A Yamaha remote read as NEC; a Grundig one uses a code that is
not read. What is left is capturing such signals with this scope.
- [ ] USB full speed: ×10 probes on D+ and D− of a device (a cable cut open), 1 µs/div or
      faster, trigger on D+: SOF, tokens and handshakes read with good check sums. A low
      speed mouse or keyboard likewise.
- [ ] CAN FD from a real node or adapter: rates found automatically, check sums good;
      if not, try the sample points. Compare with what the sender says it sent.
- [ ] Infrared: a receiver module (TSOP4838 or similar) with several remotes at
      10 ms/div, Single; check the names against the buttons pressed.
- [ ] Smart card in a reader, probe on the I/O contact (×10), Single with the trigger on
      the reset: answer to reset and PPS.
- [ ] PN532 module with its host over UART, I2C or SPI.
- [ ] Magnetic head (or a reader's F2F output) with a card of your own, roll mode or
      50 ms/div.

### K-line and one-wire links (run 12)
- [ ] One-wire split on a real wire: generator CH1 (GPIO25) — 1 kΩ pull-up to its 3.3 V
      or any open-drain pair; a resistor of 220 to 470 Ω between the two sides, CH1 on
      one side, CH2 on the other. UART "One wire": each side's bytes under its own
      channel, no "stretches from neither end". Repeat with two diodes against each
      other. Check where the threshold (CH1) has to lie.
- [ ] K-line on a vehicle (or a K-line transceiver), ×10 probe, 10 ms/div or slower with
      a diagnostic tool talking: messages and checksums read, requests and replies named.

### Interface languages (run 13)
- [ ] Switch to German and French in File → Settings: read through the side panel, the
      menus and every view; correct odd terms in `assets/lang/de.txt` and `fr.txt` (no
      native speaker has checked them). Look for texts cut off or controls pushed out
      of the side panel (the labels are longer than the English ones).

### Windows drawn by themselves (run 8)
- [ ] Open several views: each follows the signal while visible, and a hidden one
      catches up when uncovered. Buttons and choices in a view act on the main window at
      once (spectrum channel in the spectrogram, "Make mask", a search result).
- [ ] Close each view with the window's own button; open it again.
- [ ] A file dialog from a view (Save CSV in Trend) opens and the program stays alive
      behind it. On macOS and Windows too.
- [ ] Spectrogram: span, start, dragging and the wheel over the picture.

### Saved captures
- [ ] Save CSV on the scope, change timebase and ranges, "Open capture…": the trace,
      scales and readings come back; zoom, cursors, FFT and decoding work on it.
- [ ] Run, Single and Auto set leave the file; the live settings are as before.
- [ ] A file saved with an older version, and a file with only CH2, open readably.
- [ ] A capture saved while a channel was overloaded shows the warning when opened.
- [ ] Quit with a file open and restart: the live settings are back, not the file's.

### Pointer readout
- [ ] Move the mouse over the screen: time and values follow, the box stays readable at
      every edge and corner and does not get in the way of dragging markers and cursors.
- [ ] With time and level cursors the distances match ΔT and Δ when the pointer is on a
      cursor.

### Spectrum
- [ ] Linear scale on a sine from a generator: the peak reads its RMS voltage (use the
      flat top window); axis labels are readable.
- [ ] Cursors: drag F1 and F2 with the mouse; the readings and differences follow; "Put
      on screen" brings them back after changing the span or timebase.
- [ ] "Frequency list" on the probe signal at 2 ms/div or slower: 1, 3, 5 ... kHz with
      falling levels and no side lobes of the window; "Copy" pastes into a spreadsheet.
- [ ] Zoom and FFT with cursors in a 900 x 560 window stay usable.

### Crest and power factor
- [x] "Crest factor" reads about 1.41 on a sine from a generator, 1.0 on a square wave
      around 0 V. (Bench: 1.47 and 1.08, with distortion, noise and overshoot.)
- [ ] "Power factor" with voltage on one channel and current (shunt, probe) on the other:
      near 1 for a resistor; for a capacitor or inductor it matches the cosine of the
      phase. Negative means the current probe or shunt is the other way round.
- [ ] It reads "--" with both channels in volts, or with less than one period on screen.

### Current display
- [ ] A shunt or current probe with a known current: the reading matches a meter.
- [ ] Switch a channel between Volts and Amps, running and stopped: the trace stays in
      place, trigger level, level cursors and readings change by the same factor.
- [ ] Type a sensitivity, pick one from the list, drag it; restart the app: remembered.
- [ ] Math V × A reads W, V ÷ A reads Ω; the FFT of a current channel is in dBA.

### Readings and control
- [ ] Unplug the scope while running: status changes to demo, the error text disappears,
      delay statistics restart. Plug it in again: it reconnects by itself.
- [ ] Press Stop, then change time/div, cursors and the delay setup: readings follow.
- [ ] Switch off the trigger source channel: the trigger moves to the other channel.
- [ ] Quit the app while it runs: the scope stops (trigger output / activity stops).
- [ ] Math ÷ with CH2 crossing zero: the trace has gaps, not spikes to zero.
- [ ] Fastest timebases (20–200 ns/div) with a fast edge: is the trace steady at the
      trigger point? (The trigger is found there; steadiness still needs your eyes.)
- [x] Normal and Single mode at fast and slow timebases. (Done with the probe signal;
      Single can stop on an earlier capture, see TODO.md.)
- [x] Single with Average 16: stops after the average is complete.
- [x] Slow timebases (50–200 ms/div) with Average on: averaging reduces noise; the
      scope does not repeat captures.

### Measurements
- [ ] Compare frequency, Vpp, top/base, widths, rise and fall time against a signal
      with known values (a function generator, or the probe output: 1 kHz, 5 V).
- [x] Phase CH1→CH2 with the same signal on both channels reads about 0°. (Bench.)
- [ ] Menu "Measurements": tick and untick readings; "Statistics" rows; "Reset".
- [ ] Restart the app: chosen readings and statistics checkbox are remembered.

### Force, invert, math readings, keys (not yet looked at on screen)
- [ ] "Force" is greyed out in Auto mode and while stopped; in Normal with the level out
      of reach each click gives one new capture and the status reads "Forced".
- [ ] Invert a channel: the trace mirrors about its 0 V marker, "INV" shows in the corner,
      the position marker and trigger level still drag the right way.
- [ ] Invert with a signal near the top or bottom of the screen: overload warnings
      appear only when it leaves the range.
- [ ] Math on: a "Math" row appears with sensible readings and statistics; with × the
      unit is V², with ÷ there is none. Changing the operation restarts its statistics.
- [ ] Voltage cursors on "Math" can be dragged and read in the math unit; switching math
      off puts them back on CH1.
- [ ] 900 × 560 window with math and statistics on: the screen is still usable.
- [ ] Each key in the F1 list works; typing a trigger level does not trigger shortcuts.
- [x] "+Duty" and "−Duty" add up to about 100 %. (Bench.)

### File menu
- [ ] Save CSV, then "Load references…" with that file: the pale trace overlaps the signal.
- [ ] "Reference traces": keep several from the screen, rename, hide, remove and
      "Save…" one; choose several files at once in "Load…".
- [ ] Save image: the PNG shows the whole window.
- [ ] Save setup, change several controls, Load setup: everything returns.

### Averaging and low-pass
- [x] Average 16 on the probe signal: noise shrinks, edges stay sharp and in place.
      (Bench.)
- [ ] Average 16 on a sine with only 4 to 10 samples per period: amplitude stays close
      to the unaveraged one and the trace holds still at the trigger point.
- [ ] Average with Normal and Single trigger modes behaves sensibly.
- [x] Low-pass 10 kHz on a noisy input removes the noise without shifting edges.

### Auto set
- [x] Signals of about 2 Hz, 50 Hz, 1 kHz, 100 kHz, 1 MHz and 10 MHz: ends triggered
      with 2 to 8 periods on screen. (Bench.)
- [ ] 100 mV, 1 V and 20 V signals, and one with a large DC offset.
- [ ] ×10 probe setting.
- [ ] Signal on CH2 only (probe on CH1 left open): which channel does it pick? An open
      input with noise above 30 mV counts as a signal and may need a higher threshold.
- [ ] Nothing connected: controls are left as they were, or noise is shown clearly.
- [ ] "Cancel auto set", and turning a knob while it runs, both stop it.

### Views
- [ ] Drag over an edge: the zoom window shows that area, in time and height; the label
      gives time/div and, when zoomed in height, each channel's volts/div.
- [ ] A flat drag zooms in time only; a double click goes back one step, and with none
      left closes the zoom (try slow and fast double clicks, on both screens).
- [ ] Drag inside the shaded part and on the zoom screen to move; wheel on the zoom
      changes the factor; wheel on the main screen still changes time/div.
- [ ] With the zoom open, markers, trigger level and cursors still drag.
- [ ] FFT of a sine from a generator: peak frequency and level match (use flat top for
      level). Change span, window and source.
- [ ] XY with two sines: line, circle and Lissajous figures look right.
- [ ] Zoom and FFT together in a small window (900 × 560) stay usable.

### Display
- [ ] Persistence 0.5 to 30 s on a signal that changes: old traces leave after the time;
      Stop holds the picture; "Clear" empties it.
- [ ] Colour by rate with a rare glitch among a regular signal: it shows in blue.
- [ ] Persistence stays smooth over minutes (frame rate in the top right).
- [ ] Dots at 20 ns/div and slower; colour and grid choices remembered after a restart.

### Triggers
- [x] Pulse-width and slope triggers on CH1 at tens to hundreds of microseconds. (Bench.)
- [ ] Short pulses (30 ns to 1 µs) at fast and slow timebases, in Normal and Auto.
- [ ] Widths from milliseconds to seconds.
- [ ] Pulse and slope triggers with a ×10 probe. (CH2 and inverted channels: bench.)
- [ ] Single mode with each trigger type; Auto set returns to the edge trigger.
- [ ] Trigger holdoff longer than the timebase's screen; type "20 us" into the field.
- [ ] Drag the trigger marker beyond the top and bottom: it shows an arrow and the scope
      still triggers.

### Roll mode
- [ ] A slow real signal (a sensor, a charging capacitor) at 1 to 100 s/div: the trace
      rolls evenly and levels match a meter.
- [ ] Left running at 100 s/div for the whole screen (17 minutes) and longer: no gaps
      or jumps; frequency and cursor times agree with a clock.
- [ ] Normal and Single at 5 s/div and slower; falling edge, slope trigger, holdoff
      longer than the screen; CH2 and an inverted channel as source.
- [ ] Stop, zoom, cursors, spectrum, decoding and "Save CSV" on a rolling trace, also
      one that does not yet fill the screen; open the file again.
- [ ] Drag a channel position, change volts/div and coupling while rolling: the trace
      starts again and reads right.
- [ ] Change between 200 and 500 ms/div back and forth, unplug and replug while rolling.
- [ ] Auto set started in roll mode ends at a faster timebase, or restores the controls.

### Peak detect, high resolution, self-calibration
- [ ] Real glitches on a slow signal at 10 ms/div and slower: peak detect shows them.
- [ ] Peak detect with Normal and Single triggering on a narrow pulse; with a pulse
      trigger; readings, decoding and spectrum look sensible.
- [ ] High resolution on a small slow signal: visibly smoother; edges at 5 µs/div and
      faster look as expected; the "Mean of" line fits the window.
- [ ] Self-calibration with both probes disconnected, from the window: progress bar,
      result, "In use now: your own calibration"; it is still in use after a restart.
- [x] After it, 0 V reads right at every range and position, in DC and AC coupling.
      (Measured with open inputs.)
- [ ] With a signal connected it refuses; Cancel keeps the previous values; "Use
      factory values" removes it.

### Probe ratios and histogram
- [ ] ×10 probe with the matching ratio selected shows the right voltages; check one
      higher ratio for plausibility.
- [ ] "Histogram" next to the delay statistics fills up and follows jitter.

### Serial decode
- [x] A UART sender (microcontroller, USB-serial adapter) on CH1 at 9600 and 115200:
      text, bit rate detection and the boxes under the trace are right. (Bench and
      screenshot.)
- [x] RS-232 levels with "Idle level: Low"; 7 data bits and parity. (Bench, at 3.3 V.)
- [x] Wrong baud rate or parity shows red boxes, not plausible nonsense. (Bench: errors
      are marked; a bare square wave can still pass at the wrong rate.)
- [x] 5, 6 and 9 data bits and two stop bits from a sender that offers them. (Bench.)
- [ ] "Both" with send on CH1 and receive on CH2: both lanes are readable, also in a
      900 x 560 window; a channel switched off says so. (Bench and screenshot at
      full size; the small window is still to be looked at.)
- [x] The probe output (1 kHz, 5 V) on CH1 at 2 ms/div reads as 55 "U" at 2000 baud.

### Decoding thresholds
- [ ] "Manual" starts at the automatic values; changing Level and Hysteresis (drag or
      type a number) moves the dashed lines and the logic trace follows.
- [ ] A noisy or slow-edged signal: too little hysteresis shows extra changes in the
      logic trace, more hysteresis removes them.
- [ ] A signal with an offset or overshoot that fools "Auto" decodes with "Manual".
- [ ] Probe ratio or Volts/Amps changed: thresholds keep their place on the signal.
- [ ] Restart the app: thresholds and "Show logic trace" are remembered.

### I2C and SPI
- [x] I2C writes, reads, repeated start and a missing acknowledge from a known sender.
      (Bench.)
- [x] SPI in all four modes, other word lengths and bit orders. (Bench.)
- [ ] A real I2C device with pull-ups and slow rising edges: decodes with "Auto"
      thresholds, or after setting them by hand.
- [ ] A real SPI bus without pauses between words: the bit count stays in step when the
      start of the burst is on screen.
- [ ] SPI "Pause" set by hand; "List", "Copy text" and "Save CSV…" for both.
- [ ] 900 × 560 window with I2C: the two logic traces and boxes leave the signal visible.

### Decoded list
- [ ] "List" shows every character in time order; running, it follows the signal.
- [ ] "Save CSV…" opens in a spreadsheet with commas, quotes and spaces intact;
      "Copy" pastes into columns.

### Interface (run I)
- [ ] macOS: the font reads well; light, dark and "follow system" (File → Settings)
      each style the whole window and its title bar, also when the system setting
      changes while the program runs
- [ ] Light: XY plot, histogram, persistence with and without colour by rate, eight
      references, decoded list and trace colour pickers are readable; "Keep the scope
      screen dark when light" works and survives a restart
- [ ] Zoom window, spectrum and XY close with their X and open again under Views
- [ ] After the rename, saved settings, setups, captures and the FPGA image are still found

### Run 0: daily use
- [ ] Switch each channel off and on in the side panel and with keys 1 and 2: the box
      greys out and says "off". (Bench "one channel": 45 captures/s alone, 34 with both,
      1 MHz reads right either way.)
- [ ] Time cursors with "Measure between them": the rest dims, readings and spectrum
      follow while dragging a cursor. (Bench "readings between cursors"; screen not yet
      looked at.)
- [ ] "Trend": pick CH1 frequency, CH2 mean, a math reading and the delay; chart,
      histogram, pointer readout; "Save values…" and "Save histogram…" open in a
      spreadsheet. (Screen not yet looked at.)
- [ ] Capture history: stop and step with the buttons, slider and PgUp / PgDn; play at
      each speed; "Save series" and open it; the times and "not seen" make sense; also
      in a 900 x 560 window. (Bench "capture history"; screen not yet looked at.)
- [ ] Search: each kind, type limits such as "1.01k" and "480 us", click a match, N and
      Shift N; the marks sit on the events. (Bench "search"; the window not yet looked
      at. Runts are tested in simulation only: the generator cannot make one among full
      pulses.)
- [ ] Logger: log to a file for an hour and overnight, with the window minimised; the
      computer stays awake and sleeps again after "Stop log"; the charts and the file
      agree. (Bench "slow log"; window not yet looked at; keeping awake tried on Linux
      only.)
- [ ] Mask test: make a mask, draw zones on both channels and remove one, Start, stop
      on a failure, "Look at the failures", and listen for the beep. (Bench "mask
      test"; window not yet looked at; the beep not heard.)
- [ ] Spectrum: average, peak and min hold with the count and Reset; marker buttons,
      click and Δ; harmonic numbers; the 8-bit line; "Starts at" and dragging with a
      narrow span; the quality box on a sine, and whether the figures are plausible.
      (Bench "spectrum quality"; screen not yet looked at.)
- [ ] Type a probe ratio such as 11 or 4.7 and drag it; scales, trigger level,
      cursors and readings follow.
- [ ] Reference "Δ": the difference trace and figures read well with one and two
      channels; they follow the mask test's room. (Bench "compare with reference";
      screen not yet looked at.)
- [ ] Channel names: type one (shortcut keys stay quiet while typing); it shows on the
      screen, table, spectrum and in an opened capture.
- [ ] "Repeat across the screen" on a serial signal with the cursors one bit apart;
      Ctrl and Alt arrows (⌘ on a Mac) move the cursors, with Shift faster.
- [x] `--capture` with auto set, a count and JSON on the scope. (Bench "capture for
      scripts".)
- [ ] `--capture` from a shell with a setup file saved in the window, and on macOS.
- [x] CAN at 125k and 500k, extended, remote, unanswered, bad CRC and error frames;
      LIN with both check sums, bad check sum, bad parity and a header alone; 1-Wire
      with and without a presence pulse. (Bench: the generator's `can`, `lin` and
      `onewire` commands.)
- [ ] Real CAN, LIN and 1-Wire devices; CAN_H and CAN_L with hand-set thresholds; the
      decoded list's CSV. (Boxes and list seen on screen with the generator's CAN and
      LIN frames, 2026-11-30.)
- [ ] With the pointer in use: everything under run 0. Screenshots (2026-11-30) showed
      channel off and names, cursor raster and gating, spectrum quality and marker,
      trend, search, mask, logger, history bar and box, probe field, difference trace
      and decoder lanes, in dark and light and several at 900 x 560.

### Bode plot (run 1)
- [ ] A real filter: RC low-pass (say 1 kΩ and 100 nF, corner 1.6 kHz) with GPIO25 and
      CH1 on its input and CH2 on its output. Sweep (square and sine), "From captures"
      with a 100 Hz square, and by hand: −3 dB and −45° at the corner, 20 dB per decade
      beyond. Only direct connections between generator and scope have been tried.
- [ ] A deep stopband (two RC stages): where do the points turn into noise?
- [ ] "From captures" with real noise or a chirp (simulation only so far).
- [ ] The window: the margins' lines, pointer readout, "Save CSV…", "Copy", a sweep
      stopped half way, a typed port name, a 900 x 560 window.
- [ ] Spectrum "Unit" dBm and dBu and a fixed top of scale: readable and plausible.

### Math, filters and screen (run 2)
- [ ] "Formula" in the side panel: type, pick from ▼, fix the scale, a mistake shows in
      red; shortcut keys stay quiet while typing; also in a 900 x 560 window. (The side
      panel's rows not looked at.)
- [ ] Filters: type and drag cut-offs, band-pass and band-stop between two; readings and
      spectrum look sensible, also in roll mode and with Average.
- [ ] A saved setup with a low-pass from an older version still filters.
- [ ] "Save whole capture as image…": open the SVG in a browser; also a long opened file
      and a rolling trace.
- [ ] XY view with two sines from a bench generator: the phase matches.
- [ ] Leave the scope running longer than the screen's blanking time: the screen stays
      on; stop the scope: it blanks again. macOS and Windows not tried at all.

### Files and reports (run 3)
- [x] BIN, CAP and CSV files saved by OWON's own software: levels, scales, times and
      trigger position. (Done at 500 µs/div.)
- [ ] The same files in the window: open each, step through a CAP's frames. Another
      timebase, a trigger moved right of the middle, AC coupling, one channel off.
- [ ] File → Export in each format, opened in the program you would use; a WAV in an
      audio editor.
- [ ] "Test report…" opened in a browser, also with statistics and a mask test;
      "Print report…" opens the browser (not tried) and prints legibly.
- [ ] Probe compensation with a real ×10 probe on the probe output: turn the screw both
      ways; "rounded" and "peaked" the right way round, the direction hint helpful, and
      1 % a sensible limit.

### Triggers made in software (run 4)
- [ ] The window "Software trigger…": each kind's rows, the text and counts, marks on
      the screen, in dark, light and 900 x 560. (Zone and Pattern seen in dark.)
- [ ] Draw zones with the mouse (both kinds), remove them, with the mask test's window
      open too.
- [ ] A rare event by hand: how often is a runt or glitch missed against the counts
      shown?
- [ ] Real signals: a runt from a loaded logic output, a window around a supply rail, a
      timeout on a sensor that stops.

### Automation and remote control (run 5)
- [ ] Settings → remote control: tick it, change the port, tick "Let other computers
      connect" (the warning shows), a port in use says so. Connect from another
      computer.
- [ ] With the window open, send settings with `examples/remote.py` or a terminal
      (`nc 127.0.0.1 5025`): the controls follow; also while a saved capture is open
      and while the window is minimised.
- [ ] An AI agent over MCP (`claude mcp add …`, see the README): can it find and read
      a signal on its own? Only the tests' own client and the Python example have
      talked to it.
- [ ] `--scpi` and `--mcp` on macOS and Windows.
- [ ] Ctrl+C on `--scpi` leaves the scope usable by the next program.
- [ ] `--selftest` and File → "Self-test…" with the probes disconnected: do the limits
      (3 counts zero; 2 counts RMS noise, or 1.5 mV where more) hold on every range, before and after
      self-calibration?

### USB protocol and hardware limits (run 6)
- [ ] External trigger: a 3.3 V square wave from the generator (GPIO25) into the multi
      port as well as CH1, source "Ext": it triggers in Normal, both edges, the trace is
      steady and the edge sits at the trigger point (how far off?). Check the port's
      voltage limits in OWON's manual first. Then `--bench "external trigger unwired"`
      should fail.
- [ ] Multi port, "Trigger out": a pulse per trigger, seen on the other channel.
- [ ] "Level": the port reads high and low with a meter or on a channel, from the tick
      box and with `:MULTi:LEVel`; note the voltage. "Pass / fail": high while the mask
      test fails (unplug the signal), low while it passes and after it is switched off.
      If the level never changes, `SET_MULTI` bit 8 is wrong.
- [ ] Gain calibration with a meter and a steady source (a battery, a bench supply) on
      CH1 and CH2, probes ×1 or a direct lead: for example 20 mV, 200 mV, 1.5 V, 3.3 V and
      12 V, which cover most ranges. Compare readings with the meter before and after,
      then "Calibration… → Zero line", then check the same voltages again. "Use factory
      values" brings the old readings back.
- [ ] Alternate trigger on screen: two unrelated signals both stand still; the second
      level marker drags; the controls fit a 900 x 560 window.

### Deeper analysis (run 7)
- [ ] The windows "Spectrogram…", "Eye diagram…", "Jitter…" and "Power…" in dark, light
      and 900 x 560; save each one's CSV. (Spectrogram, eye and jitter seen in dark on the
      demo signal, power only without a current.)
- [ ] Spectrogram over captures while a generator's frequency changes; "Within the
      capture" on a burst or a chirp; the pointer's reading matches the picture.
- [ ] Zoom FFT in use: narrow the span, drag it, put the marker and cursors on a peak.
- [ ] Eye diagram of real serial links (a UART from a microcontroller, one over a long
      or loaded wire): found and typed bit rates, and how it looks when the eye closes.
      A link whose shortest pulse is two bits needs the rate typed.
- [ ] Jitter against a clean crystal oscillator: note the floor at several timebases.
- [ ] Power with a real current shunt or probe and an isolated source (never the mains
      directly): readings against a meter; harmonics of a low-voltage transformer's
      secondary at 20 ms/div.

### Views as separate windows
(2026-11-30, the user on Linux: the windows work and look fine. The points below were
not reported one by one.)
- [ ] Open several views: each is its own window, moves to another monitor, resizes and
      closes with its button; its side panel button follows. Settings, Keys and Probe
      compensation fit their size.
- [ ] Frame rate and processor load with none, one and four views open.
- [ ] Draw mask and trigger zones from their windows; save files from a view; minimise
      the main window (do the views keep updating?).
- [ ] The same on macOS and Windows.

### Spectrum and readings (run 9)
- [ ] Probe correction on a real probe: CH1 on a square or sine source directly, CH2
      through a probe set out of compensation (or a long cable), Bode "Sweep" or "From
      captures", "Correct CH2 by this"; then both on the same square wave: CH2's shape
      should match CH1's. (Only the arithmetic is tried: unit tests, and a made-up flat
      curve on the scope.)
- [ ] "Load…" a saved Bode CSV in a channel box; "Off"; restart: the correction stays.
- [ ] Counter against a frequency you trust (GPS or a good function generator): note
      the offset of the scope's clock. Try gates of 0.1 to 100 s.
- [ ] Look at the phase strip, the channel bands and their text box in dark, light and
      900 x 560, with quality, marker and cursors on as well.

### Video trigger (run 10; needs a video source)
- [ ] A composite video signal (PAL or NTSC, from a camera, player or Raspberry Pi) on
      CH1 with ×1 or ×10, 20 µs/div, trigger type "Video", mode Normal. "Every line"
      should hold the sync pulse still at the trigger point. If nothing arrives, try
      DC and AC coupling, the level at the sync tips and around them, 200 mV/div to
      1 V/div, and the signal inverted.
- [ ] Then "Every field", "Odd", "Even" (2 ms/div) and "One line" with a few numbers;
      NTSC and PAL set wrong on purpose.
- [ ] Note what worked in CLAUDE.md under the verified facts, or report that it never
      triggers (the trigger word may then need another capture of OWON's program).

### Gapless recording (run 10)
- [ ] From the window: record for ten minutes at 100 kS/s with the spectrum and other
      views open and the computer in use; the summary should say "no gaps". Note the
      gaps if not. Then an hour at 10 kS/s with the screen blanking.
- [ ] The WAV file opens in an audio editor; the CSV in your tools.
- [ ] Stop with the button, by changing the timebase, by closing the window and by
      pulling the USB cable: the file is complete and readable each time.
- [ ] The same on macOS and Windows.

### Sweep sources (run 11)
- [ ] Siglent SDG over the network, and on Linux over USB (`/dev/usbtmc0`, may need a
      udev rule): sweep a known filter; sine and square; the output goes off at the end
      and on "Stop sweep". Two levels by frequency: the generator's display follows.
- [ ] JDS6600: the same. Check on its display that frequency (not 100 times it or a
      hundredth), amplitude and waveform are as asked; if not, report the answers.
- [ ] Sound output: speakers unplugged, volume low, headphone output to CH1 and through
      an RC low-pass to CH2: sweep 20 Hz to 20 kHz. The curve follows the filter, no
      points are left out at the low end, and nothing plays after the sweep. Then
      macOS and Windows.
- [ ] A generator's sync output on the multi port, "Capture on its sync": the sweep runs
      and the phase is the same as without it. With the wire off it gives up and says
      why.
- [ ] Test generator: a sine sweep in the window with two levels.

### Other platforms
- [x] macOS (M4): download the release package; the scope connects, firmware downloads,
      live traces appear. (0.1.0, confirmed by the user 2026-11-29.)
- [ ] Windows: switch the driver to WinUSB with Zadig; same checks; `--probe` prints
      in the terminal.
- [x] FreeBSD 15.1 in a virtual machine, scope and generator passed through
      (2026-12-01, Rust 1.98.1): builds; 370 tests pass; the firmware download test
      passes; `--probe` and `--autoset` work, also as a normal user with the README's
      `devd` rule (after a fix: claiming plainly first); `--bench` 146 of 147
      ("power readings" read 49.89 Hz, which also happens now and then on Linux). Sound
      recorded from the dummy driver, `play` and the beep run; the keep-awake loop was
      run with a stand-in for `xset`. The window drew on Xvfb (software graphics). Not
      tried: a real desktop (firmware upload: next item).
- [x] Linux with the `libusb` feature (2026-12-01): `--probe`, `--bench` 146 of 147
      ("can extended"). The default `nusb` build: 147 of 147. Both detach the kernel
      serial driver, which is back afterwards.
- [x] FreeBSD firmware upload (2026-12-01, after re-plugging the scope, as a normal user):
      `--probe --download-firmware` fetched and uploaded the V5 image; the next probe
      found it loaded; `--autoset` locked to 1 kHz; the bench cases "square" (7),
      "uart" (19) and "roll" (4) passed.
- [ ] FreeBSD desktop, if someone has one: window, speed, file dialogs
      (`xdg-desktop-portal`), screen stays on, sound input from a real device, sweep
      through the sound output, scope re-plugged with the `devd` rule.
- [x] FreeBSD release job (v0.3.2, 2026-12-01): passed in 24 min; the release has its
      package, and its line in `SHA256SUMS` matches. The packaged program was not run.
