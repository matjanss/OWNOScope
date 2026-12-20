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

## Results so far

The automated checks run, the pictures looked at and what was done on the real scope (with
the figures of run 63) are in [docs/history/testplan-results.md](docs/history/testplan-results.md).
New results go below, under the heading of the run.

## Your tests

### Run 106 (2026-12-20): sound input and codes wider than a byte (branch `run-106`)
Automated: a recording from the sound input (a 0.5 V tone) wrote 4.58 V before (the 16-bit codes were cut to a
byte), now 0.5 V; the sound input at its own rate is left to ordinary captures instead of the gapless read
(which showed the same wrong 4.5 V); a code wider than a byte clamps in `engine::counts`, no wrap.
Yours: Audio tests → Sweep and Multitone through the sound card recorded wrong values until now, so repeat the
earlier note above (the recording through a cable) and look at the levels. The decoded log, charge count and
scrollback do not run on the sound input until run 107.

### Run 104b (2026-12-20): installing updates on every platform (branch `run-104b`)
Automated: the three levels and the migration of the old two answers; the route per system (bundle, folder, script,
manual); replacing files and a bundle in temporary folders, putting everything back after a failure halfway, a
package without the program refused; a version that never runs for a while rolled back after three starts; the
`.old` files, the package and everything unpacked deleted once the new version has run; a package fetched before is
kept (checked again), older ones deleted; the card and Settings draw in every state.
Yours (nothing could be tried against a real release; set the version in `Cargo.toml` one back, as run 104 did):
- [ ] **macOS first:** Update now (Tell me only) and Restart and update (automatic): is there a Gatekeeper question for
  the new app (the file has no quarantine mark, so there should be none)? If there is, say so: it decides how far
  macOS can go. After the restart: `OWNO Scope.app.old` is gone ten seconds later and `updates/` in the data folder is empty.
- [ ] Linux, unpacked folder: the program and the files beside it are replaced and the program starts again; `.old` gone after ten seconds.
- [ ] Linux with `pkexec`: `.deb` and `.rpm`: one password, then the new version starts.
- [ ] Windows (cannot be tried here): rename of the running `.exe`, restart, `.old` deleted.
- [ ] Start a recording, then wait for the card: "Restart and update" is greyed with its reason until the recording ends.
- [ ] Cut the network during the background fetch: the card says what failed, Try again works; the old version stays.
- [ ] A new version that crashes at start (put a bad binary into a package by hand): after three starts the old one is back.

### Run 104 (2026-12-20): the program updating itself (branch `run-104`)
Automated: the release answer and the pre-release rule; the checksum list; a download is kept only if it matches
`SHA256SUMS` (wrong sum, unlisted file and a cut-off download leave nothing behind; a link off the release page is
refused), against a local server; the install script carries its version; the notice and both questions draw in every
state. `--update-check` against the real GitHub (0.6.8 is the newest, so it says nothing to update).
Not tried, because there was no newer release and no such systems here:
- [ ] A real update: once a release newer than the running one exists, **Update now** on macOS (downloads the `.zip`, checks it, Finder opens on it) and on Windows (Explorer).
- [ ] Linux with a desktop and `pkexec`: Update now asks the password in a dialog, installs, shows **Restart now** / **Later**; Restart now opens the new version after the old one closed (the scope is free). Try with a `.deb` (Ubuntu), an `.rpm` (Fedora) and the unpacked `.tar.gz` install; the script itself ran only on a Mac here (its checksum test skips there).
- [ ] Linux without `pkexec`, and FreeBSD: the card shows the command (`sh '<data folder>/updates/install.sh'`); run it in a terminal.
- [ ] A failure: switch the network off during the download: the card says it failed, the old version stays. Same with a pre-release in the list and "Include pre-releases" off (not offered) and on (offered, with the red warning).
- [ ] First start (Settings → Reset UI does not bring it back; remove "check_updates" from the saved settings): the two questions in turn.


### Run 102 (2026-12-20): one generator, the sound card as input (branches `run-102a`, `run-102b`)
Automated: the windows follow the one generator; the Sweep tab refuses another kind; the sound input
streams at its own rate and refuses another; the input card draws on every tab.
Yours:
- [ ] Set the generator on the card, open Bode, Impedance, Sweep and Multitone: each shows the same one, and a change in one shows in all.
- [ ] Start a Bode sweep, then switch the card on: the sweep ends and says the card has the generator; and the other way round.
- [ ] Audio tests → Input → Sound card: pick your card (device, rate); the main window shows the sound input; Scope goes back to the earlier source.
- [ ] A Sweep or Multitone test recorded with the sound card (output wired to input through a cable, line level): it runs to the end, at the card's rate. (Not tried yet: only a microphone for 1.5 s.)
- [ ] The same with a USB card with a 96 kHz rate, and on Linux and Windows (nothing tried there).

