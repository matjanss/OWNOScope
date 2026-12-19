# Glossary

Words the manual uses, in alphabetical order, with the page that explains each most.

**AC coupling.** The channel passes only changes: a steady (DC) part is blocked, so a small
ripple can be shown at a high sensitivity. See [Channels](features/acquisition.md).

**Alternate trigger.** Each channel gets its own trigger in turn, so two unrelated signals can
both be steady on the screen. [Triggers](features/triggers.md).

**Auto set.** One button that picks volts/div, time/div and trigger from the signal.
[Channels](features/acquisition.md).

**Averaging.** Adding several captures and dividing: random noise falls, the repeating signal
stays. [Channels](features/acquisition.md).

**Baud.** Symbols per second on a serial line. [Decoding](features/decoding.md).

**Bode plot.** Gain and phase of a circuit against frequency. [Bode plot](features/bode.md).

**Coherence.** A number from 0 to 1 saying how much of the output follows the input at a
frequency; low coherence means noise or distortion, and the point is not trusted.
[Bode plot](features/bode.md).

**Coupling.** How a channel is joined to its input: DC (everything), AC (no steady part) or
GND. [Channels](features/acquisition.md).

**Crest factor.** Peak value divided by RMS value: 1.41 for a sine, 1 for a square,
about 3 to 4 for noise. [Audio tests](features/audio-tests.md#multitone).

**Duty cycle.** The part of a period a square wave is high, in per cent.

**Eye diagram.** Many bits of a data signal drawn on top of each other, so that its quality
shows as the opening of the "eye". [Signal analysis](features/signal-analysis.md#eye-diagram).

**FFT.** The calculation that turns a trace into a spectrum. [Spectrum](features/spectrum.md).

**Holdoff.** A time after a trigger in which the next one is not accepted, to keep a
repeating burst steady. [Triggers](features/triggers.md).

**IMD (intermodulation distortion).** New frequencies that appear when two tones go through a
non-linear circuit, at sums and differences of the tones. [Audio tests](features/audio-tests.md#multitone).

**Jitter.** The unsteadiness of edges in time. [Signal analysis](features/signal-analysis.md#jitter).

**Level (trigger).** The voltage an edge must cross to trigger. [Triggers](features/triggers.md).

**Peak detect.** Keeping the lowest and highest sample of each pair, so that pulses shorter
than a sample are still seen. [Channels](features/acquisition.md).

**Pre-trigger.** The part of a capture before the trigger point. [Triggers](features/triggers.md).

**Probe factor (×1, ×10).** How much the probe divides the signal; the channel's setting must
match. [Channels](features/acquisition.md).

**Roll mode.** At 500 ms/div and slower the trace scrolls across the screen as samples
arrive. [Channels](features/acquisition.md).

**Sample rate.** Samples per second; with the record length it follows from the time/div.

**Scrollback.** The program's memory of what the scope saw, for looking back.
[Scrollback](features/history-testing.md#scrollback).

**Shunt.** A small, known resistor put in the current's path; the voltage across it is the
current times its resistance. [Charge counting](features/recording.md#charge-counting).

**THD (total harmonic distortion).** The harmonics of a tone relative to the tone.
[Spectrum](features/spectrum.md).

**Thiele-Small parameters (Fs, Qts, Vas…).** The numbers that describe a loudspeaker driver.
[Audio tests](features/audio-tests.md#impedance).

**Trigger point.** The sample where the trigger condition was met; time zero of a capture.
[Triggers](features/triggers.md).
