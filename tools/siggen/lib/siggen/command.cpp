#include "command.h"

#include <cctype>
#include <cmath>
#include <cstdlib>

namespace siggen {

std::string Command::unknownOption(std::initializer_list<const char*> known) const {
    for (const auto& option : options) {
        bool found = false;
        for (const char* k : known) found = found || option.first == k;
        if (!found) return option.first;
    }
    return "";
}

Command parseCommand(const std::string& line) {
    Command c;
    size_t i = 0;
    while (i < line.size()) {
        if (std::isspace(static_cast<unsigned char>(line[i]))) {
            i++;
            continue;
        }
        size_t j = i;
        while (j < line.size() && !std::isspace(static_cast<unsigned char>(line[j]))) j++;
        const std::string word = line.substr(i, j - i);
        const size_t equals = word.find('=');
        if (c.name.empty()) {
            c.name = word;
        } else if (equals != std::string::npos) {
            c.options[word.substr(0, equals)] = word.substr(equals + 1);
        } else {
            c.args.push_back(word);
        }
        i = j;
    }
    return c;
}

bool parseNumber(const std::string& text, uint64_t max, uint64_t& out) {
    if (text.empty() || !std::isdigit(static_cast<unsigned char>(text[0]))) return false;
    const bool hex = text.size() > 2 && text[0] == '0' && (text[1] == 'x' || text[1] == 'X');
    char* end = nullptr;
    const unsigned long long v = std::strtoull(text.c_str(), &end, hex ? 16 : 10);
    if (*end != '\0' || v > max) return false;
    out = v;
    return true;
}

namespace {

// A non-negative number at the start of `text`; `rest` is what follows it.
bool leading(const std::string& text, double& value, std::string& rest) {
    if (text.empty() || !(std::isdigit(static_cast<unsigned char>(text[0])) || text[0] == '.')) return false;
    char* end = nullptr;
    value = std::strtod(text.c_str(), &end);
    if (end == text.c_str() || !std::isfinite(value)) return false;
    rest = end;
    return true;
}

}  // namespace

bool parseDecimal(const std::string& text, double& out) {
    std::string rest;
    return leading(text, out, rest) && rest.empty();
}

bool parseTime(const std::string& text, uint64_t& ns) {
    double value;
    std::string unit;
    if (!leading(text, value, unit)) return false;
    double scale;
    if (unit == "ns") {
        scale = 1;
    } else if (unit == "us") {
        scale = 1e3;
    } else if (unit == "ms") {
        scale = 1e6;
    } else if (unit == "s") {
        scale = 1e9;
    } else {
        return false;
    }
    if (value * scale > 1e12) return false;
    ns = static_cast<uint64_t>(std::llround(value * scale));
    return true;
}

bool parseFrequency(const std::string& text, double& hz) {
    double value;
    std::string unit;
    if (!leading(text, value, unit)) return false;
    if (unit == "k") {
        value *= 1e3;
    } else if (unit == "M") {
        value *= 1e6;
    } else if (!unit.empty()) {
        return false;
    }
    hz = value;
    return true;
}

bool parseHex(const std::string& text, uint16_t& out) {
    if (text.empty() || text.size() > 4) return false;
    for (char c : text) {
        if (!std::isxdigit(static_cast<unsigned char>(c))) return false;
    }
    out = static_cast<uint16_t>(std::strtoul(text.c_str(), nullptr, 16));
    return true;
}

bool parseChannel(const std::string& text, int& ch) {
    if (text != "1" && text != "2") return false;
    ch = text[0] - '1';
    return true;
}

bool parseFormat(const std::string& text, Uart& cfg) {
    if (text.size() != 3 || text[0] < '5' || text[0] > '9' || (text[2] != '1' && text[2] != '2')) return false;
    switch (text[1]) {
        case 'N': cfg.parity = Parity::None; break;
        case 'E': cfg.parity = Parity::Even; break;
        case 'O': cfg.parity = Parity::Odd; break;
        default: return false;
    }
    cfg.dataBits = text[0] - '0';
    cfg.stopBits = text[2] - '0';
    return true;
}

bool isPatternCommand(const std::string& name) {
    return name == "clear" || name == "uart" || name == "i2c" || name == "spi" || name == "can" || name == "lin" ||
           name == "onewire" || name == "pulse";
}

namespace {

// A CAN identifier: up to 29 bits in hexadecimal.
bool identifier(const std::string& text, uint32_t& out) {
    if (text.empty() || text.size() > 8) return false;
    for (char c : text) {
        if (!std::isxdigit(static_cast<unsigned char>(c))) return false;
    }
    out = static_cast<uint32_t>(std::strtoul(text.c_str(), nullptr, 16));
    return true;
}

// Reads options, remembering the first one that makes no sense.
struct Options {
    const Command& c;
    std::string error;

