// What drives each pin: a steady level, the LED timer (square waves), the cosine
// generator or the DAC.
#pragma once

#include <cstdint>
#include <string>

#include "wave.h"

namespace outputs {

constexpr int PIN[2] = {25, 26};

void begin();
// Let go of a channel and hold it low.
void release(int ch);
void off();

// Each returns what was set up, starting with "OK", or "ERR …".
std::string level(int ch, bool high);
std::string dc(int ch, double volts);
std::string square(int ch, uint32_t hz, double duty);
// Both channels from one timer, channel 2 later than channel 1 by `delayNs`.
std::string pair(uint32_t hz, double duty, uint64_t delayNs);
// `attenuation` in dB: 0, 6, 12 or 18. Both channels share the frequency.
std::string sine(int ch, uint32_t hz, int attenuation, bool inverted);

// A wave made sample by sample (see wave.h), and its size changed while it runs.
std::string wave(int ch, const siggen::Wave& w);
std::string ramp(int ch, float vpp, float seconds);
// Start the bursts that wait and move the steps, on both channels.
std::string fire();
// Let go of the pin altogether: neither driven nor pulled.
std::string floating(int ch);

}  // namespace outputs
