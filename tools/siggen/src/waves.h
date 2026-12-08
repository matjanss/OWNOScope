// Runs the DAC waves from the second core, one sample on both channels every 50 us.
#pragma once

#include "wave.h"

namespace waves {

void begin();
// Start a wave on a channel whose DAC is open.
void start(int ch, const siggen::Wave& wave);
// False if the channel has no wave.
bool ramp(int ch, float vpp, float seconds);
// Stop, and return once the channel's DAC is no longer written.
void stop(int ch);

}  // namespace waves
