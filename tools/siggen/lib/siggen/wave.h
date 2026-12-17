// Waves made sample by sample through the DAC: a chosen size and offset, with noise,
// spikes and a hum on top, and a size that can be stepped or ramped while they run.
#pragma once

#include <cstddef>
#include <cstdint>
#include <string>

#include "command.h"

namespace siggen {

// Step holds one of its two ends and goes to the other at each `fire`.
enum class Shape { Square, Sine, Flat, Triangle, Up, Down, Step };

// Cycles of the wave, or a time of it, and the middle for the rest of the period.
enum class Burst { None, Cycles, Gate };

// The wave changed by a second, slower one: its size or frequency by a sine (AM, FM), or
// keyed there and back between two frequencies, two phases or on and off.
enum class Mod { None, Am, Fm, Fsk, Psk, Ask };

// One step of a sequence: a frequency and a size for so long.
struct SeqStep {
    float hz;
    float vpp;
    float seconds;
};
constexpr size_t MAX_STEPS = 64;

struct Wave {
    Shape shape = Shape::Flat;
    float hz = 1000;
    // Volts from the lowest to the highest point, and the middle.
    float vpp = 0;
    float offset = 1.65f;
    // The part of a period a square spends high, in percent.
    float duty = 50;
    // Degrees ahead of the other channel, where both have the same frequency.
    float phase = 0;
    // Noise from -noise to +noise volts, and the same with most of it low (pink).
    float noise = 0;
    float pink = 0;
    // A sine on top, volts from its lowest to its highest point.
    float hum = 0;
    float humHz = 50;
    // One sample this many volts higher, every so many seconds.
    float spike = 0;
    float spikeEvery = 1;
    Burst burst = Burst::None;
    uint32_t cycles = 1;
    // Seconds on (Gate) and from one burst to the next.
    float gate = 0.001f;
    float period = 0.01f;
    // Once after each `fire`, not every period.
    bool once = false;
    Mod mod = Mod::None;
    // Times a second the modulation goes round.
    float rate = 10;
    // AM's depth in percent, FM's deviation and FSK's other frequency in hertz, PSK's
    // shift in degrees.
    float depth = 50;
    float dev = 100;
    float to = 2000;
    float shift = 180;
    // Steps gone through in turn, each with its own `hz` and `vpp`. Not owned: they
    // stay as long as the wave runs.
    const SeqStep* steps = nullptr;
    size_t stepCount = 0;
    bool repeat = false;
};

// Where a running wave is. Phases are in parts of 2^64 of a period.
struct WaveState {
    uint64_t phase = 0;
    uint64_t humPhase = 0;
    // Samples since the last spike, and of the spike still to come.
    uint32_t sinceSpike = 0;
    uint32_t spikeLeft = 0;
    // The size now, where it is going and how fast (volts a second).
    float vpp = 0;
    float target = 0;
    float rate = 0;
    uint32_t random = 0x9E3779B9u;
    // Pink noise: rows of white noise, each changed half as often as the one before.
    static constexpr int ROWS = 12;
    int32_t row[ROWS] = {};
    int32_t rows = 0;
    uint32_t count = 0;
    // Samples into the burst's period, and whether one is running.
    uint32_t burstAt = 0;
    bool running = false;
    uint64_t modPhase = 0;
    // The step of a sequence, and the samples gone by in it.
    size_t stepAt = 0;
    uint32_t stepSamples = 0;
    // Where a Step is.
    bool high = false;
};

// How long a spike lasts.
constexpr float SPIKE_SECONDS = 50e-6f;

// Read "wave <ch> <square|sine|flat|triangle|up|down> <hz> <vpp> [...]". Returns why it was refused, or "".
std::string parseWave(const Command& c, int& ch, Wave& wave);
// Read "seq add <hz> <vpp> <time>" into a step.
std::string parseStep(const Command& c, SeqStep& step);
// Read "ramp <ch> <vpp> [time=0ms]".
std::string parseRamp(const Command& c, int& ch, float& vpp, float& seconds);

WaveState startWave(const Wave& wave);
// A burst that waits starts; a Step goes to its other end.
void fire(const Wave& wave, WaveState& state);
// Change the size to `vpp` over `seconds`; 0 at once.
void rampWave(WaveState& state, float vpp, float seconds);
// The next `count` DAC codes (0 to 255 for 0 to 3.3 V), `dt` seconds apart, written to
// every `stride`th byte of `out`. A ramping size moves once for the whole block.
void fill(const Wave& wave, WaveState& state, float dt, uint8_t* out, size_t count, size_t stride = 1);
// One sample of it.
uint8_t nextSample(const Wave& wave, WaveState& state, float dt);

}  // namespace siggen
