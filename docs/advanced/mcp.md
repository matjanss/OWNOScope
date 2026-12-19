# AI agents (MCP)

[Manual](../README.md) › AI agents

The [Model Context Protocol](https://modelcontextprotocol.io) (MCP) lets an AI agent use
tools on your computer. `ownoscope --mcp` is an MCP server (over standard input and
output) with tools for the scope, so that an agent can set it up, measure and look at
signals: for instance while helping you debug a circuit.

## Starting it

    ownoscope --mcp                              # opens the scope itself
    ownoscope --mcp --demo                       # the demo signal
    ownoscope --mcp --connect 127.0.0.1:5025     # drives a window or --scpi

Only one program can use the scope. **To watch what the agent does**, switch
[remote control](remote-control.md#switching-it-on) on in the window's settings and use
`--connect`: the agent's changes then appear in your window.

You do not start the server yourself; the agent's program does. With Claude Code, for
example:

    claude mcp add ownoscope -- /path/to/ownoscope --mcp --connect 127.0.0.1:5025

Other MCP clients take the same program and arguments in their configuration.

## Tools

| Tool | What it does |
| --- | --- |
| `scope_status` | Connection state and all settings |
| `scope_configure` | Changes channels, timebase, trigger and acquisition |
| `scope_control` | Run, stop, single, force, auto set, reset |
| `scope_measure` | One capture's readings per channel |
| `scope_waveform` | One capture's samples |
| `generator_set` | Chooses a [signal source](../features/generator.md) and sets its shape, frequency, level and output |
| `generator_impedance` | A sweep through a reference resistor in series with a device: its impedance and phase per point, and a driver's Thiele-Small parameters where the curve has a resonance peak |
| `generator_sine_sweep` | An [exponential sine sweep](../features/audio-tests.md#sweep) played by the sound output and recorded on one channel: the response, each harmonic and THD per frequency |
| `generator_tone_test` | A [distortion test signal](../features/audio-tests.md#multitone) (SMPTE, DIN, CCIF, swept pair, multitone, noise of a crest factor) played by the sound output and recorded on one channel: the figures and the rows of the spectrum, tones and products |
| `generator_sweep` | A stepped sweep through something wired from the source to CH1 and its output to CH2: frequency, gain and phase per point |
| `scope_command` | Any [remote control command](remote-control.md#commands), for what the other tools do not cover |

Long waveforms are reduced to pairs of lowest and highest values, so that short pulses
stay visible: 500 values unless more are asked for, up to 5000.

## Things to ask

- "Run auto set and tell me what is on both channels."
- "Is the pulse width on CH1 within 5 % of 1 ms? Check ten captures."
- "Trigger on the falling edge of CH2 and show me what CH1 does around it."

The agent can change the scope's settings, but it cannot move your probes: check the
wiring yourself, and check what it concludes against the screen.
