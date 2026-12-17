#include "wave.h"

#include <cmath>

// The sample loop has to keep up with the DMA.
#pragma GCC optimize("O2")
#ifdef ESP_PLATFORM
#include "esp_attr.h"
#else
#define IRAM_ATTR
#endif

namespace siggen {
namespace {

constexpr float FULL = 3.3f;
constexpr float TWO_PI_F = 6.2831853f;

// A number within a range, or false.
bool within(const std::string& text, double low, double high, float& out) {
    double v = 0;
    if (!parseDecimal(text, v)) return false;
    // Compared as floats: the float 3.3 is below the double, and "3.3" must pass.
    out = static_cast<float>(v);
    return out >= static_cast<float>(low) && out <= static_cast<float>(high);
}

// The highest frequency of a wave: ten samples a period at 500,000 a second.
constexpr double FASTEST_HZ = 50000;

constexpr int SINE_BITS = 10;

// A period of a sine, -32767 to 32767.
const int16_t* sineTable() {
    static int16_t table[1 << SINE_BITS];
    static bool made = false;
    if (!made) {
        for (int i = 0; i < 1 << SINE_BITS; i++) {
            table[i] = static_cast<int16_t>(std::lround(32767 * std::sin(TWO_PI_F * i / (1 << SINE_BITS))));
        }
        made = true;
    }
    return table;
}

// -32768 to 32767, from a repeatable sequence.
inline int32_t chance(uint32_t& x) {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    return static_cast<int32_t>(x >> 16) - 32768;
}

// Parts of a period as a part of 2^64.
uint64_t turns(double periods) {
    periods -= std::floor(periods);
    return periods >= 1 ? 0 : static_cast<uint64_t>(periods * 18446744073709551616.0);
}

// Volts as DAC codes in 1/65536.
int32_t codes(float volts) { return static_cast<int32_t>(volts / FULL * 255 * 65536); }

}  // namespace

std::string parseWave(const Command& c, int& ch, Wave& wave) {
    const char* use =
        "use: wave <1|2> <square|sine|flat|triangle|up|down> <hz> <vpp> [offset=1.65] [duty=50] [phase=0] "
        "[noise=0] [pink=0] [hum=0] [humhz=50] [spike=0] [every=1s] [burst=n | gate=t] [period=t] [once=0]";
    const std::string unknown = c.unknownOption(
        {"offset", "duty", "phase", "noise", "pink", "hum", "humhz", "spike", "every", "burst", "gate", "period", "once"});
    if (!unknown.empty()) return "unknown option " + unknown;
    if (c.args.size() != 4 || !parseChannel(c.args[0], ch)) return use;
    wave = Wave();
    if (c.args[1] == "square") {
        wave.shape = Shape::Square;
    } else if (c.args[1] == "sine") {
        wave.shape = Shape::Sine;
    } else if (c.args[1] == "flat") {
        wave.shape = Shape::Flat;
    } else if (c.args[1] == "triangle") {
        wave.shape = Shape::Triangle;
    } else if (c.args[1] == "up") {
        wave.shape = Shape::Up;
    } else if (c.args[1] == "down") {
        wave.shape = Shape::Down;
    } else if (c.args[1] == "step") {
        wave.shape = Shape::Step;
    } else {
        return use;
    }
    double hz = 0;
    if (!parseFrequency(c.args[2], hz) || hz < 0.05 || hz > FASTEST_HZ) return "0.05 Hz to 50 kHz";
    wave.hz = static_cast<float>(hz);
    if (!within(c.args[3], 0, FULL, wave.vpp)) return "vpp from 0 to 3.3";
    for (const auto& o : c.options) {
        const std::string& key = o.first;
        const std::string& value = o.second;
        bool fine = true;
        if (key == "offset") fine = within(value, 0, FULL, wave.offset);
        if (key == "duty") fine = within(value, 0.1, 99.9, wave.duty);
        if (key == "phase") fine = within(value, 0, 360, wave.phase);
        if (key == "noise") fine = within(value, 0, FULL, wave.noise);
        if (key == "pink") fine = within(value, 0, FULL, wave.pink);
        if (key == "hum") fine = within(value, 0, FULL, wave.hum);
        if (key == "humhz") fine = within(value, 1, 1000, wave.humHz);
        if (key == "spike") fine = within(value, -FULL, FULL, wave.spike);
        if (key == "every") {
            uint64_t ns = 0;
            fine = parseTime(value, ns) && ns >= 1000000 && ns <= 60000000000ULL;
            wave.spikeEvery = static_cast<float>(ns * 1e-9);
        }
        if (key == "burst") {
            uint64_t n = 0;
            fine = parseNumber(value, 1000000, n) && n >= 1;
            wave.burst = Burst::Cycles;
            wave.cycles = static_cast<uint32_t>(n);
        }
        if (key == "gate" || key == "period") {
            uint64_t ns = 0;
            fine = parseTime(value, ns) && ns >= 10000 && ns <= 60000000000ULL;
            if (key == "gate") wave.burst = Burst::Gate;
            (key == "gate" ? wave.gate : wave.period) = static_cast<float>(ns * 1e-9);
        }
        if (key == "once") {
            fine = value == "0" || value == "1";
            wave.once = value == "1";
        }
        if (!fine) return "bad value for " + key;
    }
    if (c.options.count("burst") && c.options.count("gate")) return "burst or gate, not both";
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
    s.running = !wave.once;
    return s;
}

void fire(const Wave& wave, WaveState& state) {
    if (wave.shape == Shape::Step) state.high = !state.high;
    if (wave.burst != Burst::None) {
        state.burstAt = 0;
        state.running = true;
    }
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

void IRAM_ATTR fill(const Wave& wave, WaveState& state, float dt, uint8_t* out, size_t count, size_t stride) {
    const float block = dt * count;
    if (state.vpp < state.target) state.vpp = std::fmin(state.vpp + state.rate * block, state.target);
    if (state.vpp > state.target) state.vpp = std::fmax(state.vpp - state.rate * block, state.target);

    const int16_t* sine = sineTable();
    const uint64_t step = turns(static_cast<double>(wave.hz) * dt);
    const uint64_t humStep = turns(static_cast<double>(wave.humHz) * dt);
    const uint32_t ahead = static_cast<uint32_t>(turns(wave.phase / 360.0) >> 32);
    const uint32_t high = static_cast<uint32_t>(turns(wave.duty / 100.0) >> 32);
    const int32_t offset = codes(wave.offset);
    const int32_t half = codes(state.vpp) / 2;
    const int32_t hum = codes(wave.hum) / 2;
    const int32_t noise = codes(wave.noise);
    const int32_t pink = codes(wave.pink);
    const int32_t spike = codes(wave.spike);
    const uint32_t every = static_cast<uint32_t>(wave.spikeEvery / dt + 0.5f);
    const uint32_t lasts = static_cast<uint32_t>(SPIKE_SECONDS / dt + 0.5f);

    // A burst, in samples.
    const bool bursts = wave.burst != Burst::None;
    const uint32_t period = static_cast<uint32_t>(wave.period / dt + 0.5f);
    const uint32_t on = static_cast<uint32_t>(
        (wave.burst == Burst::Cycles ? static_cast<double>(wave.cycles) / wave.hz : static_cast<double>(wave.gate)) / dt + 0.5);

    // A copy the compiler can keep in registers: `out` could be anything, the state
    // included, as far as it knows.
    WaveState L = state;
    for (size_t i = 0; i < count; i++) {
        bool sounding = true;
        if (bursts) {
            // Its cycles start where the wave does; a gate lets through what runs.
            if (L.burstAt == 0 && wave.burst == Burst::Cycles) L.phase = 0 - step;
            sounding = L.running && L.burstAt < on;
            L.burstAt++;
            if (wave.once) {
                if (L.burstAt >= on) L.running = false;
            } else if (L.burstAt >= period) {
                L.burstAt = 0;
            }
        }
        L.phase += step;
        const uint32_t at = static_cast<uint32_t>(L.phase >> 32) + ahead;
        // -32768 to 32767 across the size.
        int32_t level = 0;
        switch (wave.shape) {
            case Shape::Square: level = at < high ? 32767 : -32767; break;
            case Shape::Sine: level = sine[at >> (32 - SINE_BITS)]; break;
            case Shape::Triangle: {
                // Rising through the middle at 0, as the sine does.
                const uint32_t q = (at + 0x40000000u) >> 15;
                level = static_cast<int32_t>(q < 65536 ? q : 131071 - q) - 32768;
                break;
            }
            case Shape::Up: level = static_cast<int32_t>(at >> 16) - 32768; break;
            case Shape::Down: level = 32767 - static_cast<int32_t>(at >> 16); break;
            case Shape::Flat: break;
            case Shape::Step: level = L.high ? 32767 : -32767; break;
        }
        if (!sounding) level = 0;
        int32_t v = offset + static_cast<int32_t>((static_cast<int64_t>(half) * level) >> 15);
        if (hum > 0) {
            L.humPhase += humStep;
            v += static_cast<int32_t>((static_cast<int64_t>(hum) * sine[L.humPhase >> (64 - SINE_BITS)]) >> 15);
        }
        if (noise > 0) v += static_cast<int32_t>((static_cast<int64_t>(noise) * chance(L.random)) >> 15);
        if (pink > 0) {
            // One row changes each sample: the first every other one, the next every
            // fourth, and so on.
            const uint32_t n = ++L.count;
            int r = 0;
            while (r < WaveState::ROWS - 1 && !((n >> r) & 1)) r++;
            // One random number: its upper half for the row, its lower for the rest.
            const int32_t fresh = chance(L.random);
            const int32_t top = static_cast<int16_t>(L.random);
            L.rows += fresh - L.row[r];
            L.row[r] = fresh;
            const int32_t sum = (L.rows + top) / (WaveState::ROWS + 1);
            // Three times the average of the rows fills the range asked for.
            const int32_t loud = sum * 3 > 32767 ? 32767 : sum * 3 < -32768 ? -32768 : sum * 3;
            v += static_cast<int32_t>((static_cast<int64_t>(pink) * loud) >> 15);
        }
        if (spike != 0) {
            if (++L.sinceSpike >= every) {
                L.sinceSpike = 0;
                L.spikeLeft = lasts < 1 ? 1 : lasts;
            }
            if (L.spikeLeft > 0) {
                L.spikeLeft--;
                v += spike;
            }
        }
        const int32_t code = (v + 32768) >> 16;
        out[i * stride] = static_cast<uint8_t>(code < 0 ? 0 : code > 255 ? 255 : code);
    }
    state = L;
}

uint8_t nextSample(const Wave& wave, WaveState& state, float dt) {
    uint8_t code = 0;
    fill(wave, state, dt, &code, 1);
    return code;
}

}  // namespace siggen
