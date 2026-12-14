# OWNO Scope test plan — results up to 2026-12-14

Archived from [TESTPLAN.md](../../TESTPLAN.md) on 2026-12-14; nothing was changed: the automated checks, the pictures looked at and what was done on the real scope. What is still to be tried is under "Your tests" in TESTPLAN.md.

## Automated checks

| Date | Check | Result |
| --- | --- | --- |
| 2026-12-15 | Before 0.6.6, on the VDS1022 with the generator: `--bench`, whole, for the first time since runs 78 and 79. Failed: the two "ranges" cases (looked for CH3) and the three Bode sweeps (all four channels on, where the scope's limits are not known), both corrected and passed again (2 of 2, 6 of 6); "auto ranging: turned down" | Passes, except "auto ranging: turned down": failed 3 of 11 times in the first half hour (5 to 6 s to settle instead of 3, once left at 1.7 divisions), then 0 of 10 with 0.6.6 and 0 of 10 with 0.6.4. CH1's square had larger spikes in the failing stretch (to 1.36 V where 0.9 is expected, later to 1.16). Not reproduced, cause not proven |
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

