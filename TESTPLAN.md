# OWNOScope test plan

Two kinds of tests: those run without anyone at the bench (results recorded here),
and those that need you, the scope and some signals (section "Your tests").

## How to run the automated checks

    cargo fmt --check
    cargo clippy --all-targets
    cargo test
    cargo test -- --ignored          # firmware downloads, needs internet
    ./target/release/owonscope --probe
    OWNOSCOPE_LIVE=1 ./target/release/owonscope --screenshot shots/live.png

## Done on the real scope

| Date | Test | Result |
| --- | --- | --- |
| 2026-11-29 | First start after a power cycle: firmware question, download, upload (board V5.0.1) | Pass (done by you) |
| 2026-11-29 | `--probe` with checked command replies: all settings accepted | Pass |
| 2026-11-29 | Live view: open CH2 input (about 4 counts of noise) shows no frequency or delay | Pass |
| 2026-11-29 | Live view: signal above the screen range marks CH1 readings in red | Pass |

## Your tests

<!-- added per feature below -->

### Readings and control
- [ ] Unplug the scope while running: status changes to demo, the error text disappears,
      delay statistics restart. Plug it in again: it reconnects by itself.
- [ ] Press Stop, then change time/div, cursors and the delay setup: readings follow.
- [ ] Switch off the trigger source channel: the trigger moves to the other channel.
- [ ] Quit the app while it runs: the scope stops (trigger output / activity stops).
- [ ] Math ÷ with CH2 crossing zero: the trace has gaps, not spikes to zero.
- [ ] Fastest timebases (20–200 ns/div) with a fast edge: is the trace steady at the
      trigger point?
