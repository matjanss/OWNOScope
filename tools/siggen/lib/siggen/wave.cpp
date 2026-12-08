#include "wave.h"

#include <cmath>

namespace siggen {
namespace {

constexpr float FULL = 3.3f;
constexpr float TWO_PI_F = 6.2831853f;

// A number within a range, or false.
bool within(const std::string& text, double low, double high, float& out) {
    double v = 0;
    if (!parseDecimal(text, v) || v < low || v > high) return false;
    out = static_cast<float>(v);
    return true;
}

// -1 to 1, from a repeatable sequence.
float chance(uint32_t& x) {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    return static_cast<float>(x >> 8) / 8388608.0f - 1.0f;
}

void advance(float& phase, float by) {
    phase += by;
    phase -= std::floor(phase);
}

}  // namespace

std::string parseWave(const Command& c, int& ch, Wave& wave) {
    const char* use =
        "use: wave <1|2> <square|sine|flat> <hz> <vpp> [offset=1.65] [noise=0] [hum=0] [humhz=50] "
        "[spike=0] [every=1s]";
    const std::string unknown = c.unknownOption({"offset", "noise", "hum", "humhz", "spike", "every"});
    if (!unknown.empty()) return "unknown option " + unknown;
    if (c.args.size() != 4 || !parseChannel(c.args[0], ch)) return use;
    wave = Wave();
    if (c.args[1] == "square") {
        wave.shape = Shape::Square;
    } else if (c.args[1] == "sine") {
        wave.shape = Shape::Sine;
    } else if (c.args[1] == "flat") {
        wave.shape = Shape::Flat;
    } else {
        return use;
    }
    double hz = 0;
    if (!parseFrequency(c.args[2], hz) || hz < 0.05 || hz > 5000) return "0.05 Hz to 5 kHz";
    wave.hz = static_cast<float>(hz);
    if (!within(c.args[3], 0, FULL, wave.vpp)) return "vpp from 0 to 3.3";
    for (const auto& o : c.options) {
        const std::string& key = o.first;
        const std::string& value = o.second;
        bool fine = true;
        if (key == "offset") fine = within(value, 0, FULL, wave.offset);
        if (key == "noise") fine = within(value, 0, FULL, wave.noise);
        if (key == "hum") fine = within(value, 0, FULL, wave.hum);
        if (key == "humhz") fine = within(value, 1, 1000, wave.humHz);
        if (key == "spike") fine = within(value, -FULL, FULL, wave.spike);
        if (key == "every") {
            uint64_t ns = 0;
            fine = parseTime(value, ns) && ns >= 1000000 && ns <= 60000000000ULL;
            wave.spikeEvery = static_cast<float>(ns * 1e-9);
        }
        if (!fine) return "bad value for " + key;
    }
    return "";
}

std::string parseRamp(const Command& c, int& ch, float& vpp, float& seconds) {
    const std::string unknown = c.unknownOption({"time"});
    if (!unknown.empty()) return "unknown option " + unknown;
    if (c.args.size() != 2 || !parseChannel(c.args[0], ch) || !within(c.args[1], 0, FULL, vpp)) {
        return "use: ramp <1|2> <vpp> [time=0ms]";
    }
    uint64_t ns = 0;
    const auto time = c.options.find("time");
    if (time != c.options.end() && (!parseTime(time->second, ns) || ns > 600000000000ULL)) return "bad time";
    seconds = static_cast<float>(ns * 1e-9);
    return "";
}

WaveState startWave(const Wave& wave) {
    WaveState s;
    s.vpp = s.target = wave.vpp;
    return s;
}

void rampWave(WaveState& state, float vpp, float seconds) {
    state.target = vpp;
    if (seconds <= 0) {
        state.vpp = vpp;
        state.rate = 0;
    } else {
        state.rate = std::fabs(vpp - state.vpp) / seconds;
    }
}

uint8_t nextSample(const Wave& wave, WaveState& state, float dt) {
    if (state.vpp < state.target) state.vpp = std::fmin(state.vpp + state.rate * dt, state.target);
    if (state.vpp > state.target) state.vpp = std::fmax(state.vpp - state.rate * dt, state.target);
    advance(state.phase, wave.hz * dt);
    float v = wave.offset;
    if (wave.shape == Shape::Square) v += state.phase < 0.5f ? state.vpp / 2 : -state.vpp / 2;
    if (wave.shape == Shape::Sine) v += state.vpp / 2 * std::sin(TWO_PI_F * state.phase);
    if (wave.hum > 0) {
        advance(state.humPhase, wave.humHz * dt);
        v += wave.hum / 2 * std::sin(TWO_PI_F * state.humPhase);
    }
    if (wave.noise > 0) v += wave.noise * chance(state.random);
    if (wave.spike != 0) {
        state.sinceSpike += dt;
        if (state.sinceSpike >= wave.spikeEvery) {
            state.sinceSpike = 0;
            v += wave.spike;
        }
    }
    v = v < 0 ? 0 : v > FULL ? FULL : v;
    return static_cast<uint8_t>(std::lround(v / FULL * 255));
}

}  // namespace siggen
