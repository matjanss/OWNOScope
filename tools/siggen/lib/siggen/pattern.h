// A digital waveform on the two outputs, and the encoders that build it.
// Portable: no hardware here, so it can be tested on the PC.
#pragma once

#include <cstddef>
#include <cstdint>
#include <vector>

namespace siggen {

// Channels are 0 and 1 here, 1 and 2 in commands.
constexpr int CHANNELS = 2;
// The player cannot place changes closer together than this.
constexpr uint64_t MIN_STEP_NS = 150;
// Longest pattern the player takes.
constexpr uint64_t MAX_LENGTH_NS = 4000000000ULL;
constexpr size_t MAX_EDGES = 4000;

// The levels of both channels from a moment on: bit 0 is channel 0. A time fits in
// 32 bits (4.29 s), and the memory for 4000 changes is only there if it does.
struct Step {
    uint32_t ns;
    uint8_t levels;
};
static_assert(MAX_LENGTH_NS <= UINT32_MAX, "times do not fit");

class Pattern {
public:
    void clear() { *this = Pattern(); }
    bool empty() const { return edges_.empty(); }
    size_t edgeCount() const { return edges_.size(); }

    // Level of a channel before its first change.
    bool idle(int ch) const { return idle_[ch]; }
    // False if the channel already holds a waveform with the other idle level.
    bool setIdle(int ch, bool level);
    void set(int ch, uint64_t ns, bool level);

    // Where the next waveform on a channel begins.
    uint64_t end(int ch) const { return end_[ch]; }
    void setEnd(int ch, uint64_t ns);
    uint64_t length() const { return end_[0] > end_[1] ? end_[0] : end_[1]; }

    uint8_t idleLevels() const { return (idle_[0] ? 1 : 0) | (idle_[1] ? 2 : 0); }
    // The changes in time order, both channels merged.
    std::vector<Step> compile() const;
    // Why the pattern cannot be played, or nullptr.
    const char* check() const;

    // An I2C transfer without a stop is waiting for the next one.
    bool busHeld = false;

private:
    struct Edge {
        uint32_t ns;
        uint8_t ch;
        bool level;
    };
    // Mutable: compiling sorts them where they are, as a copy would not fit.
    mutable std::vector<Edge> edges_;
    bool idle_[CHANNELS] = {false, false};
    bool used_[CHANNELS] = {false, false};
    uint64_t end_[CHANNELS] = {0, 0};
};

// The encoders return why they refuse, or nullptr. `at` is the start; each begins no
// earlier than the end of what its channels already hold.

enum class Parity { None, Even, Odd };
// Deliberate mistakes, for testing error detection.
enum class Fault { None, Parity, Stop };

struct Uart {
    uint32_t baud = 9600;
    uint8_t dataBits = 8;
    Parity parity = Parity::None;
    uint8_t stopBits = 1;
    bool msbFirst = false;
    // RS-232 sense: the line idles low and every bit is inverted.
    bool idleLow = false;
    // Extra idle bits between words.
    uint32_t gapBits = 0;
    Fault fault = Fault::None;
    // Which word gets the fault.
    size_t faultWord = 0;
};
// One line, with two idle bits before and after.
const char* addUart(Pattern& p, int ch, const Uart& cfg, const std::vector<uint16_t>& words, uint64_t at = 0);

struct I2c {
    uint32_t rate = 100000;
    uint8_t address = 0x50;
    bool read = false;
    bool stop = true;
    // Byte that is not acknowledged: 0 is the address, 1 the first data byte; -1 none.
    // The last byte of a read is never acknowledged, as a controller does it.
    int nack = -1;
};
// SCL on channel 0, SDA on channel 1.
const char* addI2c(Pattern& p, const I2c& cfg, const std::vector<uint16_t>& data, uint64_t at = 0);

struct Spi {
    uint32_t rate = 100000;
    uint8_t mode = 0;
    uint8_t bits = 8;
    bool msbFirst = true;
    // Pause of the clock after each word; 0 sends the words back to back.
    uint64_t pauseNs = 0;
};
// Clock on channel 0, data on channel 1.
const char* addSpi(Pattern& p, const Spi& cfg, const std::vector<uint16_t>& words, uint64_t at = 0);

struct Can {
    uint32_t rate = 500000;
    // 11 bits, or 29 when extended.
    uint32_t id = 0x123;
    bool extended = false;
    // A remote frame asks for data: it has a length but no bytes.
    bool remote = false;
    uint8_t length = 0;
    // Send the acknowledge bit too, as another node on the bus would.
    bool ack = true;
    // Deliberate mistakes: a wrong check sum, or an error frame after the identifier.
    bool badCrc = false;
    bool errorFrame = false;
};
// One frame as a transceiver's receive line shows it: high at rest and for ones.
const char* addCan(Pattern& p, int ch, const Can& cfg, const std::vector<uint16_t>& data, uint64_t at = 0);

struct Lin {
    uint32_t baud = 19200;
    // Identifier, 0 to 0x3F; its parity bits are added.
    uint8_t id = 0;
    // The check sum takes in the identifier (LIN 2) or only the data (LIN 1).
    bool enhanced = true;
    uint8_t breakBits = 13;
    bool badChecksum = false;
    bool badParity = false;
};
// A frame header and, when there is data, the response with its check sum.
const char* addLin(Pattern& p, int ch, const Lin& cfg, const std::vector<uint16_t>& data, uint64_t at = 0);

// A reset, the presence pulse of a device if `presence`, and the bytes.
const char* addOneWire(Pattern& p, int ch, bool presence, const std::vector<uint16_t>& data, uint64_t at = 0);

// `count` high pulses of `widthNs`, each followed by `gapNs` low.
const char* addPulses(Pattern& p, int ch, uint64_t widthNs, uint64_t gapNs, uint32_t count, uint64_t at = 0);

}  // namespace siggen