### Run 101 (2026-12-20): the manual's pictures (branches `run-101`, `run-101b`)
Pictures were taken on the VDS1022 with the ESP32 (macOS). To look at:
- [ ] Go through `docs/` once in a browser (GitHub renders the SVGs): are the new pictures where the
      text needs them, do the drawings say the right thing (wiring of the shunt, Bode, generator)?
- [ ] Auto mode with a trigger level beyond the signal (4 V on a 3.3 V square wave): a live scope
      showed no trace in the pictures. By hand: does Auto free-run as the manual says?
- [ ] PS/2 and Wiegand pictures were taken with the channels inverted (the generator rests low);
      with a real keyboard or reader the lines rest high and need no inverting.
- [ ] Pictures still missing: see TODO.md, run 101.

### Run 97 (2026-12-19): Audio tests, the Multitone tab (branch `run-97`)
Nothing of this has been recorded on the scope; the checks are on simulated systems. To do:
- [ ] Sound output straight to CH1: Multitone tab, SMPTE: IMD should read the scope's and sound card's
      floor (a few tenths of a per cent at most), the 60 Hz tone 12 dB over the 7 kHz one. Then
      DIN, CCIF (sound output at 48 kHz or more: is 20 kHz at the top of what it plays?).
- [ ] A diode or overdriven input in the path: IMD and the sidebands rise; CCIF d3 stands out.
- [ ] Swept twin tone, 2 kHz to 16 kHz: the Products view moves when the system distorts more at the top.
- [ ] Multitone straight through: "tones within" a few dB (the sound card's response); with an RC
      low-pass the tones fall by 6 dB an octave above its corner.
- [ ] Noise at 12 dB and at 6 dB crest, through a clipping amplifier: "crest out" below "crest in".
      Is the crest of the recorded noise the same as played when nothing clips (the scope's 8 bits
      and its filter may take a little off)?
- [ ] Over SCPI: `:GENerator:SOURce SOUNd`, `:GENerator:TONes:RUN? SMPTE,4,CH1`, `:GENerator:TONes:DATA?`;
      the MCP tool `generator_tone_test`.
- [ ] The Test generator (ESP32), after building and uploading the firmware of run 97 (`humhz` up to 50 kHz):
      pick it under Generator in the Multitone tab, SMPTE/DIN/CCIF, probe from GPIO25 to CH1: the
      sidebands should read as the generator's own (DAC steps of 13 mV), the low tone 12 dB above
      the high one. Check `wave 1 sine 250 2 hum=0.5 humhz=8000` by hand first (two lines on the
      scope, 4:1) and that the DMA path keeps up at 20 kHz (CCIF) with both channels busy.

### Run 96 (2026-12-19): Audio tests, the Sweep tab (branch `run-96`)
Nothing of this has been recorded on the scope; the checks are on simulated systems. To do, in this order:
- [ ] Sound output (left channel, with a 3.5 mm cable or a probe on the headphone jack) straight to
      CH1, nothing in between: Tools › Audio tests › Sweep, 20 Hz to 20 kHz, 5 s, level 50: the
      recording should end by itself, the response be flat within a few dB over 100 Hz to 15 kHz
      (the sound card's own), the delay (the line under the buttons) some tens of milliseconds, and
      THD small. Look at the Impulse response view: one clean pulse.
- [ ] The same with a resistor and a capacitor between (an RC low-pass, say 1 kΩ and 100 nF, corner
      1.6 kHz, CH1 across the capacitor): the response falls 3 dB at the corner and 6 dB per octave
      above it, relative to the straight-through sweep.
- [ ] A diode clipping the signal (two diodes in anti-parallel across the cable, or an overdriven
      amplifier input): the odd harmonics (H3, H5) should stand out on the Distortion view.
- [ ] Touch a scope setting during a sweep: it should stop with "the settings were changed" and the
      scope's settings come back. Close the window during one: same. Start the Signal generator card on
      the same sound output during one: the sweep stops.
- [ ] Over SCPI: `:GENerator:SOURce SOUNd` then `:GENerator:ESS:RUN? 20,20000,5` and `:GENerator:ESS:DATA?`;
      the MCP tool `generator_sine_sweep`. Check that the file `ownoscope-remote-sweep-*.wav` is
      gone from the temporary folder after.
- [ ] A 10 s sweep at 100 kS/s: memory and time of the reading (a few seconds is expected).
- [ ] The scope at its highest recording rate: is the 100 kS/s the record is taken at really handed
      out without gaps for 7 s? (The recorder's gap count is in `Recording`'s progress; the sweep does
      not show it yet.)

### Run 95 (2026-12-19): Audio tests, the Impedance tab (branch `run-95`)
Nothing of this has been measured; the checks are on simulated drivers. To do, in this order:
- [ ] With the test generator (GPIO25 to CH1, GPIO26 to CH2) and no parts: Tools › Audio tests,
      Impedance, generator "Test generator", **Self-test on both outputs**, Resistor 100 Ω: the sweep
      should end with "no resonance" and the impedance undefined (CH1 = CH2 gives an open circuit,
      which is left out); checks the sweep path in the new window and that the Bode plot's points are
      back after it.
- [ ] With a 100 Ω resistor as Rref and another 100 Ω as the device (test generator through
      GPIO25 to the pair, CH1 at the top, CH2 between them): the curve is flat at 100 Ω, phase near
      0° (docs: "Check the setup with a resistor"). Then a 10 Ω with the sound output and an amplifier.
- [ ] A real driver in free air: Re within a few percent of an ohmmeter's, Fs where a tone generator
      finds the loudest point; then in a sealed box of known volume (Vas) and with an added mass.
- [ ] Over SCPI: `--scpi` with the demo cannot sweep; `:GENerator:IMPedance:RUN?` against the
      real wiring above, and the MCP tool `generator_impedance`.

### Run 94 (2026-12-19): the generator and the spectrum (branch `run-94`)
Unit tests for the tracking state machine and the headless window (tune, span to Bode, start and
stop of tracking). Tried on the scope and the ESP32 (2026-12-19, ignored test `tracking_the_spectrum_on_the_test_generator`, port given): a 5-step tracking sweep over 0 to 6 kHz ran to the end and 4 of 5 steps left a peak (the first, at one bin, was below the 100 Hz match). Not tried: clicking the buttons, a filter between generator and scope. On macOS the window's generator search did not find the ESP32 (`/dev/cu.usbserial-0001`): give its port. Your tests: with the ESP32 on CH1,
click a peak and press "Tune to marker or peak" (the card goes on at that frequency); zoom to a
narrow span and press "Sweep this span in Bode"; with a filter or an amplifier driven to
distortion between generator and CH1, press "Track this span" and look for the response and its
harmonics left in the peak hold; touch the card's frequency during it (it must stop).

### Run 93 (2026-12-19): generator over remote control, wheel zoom on the spectrum (branch `run-93`)
Unit tests (commands, MCP tools, the axis maths, the wheel and drag in the headless window).
On the ESP32 (this computer, port `/dev/cu.usbserial-0001`): `:GENerator:` source, shape, level and
output through `--scpi`, 1 kHz square read back 3.16 Vpp on CH1; a sweep with CH2 unwired stopped
with "no signal on CH2" and left the source off. Not tried: a sweep through a real filter; the
SDG, JDS6600 and sound output over remote control; a sweep longer than `--scpi-query`'s wait
(use a client that waits). Your tests: wire a filter CH1 to CH2 and run `:GENerator:SWEep:RUN?
100,100k,5` from a script, compare with the Bode window; turn the wheel over the spectrum on both
axes with a signal, drag it sideways, type a span in the popup.

### Run 92b (2026-12-19): the Calibrate button (branch `run-92b`, not merged)
Unit tests (the procedure against simulated captures, the turns with the sweep, the age
texts), and on the ESP32 and VDS1022i (GPIO25 to CH1, GPIO26 to CH2, 2026-12-19): `--calibrate-source
test` through the new state machine gives the same table as run 92 (within 0.13 %, size -4 %, the
30 kHz point skipped); `--bench bode` 5 of 6 ("bode sweep silent" once failed with the
generator's "off: no answer" right after the previous case, and passed alone: the board's first
answer after opening is sometimes missed, not from this run). The window's button was not
clicked: no way to do it from here.
- [ ] Signal generator card, test generator, GPIO25 to CH1: Calibrate shows progress, ends
      with a line "frequency within … %", the scope's settings come back
- [ ] Touching a control while it runs stops it, saying so; Stop does too
- [ ] Bode window: the line under the sweep button says "Calibrated today"; a sweep then
      says "with the source's calibration"; unplugging the ESP32 mid-sweep makes it "Stale, the
      connection was lost since"
- [ ] Sound output with the cable to CH1: Calibrate gives a delay

### Run 92 (2026-12-19): calibrating the sources (branch `run-92`, not merged)
Tried on the ESP32 (macOS, `--port /dev/cu.usbserial-0001`) and the VDS1022i, GPIO25 to CH1:
frequencies within 0.08 % from 20 Hz to 100 kHz, the sine 3.16 Vpp for 3.3 asked (-4 %); the
point near 30 kHz is skipped (counter: edges uneven). Not tried: a Bode sweep using it in the
window, the sound output (no cable), the SDG and JDS6600.
- [ ] Bode sweep on the test generator, sine to 100 kHz, after `--calibrate-source test --port …`:
      the note says "with the source's calibration" and the curve of a known filter is right
- [ ] `--calibrate-source sound` with the cable to CH1: eight frequencies read, a delay printed
      (expect 50 to 300 ms)

### Run 91 (2026-12-19): arbitrary waves and patterns (branch `run-91`, not merged)
By unit tests only (the encoders' bits, the commands' text, the sound voice's samples);
no scope, generator or sound cable here, and the SDG and JDS6600 commands are from
descriptions. Try it, then say whether to merge.
- [ ] Sound output, Shape Arbitrary, a WAV of a few periods of a sine: scope shows it at the
      file's own frequency; a capture saved from the program plays back like the original
- [ ] Sound output, Mode Pattern, UART 9600 8N1 `48 65` and I2C 2 kHz: the decoders read
      them (left to CH1, right to CH2); Fault "Wrong parity" shows as an error
- [ ] Test generator, Mode Pattern: UART, I2C, SPI, CAN, LIN, 1-Wire and pulses play as the
      commands of `tools/siggen/README.md` do; Fault rows give the faults
- [ ] Siglent SDG (if there is one): Arbitrary sends the wave (`C1:WVDT`, `C1:ARWV`); check
      its screen. JDS6600: `:a01=` and wave 36
- [ ] `--bench` has no case for this yet: add "generator patterns" when the board is wired

### Run 90b (2026-12-17): one behaviour for the scope graph (branch `graph-view`, not merged)
By automated tests on the demo signal only: no VDS1022 was on USB. Try it, then say
whether to merge.
- [ ] Right drag, Shift + wheel and the bar on a running scope, after Single, on a capture
      picked from the scrollback, on a place between captures, and on an opened file
- [ ] While live (running, nothing looked back at) there is no bar; moving the view with
      right drag or Shift + wheel holds the screen and the bar comes; Run takes it away
- [ ] Past the end of a capture: is two divisions of pushing the right amount before the
      next one comes (`PUSH` in `src/app/pan.rs`)?
- [ ] Ctrl + wheel and the top marker on a stretch of the recording
- [ ] Double-click after moving: back where you started, live if you were
- [ ] Roll mode (500 ms/div and slower), moved while running

### Run 90 (2026-12-17): panning, Esc, the counter, colours (branch `run-90`)
By automated tests and pictures of the demo signal only: no VDS1022 was on USB.
- [ ] On the scope, faster than 5 µs/div while running, and a stopped capture switched to a
      faster time/div: right drag, Shift + wheel and the bar under the screen. At the far
      left the record's first samples may be junk
- [ ] With the zoom window open while panning
- [ ] Esc after opening a few things by hand, and with the math or decoding settings open
- [ ] The counter window with both channels on the generator
- [ ] The new colours on your screen, light theme too (cursors and CH4 are both green)
- [ ] `tools/docshots.py` for the manual's pictures, which show the old colours

### Channel cards folding to one line (2026-12-17, branch `channel-fold`)
Tried by automated tests and pictures of the demo signal.
- [ ] `>` and the bottom arrow by hand (merged 2026-12-17)
- [ ] With four channels: each row folds on its own

### Run 89 (2026-12-17): the port list, bursts, modulation and sequences (branch `run-89`)
On the scope with the test generator, bench cases "bursts", "modulations" and "sequences"
(both channels): cycles, gate, one burst when fired, both edges, AM, FM, FSK, PSK, ASK, and
three steps timed by the generator. The whole `--bench` passed, 182 of 182, with the new
generator firmware. The rest is by automated tests only.
- [ ] The card by hand: each Mode on the test generator, **Fire** and the edge button, the
      step window, a sequence timed by this program (the step in the card goes on)
- [ ] The **Where** list: the test generator's port is there with its USB name; for the
      Siglent, **Search the network** and pick what it finds
- [ ] The same modes on the sound output (not measured, as the rest of it)
- [ ] Windows and macOS: the port list's names

### Run 88 (2026-12-17): waveforms and the sound output (branch `run-88`)
On the bench: the whole `--bench` (178 of 179 with the new generator firmware and the old
program; "generator card", the one that failed, passes with the new program, as do the
six Bode cases), the firmware's waves and `a_bode_sweep_of_the_window`. Nothing was
measured on the sound output.
- [ ] Wire the Scarlett's outputs to CH1 (left) and CH2 (right), ground to ground; with
      the speakers unplugged, the card with Sound output: sine and square at 1 kHz, the
      level against what the scope reads at 100 %, the highest frequency at 192 kHz, and
      whether "The hardware runs at …" is right
- [ ] The card by hand: every shape, Offset, Duty, Width, Phase with "Same on CH2",
      Added, Glide, DC and Floating, while the output is on
- [ ] Bode sweep by the sound output, square and sine
- [ ] Windows and macOS: the sound output's list and rates (only type-checked)
- [ ] FreeBSD: build with `alsa-lib`, and whether the default output plays
- [ ] The release build in CI with the ALSA headers (`gh workflow run release --ref main`)

### Run 87 (2026-12-17): the Signal generator card (branch `run-87`)
Automated tests, pictures on the demo signal and the card's lines sent to the test
generator. Nothing was captured: your OWNO Scope window held the scope. With it closed:
- [ ] `--bench "generator card"` (the card's square and sine, read on CH1 and CH2)
- [ ] `--bench bode`, and
      `XDG_DATA_HOME=~/.local/share cargo test --release a_bode_sweep_of_the_window -- --ignored`
      (the sweep's source moved out of the Bode window)
- [ ] By hand: open the card, switch the output on, change waveform, frequency, level and
      "Same on CH2" while it runs; save a preset and pick it again
- [ ] With the card on, start a Bode sweep; with a sweep running, switch the card on.
      Each stops the other and says why
- [ ] Hide the settings panel and close the program with the output on: the signal stops
- [ ] Whether the card looks like the others to you, folded and open

### Run 86, second part (2026-12-16): CH3 and CH4
Tests, and two pictures with `OWNOSCOPE_DEMO_CHANNELS=4`. A build of the first part that
saved a math trace other than Off starts with default settings once more.
- [ ] With the VDS1022 and the generator: `--bench` (decoders, decoded log, identify, Bode,
      logger cases)
- [ ] Hold 1 or 2 and press ↑↓; tap 1 and 2 alone; Ctrl 1 still chooses the trigger's source
- [ ] XY and Bode settings: swap the two channels (Across/Up, Input/Output) and see the
      figure and the plot follow
- [ ] The keyboard shortcuts window still holds all its lines
- [ ] With `OWNOSCOPE_DEMO_CHANNELS=4`: the XY and Bode popups, the logger and the decoded
      log windows look right

### Run 86, first part (2026-12-16): the groundwork for CH3 and CH4
Tests and `--probe` on the VDS1022; the window was not looked at.
- [ ] Start the new build: the settings are at their defaults once (old ones are not read),
      and are kept from then on. Open a capture saved by an earlier version
- [ ] With a 4-channel scope and a generator: nothing to try yet, the pickers offer CH1 and CH2

### 0.6.7 (2026-12-15): the SDS1204X-E, SDS1102X-E and SDS1202X-E taken too
Only against the fake (four channels and two). With an owner of one:
- [ ] A two-channel model: two cards, nothing asked about C3 or C4 (the log), and which depths
      `MSIZ?` answers with one channel and with both
- [ ] Everything of "Run 81" below on that model

### Run 84 (2026-12-17): one SCPI client
Tried against our own server, the mock SCPI scope and fakes; automated tests and
`--scpi-query` against `--scpi --demo`.
- [ ] The SDS1104X-E once after this: capture, and pull the cable for a few seconds (the
      reconnect now also clears the connection, which sends nothing on a raw socket)
- [ ] Another computer's VDS1022 from the window (`OWNO Scope server`): settings both ways,
      Normal and Single, the other program restarted while connected
- [ ] With an owner: identification and the LAN search of an instrument over VXI-11, HiSLIP
      or USBTMC; a Siglent SDG as a sweep source

### Run 83 (2026-12-16): the SDS1104X-E's driver on the real scope
Done with the owner's scope over the internet, headless (`--capture --source scpi:tcp:<address>:5025`,
new in this run, with `--setup` files and `--scpi-log`). CH1 on the 1 kHz calibration output, CH2 a PWM
signal, CH3 and CH4 open. The screen was not looked at (user: assume the settings are right); level 7
(the probe on other channels) and the long and short-pause endurance runs were skipped (user: tried
before, no hangs at 7K).
- [x] `--probe`, then captures of CH1 and CH2: 1.000 kHz, 3.2 to 3.6 V, 50 % duty on CH1; no hang
- [x] Settings sent and read back (coupling, bandwidth limit, timebase, delay, hold-off, slope, level,
      volts, offset): each is taken; the level reads back at the tip (1.6 V for 0.16 V sent)
- [x] Normal and Single (falling and rising edge) trigger and arrive as "triggered", at 2 V/div. At
      10 V/div (signal 0.36 div) Normal never triggered: a signal under about a division does not
- [x] Four channels on: all four fetched, depth stays 7K, a capture takes 4 x 0.5 s (the pause)
- [x] 5 us/div and 2 us/div gave an empty waveform (`C1:WF DAT2,#9000000000`) when the trigger could
      not fire (10 V/div, the signal 0.36 div: Auto free-runs); at 2 V/div they work, as in the app.
      The scope then sent the empty answer a second time, after the next question (`INR?`), and the
      driver stopped on it: `ask` now skips such a late empty waveform answer (checked on the
      scope; no test on the fake yet, which does not send it)
- [x] Auto set stopping at 100 ns/div was my headless run's own doing (the user's app does it);
      `--capture --autoset` here still stops there: not looked into
- [ ] Untested, and not going to be (user, 2026-12-16, no added value): the settings and the delay's
      sign on the scope's screen; level 7 (CH2 to CH4 with the probe on them; the driver assumes
      they behave as C1); the pause between fetches measured (0.5 s kept) and 70K records; a long
      stretch of captures; Auto and Normal with several channels apart in time; knobs turned on the
      scope; the cable pulled; the scope switched off and on

### Run 81 (2026-12-14): the SDS1104X-E's driver
Only tried against the fake. For run 83, with the scope's owner standing by (the scope may hang):
- [ ] `--probe scpi:tcp:<address>:5025`, then the window: four channels, the probe factors are
      the scope's
- [ ] Each setting arrives on the scope's screen; volts, level and the trigger's place agree.
      The delay's sign: the guide says the opposite of the recording
- [ ] The bandwidth limit and the holdoff on the scope
- [ ] Auto, Normal and Single; with several channels on, how far apart the channels' captures are
      in Auto and Normal (whether `STOP`, fetch all, run again is better)
- [ ] Half an hour at the 0.5 s pause without a hang; then a shorter pause, step by step
- [ ] Pulling the network cable and putting it back; switching the scope off and on
- [ ] Knobs turned on the scope are followed; an offset beyond its limits
- [ ] Auto set, at home with the VDS1022 too: bandwidth limit is not shown for it

### Runs 78 and 79 (2026-12-12): four channels
- [ ] VDS1022: the window is as before (two cards, keys 1 and 2, saved settings from 0.6.4 open)

### Run 77 (2026-12-12): lists and controls from the scope
On the VDS1022, a look at the window (the automated tests and the bench say the same):
- [ ] The program starts with the ranges, timebase and trigger you left it with
- [ ] Volts/div and timebase by the arrows, the list, the wheel and the keys, to both ends
- [ ] Unplug the scope and plug it in again: the settings stay, the external trigger and
      video too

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
- [ ] Probe compensation, "Several" trimmers (run 103), needs a fast scope (500 MS/s or more) and
      a probe with a screw at the head: not tried on any. On the VDS1022 only: "Several" shows
      the one screw and says why. With a fast probe: the three screws in order, each verdict
      moving the right way (rounded left, peaked right), the picture of the edge with the
      ideal one over it, and the band limits (`probecomp::BANDS`) sensible for that probe.
      The test generator cannot make the edge fast enough.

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
- [ ] Note what worked in docs/hardware-facts.md under the verified facts, or report that it never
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
