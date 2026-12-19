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
        "[noise=0] [pink=0] [hum=0] [humhz=50] [spike=0] [every=1s] [burst=n | gate=t] [period=t] [once=0] "
        "[mod=am|fm|fsk|psk|ask rate=10 depth=50 dev=100 to=2k shift=180] [seq=once|loop]";
    const std::string unknown = c.unknownOption(
        {"offset", "duty", "phase", "noise", "pink", "hum", "humhz", "spike", "every", "burst", "gate", "period", "once",
         "mod", "rate", "depth", "dev", "to", "shift", "seq"});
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
        if (key == "humhz") fine = within(value, 1, 50000, wave.humHz);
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
        if (key == "mod") {
            const char* names[] = {"am", "fm", "fsk", "psk", "ask"};
            fine = false;
            for (int i = 0; i < 5; i++) {
                if (value != names[i]) continue;
                wave.mod = static_cast<Mod>(i + 1);
                fine = true;
            }
        }
        if (key == "rate" || key == "dev" || key == "to") {
            double f = 0;
            fine = parseFrequency(value, f) && f <= FASTEST_HZ && (key == "dev" || f >= 0.05);
            (key == "rate" ? wave.rate : key == "dev" ? wave.dev : wave.to) = static_cast<float>(f);
        }
        // The steps themselves are given to the wave by the caller.
        if (key == "seq") {
            fine = value == "once" || value == "loop";
            wave.repeat = value == "loop";
        }
        if (key == "depth") fine = within(value, 0, 100, wave.depth);
        if (key == "shift") fine = within(value, 0, 360, wave.shift);
        if (!fine) return "bad value for " + key;
    }
    if (c.options.count("burst") && c.options.count("gate")) return "burst or gate, not both";
    if (c.options.count("seq")) {
        if (wave.burst != Burst::None || wave.mod != Mod::None) return "a sequence or a burst or modulation";
        if (wave.shape == Shape::Flat || wave.shape == Shape::Step) return "nothing to step";
    }
    if (wave.mod != Mod::None) {
        if (wave.burst != Burst::None) return "a burst or modulation, not both";
        if (wave.shape == Shape::Flat || wave.shape == Shape::Step) return "nothing to modulate";
        if (wave.mod == Mod::Fm && (wave.dev > wave.hz || wave.hz + wave.dev > FASTEST_HZ)) {
            return "the deviation leaves 0 Hz to 50 kHz";
        }
    }
    return "";
}

