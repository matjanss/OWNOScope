// Waves made sample by sample through the DAC: a chosen size and offset, with noise,
// spikes and a hum on top, and a size that can be stepped or ramped while they run.
#pragma once

#include <cstdint>
#include <string>

#include "command.h"

namespace siggen {

enum class Shape { Square, Sine, Flat };

struct Wave {
    Shape shape = Shape::Flat;
    float hz = 1000;
    // Volts from the lowest to the highest point, and the middle.
    float vpp = 0;
    float offset = 1.65f;
    // Noise from -noise to +noise volts.
    float noise = 0;
    // A sine on top, volts from its lowest to its highest point.
    float hum = 0;
    float humHz = 50;
    // One sample this many volts higher, every so many seconds.
    float spike = 0;
    float spikeEvery = 1;
};

// Where a running wave is.
struct WaveState {
    // Parts of a period gone by.
    float phase = 0;
    float humPhase = 0;
    float sinceSpike = 0;
    // The size now, where it is going and how fast (volts a second).
    float vpp = 0;
    float target = 0;
    float rate = 0;
    uint32_t random = 0x9E3779B9u;
};

// Read "wave <ch> <square|sine|flat> <hz> <vpp> [...]". Returns why it was refused, or "".
std::string parseWave(const Command& c, int& ch, Wave& wave);
// Read "ramp <ch> <vpp> [time=0ms]".
std::string parseRamp(const Command& c, int& ch, float& vpp, float& seconds);

WaveState startWave(const Wave& wave);
// Change the size to `vpp` over `seconds`; 0 at once.
void rampWave(WaveState& state, float vpp, float seconds);
// The DAC code (0 to 255 for 0 to 3.3 V) of the next sample, `dt` seconds after the last.
uint8_t nextSample(const Wave& wave, WaveState& state, float dt);

}  // namespace siggen
