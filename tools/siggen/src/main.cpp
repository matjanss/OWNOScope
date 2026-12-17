// OWNO Scope test signal generator: text commands over USB serial, signals on GPIO25
// (scope CH1) and GPIO26 (CH2). See README.md for the commands.
#include <Arduino.h>
#include <cmath>
#include <string>

#include "command.h"
#include "outputs.h"
#include "player.h"
#include "wave.h"
#include "waves.h"

namespace {

constexpr const char* NAME = "owonscope-siggen 1";
constexpr size_t MAX_LINE = 1000;

siggen::Pattern pattern;
// The steps a `wave` with `seq=` goes through.
siggen::SeqStep sequence[siggen::MAX_STEPS];
size_t sequenceLength = 0;
std::string line;
bool overflow = false;

const char* HELP =
    "id | off | stop\n"
    "level <ch> <0|1>\n"
    "dc <ch> <volts>\n"
    "square <ch> <hz> [duty=50]\n"
    "pair <hz> [duty=50] [delay=0ns]\n"
    "sine <ch> <hz> [atten=0|6|12|18] [phase=0|180]\n"
    "wave <ch> <square|sine|flat|triangle|up|down> <hz> <vpp> [offset=1.65] [duty=50] [phase=0] [noise=0] [pink=0]\n"
    "     [hum=0] [humhz=50] [spike=0] [every=1s]\n"
    "     [burst=n | gate=t] [period=t] [once=0]; shape step: an edge at each fire\n"
    "     [mod=am|fm|fsk|psk|ask rate=10 depth=50 dev=100 to=2k shift=180] [seq=once|loop]\n"
    "seq clear | seq add <hz> <vpp> <time>\n"
    "ramp <ch> <vpp> [time=0ms]\n"
    "fire\n"
    "float <ch>\n"
    "clear\n"
    "uart <ch> <baud> <format> <hex>... [order=lsb|msb] [idle=high|low] [gap=bits] [fault=parity|stop] [word=n] [at=t]\n"
    "i2c <address> <w|r> <hex>... [rate=100k] [stop=0|1] [nack=n] [at=t]\n"
    "spi <hex>... [rate=100k] [mode=0..3] [bits=8] [order=msb|lsb] [pause=t] [at=t]\n"
    "can <ch> <hex id> [hex]... [rate=500k] [ext=0|1] [remote=0|1] [length=n] [ack=0|1] [fault=crc|error] [at=t]\n"
    "lin <ch> <hex id> [hex]... [baud=19200] [checksum=enhanced|classic] [break=bits] [fault=checksum|parity] [at=t]\n"
    "onewire <ch> [hex]... [presence=0|1] [at=t]\n"
    "pulse <ch> <width> <gap> [count=n] [at=t]\n"
    "run [period=t]";

// A pattern needs both pins as plain outputs.
void playPattern(uint64_t periodNs) {
    outputs::off();
    player::start(pattern.compile(), pattern.idleLevels(), pattern.length(), periodNs);
}

// Anything that drives a pin by other means ends the pattern first.
void takePins() { player::stop(); }

std::string ok(const char* fmt, ...) {
    char buffer[200];
    va_list args;
    va_start(args, fmt);
    vsnprintf(buffer, sizeof buffer, fmt, args);
    va_end(args);
    return std::string("OK ") + buffer;
}

std::string handle(const siggen::Command& c) {
    using namespace siggen;
    if (isPatternCommand(c.name)) {
        const std::string error = applyPattern(pattern, c);
        if (!error.empty()) return "ERR " + error;
        return ok("length=%lluns changes=%u", static_cast<unsigned long long>(pattern.length()),
                  static_cast<unsigned>(pattern.edgeCount()));
    }
    const std::vector<std::string>& a = c.args;
    auto options = [&](std::initializer_list<const char*> known) {
        const std::string unknown = c.unknownOption(known);
        return unknown.empty() ? std::string() : "ERR unknown option " + unknown;
    };
    auto option = [&](const char* key, const char* fallback) {
        const auto found = c.options.find(key);
        return found == c.options.end() ? std::string(fallback) : found->second;
    };
    std::string bad;
    int ch = 0;
    double hz = 0, duty = 50;

    if (c.name == "id") return ok("%s", NAME);
    if (c.name == "help") {
        Serial.println(HELP);
        return "OK";
    }
    if (c.name == "off") {
        takePins();
        outputs::off();
        return "OK off";
    }
    if (c.name == "stop") {
        takePins();
        return "OK stopped";
    }
    if (c.name == "level") {
        if (a.size() != 2 || !parseChannel(a[0], ch) || (a[1] != "0" && a[1] != "1") || !c.options.empty()) {
            return "ERR use: level <1|2> <0|1>";
        }
        takePins();
        return outputs::level(ch, a[1] == "1");
    }
    if (c.name == "dc") {
        double volts;
        if (a.size() != 2 || !parseChannel(a[0], ch) || !parseDecimal(a[1], volts) || !c.options.empty()) {
            return "ERR use: dc <1|2> <volts>";
        }
        takePins();
        return outputs::dc(ch, volts);
    }
    if (c.name == "square") {
        if (!(bad = options({"duty"})).empty()) return bad;
        if (a.size() != 2 || !parseChannel(a[0], ch) || !parseFrequency(a[1], hz) || hz > 4e9 ||
            !parseDecimal(option("duty", "50"), duty)) {
            return "ERR use: square <1|2> <hz> [duty=50]";
        }
        takePins();
        return outputs::square(ch, static_cast<uint32_t>(std::llround(hz)), duty);
    }
    if (c.name == "pair") {
        if (!(bad = options({"duty", "delay"})).empty()) return bad;
        uint64_t delayNs = 0;
        if (a.size() != 1 || !parseFrequency(a[0], hz) || hz > 4e9 || !parseDecimal(option("duty", "50"), duty) ||
            !parseTime(option("delay", "0ns"), delayNs)) {
            return "ERR use: pair <hz> [duty=50] [delay=0ns]";
        }
        takePins();
        return outputs::pair(static_cast<uint32_t>(std::llround(hz)), duty, delayNs);
    }
    if (c.name == "sine") {
        if (!(bad = options({"atten", "phase"})).empty()) return bad;
        uint64_t atten = 0;
        const std::string phase = option("phase", "0");
        if (a.size() != 2 || !parseChannel(a[0], ch) || !parseFrequency(a[1], hz) || hz > 4e9 ||
            !parseNumber(option("atten", "0"), 18, atten) || (phase != "0" && phase != "180")) {
            return "ERR use: sine <1|2> <hz> [atten=0|6|12|18] [phase=0|180]";
        }
        takePins();
        return outputs::sine(ch, static_cast<uint32_t>(std::llround(hz)), static_cast<int>(atten), phase == "180");
    }
    if (c.name == "wave") {
        Wave w;
        const std::string error = parseWave(c, ch, w);
        if (!error.empty()) return "ERR " + error;
        if (c.options.count("seq")) {
            if (sequenceLength == 0) return "ERR no steps: seq add first";
            w.steps = sequence;
            w.stepCount = sequenceLength;
        }
        takePins();
        return outputs::wave(ch, w);
    }
    if (c.name == "ramp") {
        float vpp = 0, seconds = 0;
        const std::string error = parseRamp(c, ch, vpp, seconds);
        if (!error.empty()) return "ERR " + error;
        return outputs::ramp(ch, vpp, seconds);
    }
    if (c.name == "fire") return outputs::fire();
    if (c.name == "seq") {
        if (c.args.size() == 1 && c.args[0] == "clear" && c.options.empty()) {
            sequenceLength = 0;
            return "OK seq cleared";
        }
        SeqStep step;
        const std::string error = parseStep(c, step);
        if (!error.empty()) return "ERR " + error;
        if (sequenceLength >= MAX_STEPS) return "ERR 64 steps at most";
        sequence[sequenceLength++] = step;
        return ok("seq steps=%u", static_cast<unsigned>(sequenceLength));
    }
    if (c.name == "float") {
        if (a.size() != 1 || !parseChannel(a[0], ch) || !c.options.empty()) return "ERR use: float <1|2>";
        takePins();
        return outputs::floating(ch);
    }
    if (c.name == "run") {
        if (!(bad = options({"period"})).empty()) return bad;
        uint64_t period = 0;
        if (!a.empty() || !parseTime(option("period", "0ns"), period) || period > 60000000000ULL) {
            return "ERR use: run [period=t]";
        }
        if (const char* why = pattern.check()) return std::string("ERR ") + why;
        playPattern(period);
        const uint64_t shortest = pattern.length() + 1000000;
        return ok("running length=%lluns period~%lluns", static_cast<unsigned long long>(pattern.length()),
                  static_cast<unsigned long long>(period > shortest ? period : shortest));
    }
    return "ERR unknown command (help lists them)";
}

}  // namespace

void setup() {
    outputs::begin();
    player::begin(outputs::PIN[0], outputs::PIN[1]);
    waves::begin();
    Serial.setRxBufferSize(2048);
    Serial.begin(115200);
    Serial.printf("\nREADY %s\n", NAME);
}

// Every line gets one answer that starts with OK or ERR.
void loop() {
    while (Serial.available()) {
        const char c = Serial.read();
        if (c == '\n' || c == '\r') {
            if (overflow) {
                Serial.println("ERR line too long");
            } else if (!line.empty()) {
                Serial.println(handle(siggen::parseCommand(line)).c_str());
            }
            line.clear();
            overflow = false;
        } else if (line.size() < MAX_LINE) {
            line += c;
        } else {
            overflow = true;
        }
    }
    delay(1);
}
