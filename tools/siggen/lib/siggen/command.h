// The text commands: one per line, words separated by spaces, options as key=value.
#pragma once

#include <cstdint>
#include <initializer_list>
#include <map>
#include <string>
#include <vector>

#include "pattern.h"

namespace siggen {

struct Command {
    std::string name;
    std::vector<std::string> args;
    std::map<std::string, std::string> options;

    // The first option that is not in the list, or "".
    std::string unknownOption(std::initializer_list<const char*> known) const;
};
Command parseCommand(const std::string& line);

// A whole number, decimal or 0x…, up to `max`.
bool parseNumber(const std::string& text, uint64_t max, uint64_t& out);
// A decimal number such as 3.3 or 50.
bool parseDecimal(const std::string& text, double& out);
// A time with its unit: 150ns, 5us, 2.5ms, 1s.
bool parseTime(const std::string& text, uint64_t& ns);
// Hertz, with an optional k or M.
bool parseFrequency(const std::string& text, double& hz);
// A word in hexadecimal, without 0x.
bool parseHex(const std::string& text, uint16_t& out);
// "1" or "2" to channel 0 or 1.
bool parseChannel(const std::string& text, int& ch);
// Such as 8N1, 7E2, 9O1.
bool parseFormat(const std::string& text, Uart& cfg);

// Whether a command builds the pattern: clear, uart, i2c, spi, pulse.
bool isPatternCommand(const std::string& name);
// Carry one out. Returns why it was refused, or "".
std::string applyPattern(Pattern& p, const Command& c);

// Settings of an ESP32 LEDC timer fed with 80 MHz.
struct LedcPlan {
    // Duty resolution.
    uint8_t bits;
    // The clock divider in 1/256.
    uint32_t divider;
    double hz;
};
// The settings closest to `hz` (whole hertz, 1 Hz to 20 MHz), with fine duty steps.
bool planLedc(uint32_t hz, LedcPlan& plan);

}  // namespace siggen