    bool has(const char* key) const { return c.options.count(key) > 0; }
    void bad(const char* key) {
        if (error.empty()) error = std::string("bad value for ") + key;
    }
    uint64_t number(const char* key, uint64_t fallback, uint64_t max) {
        uint64_t v = fallback;
        if (has(key) && !parseNumber(c.options.at(key), max, v)) bad(key);
        return v;
    }
    uint64_t time(const char* key, uint64_t fallback) {
        uint64_t v = fallback;
        if (has(key) && !parseTime(c.options.at(key), v)) bad(key);
        return v;
    }
    uint32_t frequency(const char* key, uint32_t fallback) {
        double v = fallback;
        if (has(key) && (!parseFrequency(c.options.at(key), v) || v > 4e9)) bad(key);
        return error.empty() ? static_cast<uint32_t>(std::llround(v)) : fallback;
    }
    // One of two words: false for the first, true for the second.
    bool choice(const char* key, const char* no, const char* yes, bool fallback) {
        if (!has(key)) return fallback;
        const std::string& v = c.options.at(key);
        if (v != no && v != yes) bad(key);
        return v == yes;
    }
};

bool words(const std::vector<std::string>& args, size_t from, std::vector<uint16_t>& out) {
    for (size_t i = from; i < args.size(); i++) {
        uint16_t w;
        if (!parseHex(args[i], w)) return false;
        out.push_back(w);
    }
    return true;
}

std::string text(const char* error) { return error ? error : ""; }

}  // namespace

std::string applyPattern(Pattern& p, const Command& c) {
    Options o{c, ""};
    std::string unknown;
    std::vector<uint16_t> data;
    if (c.name == "clear") {
        if (!c.args.empty() || !c.options.empty()) return "clear takes nothing";
        p.clear();
        return "";
    }
    if (c.name == "uart") {
        // uart <ch> <baud> <format> <hex>...
        unknown = c.unknownOption({"order", "idle", "gap", "fault", "word", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        Uart cfg;
        int ch;
        double baud;
        if (c.args.size() < 4 || !parseChannel(c.args[0], ch) || !parseFrequency(c.args[1], baud) || baud > 4e9 ||
            !parseFormat(c.args[2], cfg) || !words(c.args, 3, data)) {
            return "use: uart <1|2> <baud> <format> <hex>...";
        }
        cfg.baud = static_cast<uint32_t>(std::llround(baud));
        cfg.msbFirst = o.choice("order", "lsb", "msb", false);
        cfg.idleLow = o.choice("idle", "high", "low", false);
        cfg.gapBits = o.number("gap", 0, 10000);
        if (o.has("fault")) cfg.fault = o.choice("fault", "parity", "stop", false) ? Fault::Stop : Fault::Parity;
        cfg.faultWord = o.number("word", 0, MAX_EDGES);
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addUart(p, ch, cfg, data, at));
    }
    if (c.name == "i2c") {
        // i2c <address> <w|r> <hex>...
        unknown = c.unknownOption({"rate", "stop", "nack", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        I2c cfg;
        uint16_t address;
        if (c.args.size() < 2 || !parseHex(c.args[0], address) || address > 0x7f ||
            (c.args[1] != "w" && c.args[1] != "r") || !words(c.args, 2, data)) {
            return "use: i2c <hex address> <w|r> <hex>...";
        }
        cfg.address = address;
        cfg.read = c.args[1] == "r";
        cfg.rate = o.frequency("rate", cfg.rate);
        cfg.stop = o.choice("stop", "0", "1", true);
        if (o.has("nack")) cfg.nack = o.number("nack", 0, MAX_EDGES);
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addI2c(p, cfg, data, at));
    }
    if (c.name == "spi") {
        // spi <hex>...
        unknown = c.unknownOption({"rate", "mode", "bits", "order", "pause", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        Spi cfg;
        if (!words(c.args, 0, data)) return "use: spi <hex>...";
        cfg.rate = o.frequency("rate", cfg.rate);
        cfg.mode = o.number("mode", 0, 3);
        cfg.bits = o.number("bits", 8, 16);
        cfg.msbFirst = !o.choice("order", "msb", "lsb", false);
        cfg.pauseNs = o.time("pause", 0);
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addSpi(p, cfg, data, at));
    }
    if (c.name == "can") {
        // can <ch> <hex id> [hex]...
        unknown = c.unknownOption({"rate", "ext", "remote", "length", "ack", "fault", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        Can cfg;
        int ch;
        if (c.args.size() < 2 || !parseChannel(c.args[0], ch) || !identifier(c.args[1], cfg.id) ||
            !words(c.args, 2, data)) {
            return "use: can <1|2> <hex id> [hex]...";
        }
        cfg.rate = o.frequency("rate", cfg.rate);
        cfg.extended = o.choice("ext", "0", "1", false);
        cfg.remote = o.choice("remote", "0", "1", false);
        cfg.length = o.number("length", 0, 8);
        cfg.ack = o.choice("ack", "0", "1", true);
        if (o.has("fault")) {
            cfg.errorFrame = o.choice("fault", "crc", "error", false);
            cfg.badCrc = !cfg.errorFrame;
        }
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addCan(p, ch, cfg, data, at));
    }
    if (c.name == "lin") {
        // lin <ch> <hex id> [hex]...
        unknown = c.unknownOption({"baud", "checksum", "break", "fault", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        Lin cfg;
        int ch;
        uint16_t id;
        if (c.args.size() < 2 || !parseChannel(c.args[0], ch) || !parseHex(c.args[1], id) || id > 0x3f ||
            !words(c.args, 2, data)) {
            return "use: lin <1|2> <hex id 0-3f> [hex]...";
        }
        cfg.id = id;
        cfg.baud = o.frequency("baud", cfg.baud);
        cfg.enhanced = !o.choice("checksum", "enhanced", "classic", false);
        cfg.breakBits = o.number("break", cfg.breakBits, 40);
        if (o.has("fault")) {
            cfg.badParity = o.choice("fault", "checksum", "parity", false);
            cfg.badChecksum = !cfg.badParity;
        }
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addLin(p, ch, cfg, data, at));
    }
    if (c.name == "onewire") {
        // onewire <ch> [hex]...
        unknown = c.unknownOption({"presence", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        int ch;
        if (c.args.empty() || !parseChannel(c.args[0], ch) || !words(c.args, 1, data)) {
            return "use: onewire <1|2> [hex]...";
        }
        const bool presence = o.choice("presence", "0", "1", true);
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addOneWire(p, ch, presence, data, at));
    }
    if (c.name == "pulse") {
        // pulse <ch> <width> <gap> [count=n]
        unknown = c.unknownOption({"count", "at"});
        if (!unknown.empty()) return "unknown option " + unknown;
        int ch;
        uint64_t width, gap;
        if (c.args.size() != 3 || !parseChannel(c.args[0], ch) || !parseTime(c.args[1], width) ||
            !parseTime(c.args[2], gap)) {
            return "use: pulse <1|2> <width> <gap> [count=n]";
        }
        const uint64_t count = o.number("count", 1, MAX_EDGES);
        const uint64_t at = o.time("at", 0);
        if (!o.error.empty()) return o.error;
        return text(addPulses(p, ch, width, gap, count, at));
    }
    return "unknown command";
}

bool planLedc(uint32_t hz, LedcPlan& plan) {
    constexpr uint64_t CLOCK = 80000000;
    if (hz < 1 || hz > 20000000) return false;
    bool found = false;
    double bestError = 0;
    bool bestClean = false;
    for (int bits = 1; bits <= 20; bits++) {
        const uint64_t steps = static_cast<uint64_t>(hz) << bits;
        // Rounded as the ESP-IDF driver does it.
        const uint64_t divider = ((CLOCK << 8) + steps / 2) / steps;
        if (divider < 256 || divider >= (1u << 18)) continue;
        const double actual = static_cast<double>(CLOCK << 8) / (static_cast<double>(divider) * (1u << bits));
        const double error = std::fabs(actual - hz);
        // A fraction in the divider makes periods unequal by 12.5 ns. Avoid that where
        // duty and delay can still be set in steps of 100 ns or finer.
        const bool clean = divider % 256 == 0 && 1e9 / actual / (1u << bits) <= 100;
        const bool closer = error < bestError - 1e-9;
        const bool asClose = error < bestError + 1e-9;
        // Later candidates have finer steps.
        if (!found || closer || (asClose && (clean || !bestClean))) {
            plan = {static_cast<uint8_t>(bits), static_cast<uint32_t>(divider), actual};
            bestError = error;
            bestClean = clean;
            found = true;
        }
    }
    return found;
}

}  // namespace siggen
