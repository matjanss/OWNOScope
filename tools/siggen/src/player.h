// Plays a compiled pattern on the two pins, over and over, from the second core.
#pragma once

#include <cstdint>
#include <vector>

#include "pattern.h"

namespace player {

void begin(int pin1, int pin2);
// Start repeating a pattern; `periodNs` from start to start (at least 1 ms of rest).
void start(const std::vector<siggen::Step>& steps, uint8_t idle, uint64_t lengthNs, uint64_t periodNs);
// Stop, and return once the pins are no longer touched.
void stop();
bool running();

}  // namespace player
