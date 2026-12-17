// Runs the DAC waves: the second core computes the samples and DMA puts them out, one
// stream for whichever channels have a wave.
#pragma once

#include "esp_err.h"
#include "wave.h"

namespace waves {

// Samples a second on each channel.
constexpr uint32_t RATE = 400000;

void begin();
// Start a wave on a channel.
esp_err_t start(int ch, const siggen::Wave& wave);
// Whether a channel has a wave.
bool driving(int ch);
// Fire both channels at the same sample. False if neither has a wave that waits for it.
bool fire();
// False if the channel has no wave.
bool ramp(int ch, float vpp, float seconds);
// Stop, and return once the channel's DAC is let go of.
void stop(int ch);

}  // namespace waves