std::string parseStep(const Command& c, SeqStep& step) {
    double hz = 0;
    float vpp = 0;
    uint64_t ns = 0;
    if (c.args.size() != 4 || c.args[0] != "add" || !c.options.empty()) return "use: seq add <hz> <vpp> <time>";
    if (!parseFrequency(c.args[1], hz) || hz < 0.05 || hz > FASTEST_HZ) return "0.05 Hz to 50 kHz";
    if (!within(c.args[2], 0, FULL, vpp)) return "vpp from 0 to 3.3";
    if (!parseTime(c.args[3], ns) || ns < 1000000 || ns > 600000000000ULL) return "a time from 1ms to 600s";
    step = {static_cast<float>(hz), vpp, static_cast<float>(ns * 1e-9)};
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

namespace {

// `size` (volts as codes in 1/65536) times `level` (-32768 to 32767) over 32768, in 32
// bits: the loop has no time for 64-bit products.
inline int32_t scaled(int32_t size, int32_t level) { return ((size >> 9) * level) >> 6; }

// The samples are made in passes over a piece of a block, one job each: a single loop
// with everything in it ran out of registers, and of time. Each pass keeps what it
// changes in locals, and what is not asked for costs nothing.
constexpr size_t PIECE = 256;
// The piece being made: first levels of -32768 to 32767, then volts as codes.
int32_t work[PIECE];

// The levels of a steady or plain periodic wave.
void IRAM_ATTR plain(const Wave& wave, WaveState& state, uint64_t step, size_t count) {
    const int16_t* sine = sineTable();
    const uint32_t ahead = static_cast<uint32_t>(turns(wave.phase / 360.0) >> 32);
    const uint32_t high = static_cast<uint32_t>(turns(wave.duty / 100.0) >> 32);
    uint64_t phase = state.phase;
    switch (wave.shape) {
        case Shape::Square:
            for (size_t i = 0; i < count; i++) {
                phase += step;
                work[i] = static_cast<uint32_t>(phase >> 32) + ahead < high ? 32767 : -32767;
            }
            break;
        case Shape::Sine:
            for (size_t i = 0; i < count; i++) {
                phase += step;
                work[i] = sine[(static_cast<uint32_t>(phase >> 32) + ahead) >> (32 - SINE_BITS)];
            }
            break;
        case Shape::Triangle:
            // Rising through the middle at 0, as the sine does.
            for (size_t i = 0; i < count; i++) {
                phase += step;
                const uint32_t q = (static_cast<uint32_t>(phase >> 32) + ahead + 0x40000000u) >> 15;
                work[i] = static_cast<int32_t>(q < 65536 ? q : 131071 - q) - 32768;
            }
            break;
        case Shape::Up:
        case Shape::Down: {
            const int32_t turn = wave.shape == Shape::Up ? 0 : -1;
            for (size_t i = 0; i < count; i++) {
                phase += step;
                const int32_t up = static_cast<int32_t>((static_cast<uint32_t>(phase >> 32) + ahead) >> 16) - 32768;
                work[i] = up ^ turn;
            }
            break;
        }
        case Shape::Flat:
        case Shape::Step: {
            const int32_t held = wave.shape == Shape::Flat ? 0 : state.high ? 32767 : -32767;
            for (size_t i = 0; i < count; i++) work[i] = held;
            phase += step * count;
            break;
        }
    }
    state.phase = phase;
}

// The level of a periodic shape at a point of its period.
inline int32_t level(Shape shape, const int16_t* sine, uint32_t at, uint32_t high) {
    switch (shape) {
        case Shape::Square: return at < high ? 32767 : -32767;
        case Shape::Sine: return sine[at >> (32 - SINE_BITS)];
        case Shape::Triangle: {
            const uint32_t q = (at + 0x40000000u) >> 15;
            return static_cast<int32_t>(q < 65536 ? q : 131071 - q) - 32768;
        }
        case Shape::Up: return static_cast<int32_t>(at >> 16) - 32768;
        case Shape::Down: return 32767 - static_cast<int32_t>(at >> 16);
        default: return 0;
    }
}

// The levels of a modulated wave.
void IRAM_ATTR modulated(const Wave& wave, WaveState& state, float dt, uint64_t step, size_t count) {
    const int16_t* sine = sineTable();
    const Shape shape = wave.shape;
    const Mod mod = wave.mod;
    const uint32_t ahead = static_cast<uint32_t>(turns(wave.phase / 360.0) >> 32);
    const uint32_t high = static_cast<uint32_t>(turns(wave.duty / 100.0) >> 32);
    const uint64_t modStep = turns(static_cast<double>(wave.rate) * dt);
    const uint64_t toStep = turns(static_cast<double>(wave.to) * dt);
    const int32_t devStep = static_cast<int32_t>(turns(static_cast<double>(wave.dev) * dt) >> 32);
    const uint32_t shifted = static_cast<uint32_t>(turns(wave.shift / 360.0) >> 32);
    // AM's gain in 1/32768: its peak is the size asked for.
    const float deep = wave.depth / 100;
    const int32_t still = static_cast<int32_t>(32767 / (1 + deep));
    const int32_t swing = static_cast<int32_t>(32767 * deep / (1 + deep));
    uint64_t phase = state.phase;
    uint64_t round = state.modPhase;
    for (size_t i = 0; i < count; i++) {
        // The modulation's sine, and whether the key is down: in the second half.
        const uint32_t where = static_cast<uint32_t>(round >> 32);
        const int32_t swayed = sine[where >> (32 - SINE_BITS)];
        const bool keyed = where >> 31;
        round += modStep;
        uint32_t turned = ahead;
        if (mod == Mod::Fm) {
            // devStep is in 1/2^32 of a period and swayed in 1/2^15: together 2^47.
            phase += step + static_cast<uint64_t>((static_cast<int64_t>(devStep) * swayed) * (1 << 17));
        } else {
            phase += mod == Mod::Fsk && keyed ? toStep : step;
            if (mod == Mod::Psk && keyed) turned += shifted;
        }
        int32_t v = level(shape, sine, static_cast<uint32_t>(phase >> 32) + turned, high);
        if (mod == Mod::Am) v = (v * (still + ((swing * swayed) >> 15))) >> 15;
        if (mod == Mod::Ask && keyed) v = 0;
        work[i] = v;
    }
    state.phase = phase;
    state.modPhase = round;
}

// The levels of a wave in bursts.
void IRAM_ATTR burst(const Wave& wave, WaveState& state, float dt, uint64_t step, size_t count) {
    const int16_t* sine = sineTable();
    const Shape shape = wave.shape;
    const bool cycles = wave.burst == Burst::Cycles;
    const bool once = wave.once;
    const uint32_t ahead = static_cast<uint32_t>(turns(wave.phase / 360.0) >> 32);
    const uint32_t high = static_cast<uint32_t>(turns(wave.duty / 100.0) >> 32);
    // In samples.
    const uint32_t period = static_cast<uint32_t>(wave.period / dt + 0.5f);
    const float seconds = cycles ? wave.cycles / wave.hz : wave.gate;
    const uint32_t on = static_cast<uint32_t>(seconds / dt + 0.5f);
    uint64_t phase = state.phase;
    uint32_t at = state.burstAt;
    bool running = state.running;
    for (size_t i = 0; i < count; i++) {
        // Its cycles start where the wave does; a gate lets through what runs.
        if (at == 0 && cycles) phase = 0 - step;
        const bool sounding = running && at < on;
        at++;
        if (once) {
            if (at >= on) running = false;
        } else if (at >= period) {
            at = 0;
        }
        phase += step;
        work[i] = sounding ? level(shape, sine, static_cast<uint32_t>(phase >> 32) + ahead, high) : 0;
    }
    state.phase = phase;
    state.burstAt = at;
    state.running = running;
}

void IRAM_ATTR addHum(WaveState& state, int32_t size, uint64_t step, size_t count) {
    const int16_t* sine = sineTable();
    uint64_t phase = state.humPhase;
    for (size_t i = 0; i < count; i++) {
        phase += step;
        work[i] += scaled(size, sine[static_cast<uint32_t>(phase >> 32) >> (32 - SINE_BITS)]);
    }
    state.humPhase = phase;
}

void IRAM_ATTR addNoise(WaveState& state, int32_t size, size_t count) {
    uint32_t random = state.random;
    for (size_t i = 0; i < count; i++) work[i] += scaled(size, chance(random));
    state.random = random;
}

void IRAM_ATTR addPink(WaveState& state, int32_t size, size_t count) {
    uint32_t random = state.random;
    uint32_t n = state.count;
    int32_t rows = state.rows;
    for (size_t i = 0; i < count; i++) {
        // One row changes each sample: the first every other one, the next every
        // fourth, and so on.
        int r = __builtin_ctz(++n);
        if (r > WaveState::ROWS - 1) r = WaveState::ROWS - 1;
        // One random number: its upper half for the row, its lower for the rest.
        const int32_t fresh = chance(random);
        const int32_t top = static_cast<int16_t>(random);
        rows += fresh - state.row[r];
        state.row[r] = fresh;
        // Over 13 (ROWS + 1), as a multiplication.
        const int32_t sum = ((rows + top) * 5041) >> 16;
        // Three times the average of the rows fills the range asked for.
        const int32_t loud = sum * 3 > 32767 ? 32767 : sum * 3 < -32768 ? -32768 : sum * 3;
        work[i] += scaled(size, loud);
    }
    state.random = random;
    state.count = n;
    state.rows = rows;
}

void IRAM_ATTR addSpikes(WaveState& state, int32_t size, uint32_t every, uint32_t lasts, size_t count) {
    for (size_t i = 0; i < count; i++) {
        if (++state.sinceSpike >= every) {
            state.sinceSpike = 0;
            state.spikeLeft = lasts < 1 ? 1 : lasts;
        }
        if (state.spikeLeft > 0) {
            state.spikeLeft--;
            work[i] += size;
        }
    }
}

}  // namespace

void IRAM_ATTR fill(const Wave& wave, WaveState& state, float dt, uint8_t* out, size_t count, size_t stride) {
    const float block = dt * count;
    if (state.vpp < state.target) state.vpp = std::fmin(state.vpp + state.rate * block, state.target);
    if (state.vpp > state.target) state.vpp = std::fmax(state.vpp - state.rate * block, state.target);

    uint64_t step = turns(static_cast<double>(wave.hz) * dt);
    const int32_t offset = codes(wave.offset);
    int32_t half = codes(state.vpp) / 2;
    while (count > 0) {
        size_t n = count < PIECE ? count : PIECE;
        if (wave.stepCount > 0) {
            // Up to where the step ends; the last one is held unless they repeat.
            const SeqStep& now = wave.steps[state.stepAt];
            const uint32_t lasts = static_cast<uint32_t>(now.seconds / dt + 0.5f);
            step = turns(static_cast<double>(now.hz) * dt);
            half = codes(now.vpp) / 2;
            if (state.stepAt + 1 < wave.stepCount || wave.repeat) {
                const uint32_t left = lasts > state.stepSamples ? lasts - state.stepSamples : 1;
                if (left < n) n = left;
                state.stepSamples += n;
                if (state.stepSamples >= lasts) {
                    state.stepSamples = 0;
                    state.stepAt = state.stepAt + 1 < wave.stepCount ? state.stepAt + 1 : 0;
                }
            }
        }
        if (wave.burst != Burst::None) {
            burst(wave, state, dt, step, n);
        } else if (wave.mod != Mod::None) {
            modulated(wave, state, dt, step, n);
        } else {
            plain(wave, state, step, n);
        }
        for (size_t i = 0; i < n; i++) work[i] = offset + scaled(half, work[i]);
        if (wave.hum > 0) addHum(state, codes(wave.hum) / 2, turns(static_cast<double>(wave.humHz) * dt), n);
        if (wave.noise > 0) addNoise(state, codes(wave.noise), n);
        if (wave.pink > 0) addPink(state, codes(wave.pink), n);
        if (wave.spike != 0) {
            addSpikes(state, codes(wave.spike), static_cast<uint32_t>(wave.spikeEvery / dt + 0.5f),
                      static_cast<uint32_t>(SPIKE_SECONDS / dt + 0.5f), n);
        }
        for (size_t i = 0; i < n; i++) {
            const int32_t code = (work[i] + 32768) >> 16;
            out[i * stride] = static_cast<uint8_t>(code < 0 ? 0 : code > 255 ? 255 : code);
        }
        out += n * stride;
        count -= n;
    }
}

uint8_t nextSample(const Wave& wave, WaveState& state, float dt) {
    uint8_t code = 0;
    fill(wave, state, dt, &code, 1);
    return code;
}

}  // namespace siggen
