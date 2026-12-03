#include "pattern.h"

#include <algorithm>

namespace siggen {

bool Pattern::setIdle(int ch, bool level) {
    if (used_[ch]) return idle_[ch] == level;
    idle_[ch] = level;
    used_[ch] = true;
    return true;
}

void Pattern::set(int ch, uint64_t ns, bool level) {
    used_[ch] = true;
    // All at once: a vector that grows needs the old and the new memory together.
    if (edges_.capacity() == 0) edges_.reserve(MAX_EDGES);
    // A time past the end is refused by `check`, by the length.
    const uint32_t time = ns > UINT32_MAX ? UINT32_MAX : static_cast<uint32_t>(ns);
    edges_.push_back({time, static_cast<uint8_t>(ch), level});
}

void Pattern::setEnd(int ch, uint64_t ns) {
    if (ns > end_[ch]) end_[ch] = ns;
}

std::vector<Step> Pattern::compile() const {
    std::vector<Edge>& sorted = edges_;
    // Stable: of two settings at one moment, the later one counts.
    std::stable_sort(sorted.begin(), sorted.end(), [](const Edge& a, const Edge& b) { return a.ns < b.ns; });
    std::vector<Step> steps;
    steps.reserve(sorted.size());
    uint8_t levels = idleLevels();
    uint8_t shown = levels;
    for (size_t i = 0; i < sorted.size(); i++) {
        const uint8_t bit = 1 << sorted[i].ch;
        levels = sorted[i].level ? levels | bit : levels & ~bit;
        const bool last = i + 1 == sorted.size() || sorted[i + 1].ns != sorted[i].ns;
        if (last && levels != shown) {
            steps.push_back({sorted[i].ns, levels});
            shown = levels;
        }
    }
    return steps;
}

const char* Pattern::check() const {
    if (empty()) return "the pattern is empty";
    if (edges_.size() > MAX_EDGES) return "the pattern has too many changes";
    if (length() > MAX_LENGTH_NS) return "the pattern is longer than 4 s";
    const std::vector<Step> steps = compile();
    for (size_t i = 1; i < steps.size(); i++) {
        if (steps[i].ns - steps[i - 1].ns < MIN_STEP_NS) return "changes closer than 150 ns";
    }
    return nullptr;
}

namespace {

// Time of the `n`th tick of a clock, without adding up rounding errors.
uint64_t ticks(uint64_t n, uint64_t perSecond) { return (n * 1000000000ULL + perSecond / 2) / perSecond; }

bool tooLong(const Pattern& p, size_t more) { return p.edgeCount() + more > MAX_EDGES; }

}  // namespace

const char* addUart(Pattern& p, int ch, const Uart& cfg, const std::vector<uint16_t>& words, uint64_t at) {
    if (ch < 0 || ch >= CHANNELS) return "no such channel";
    if (cfg.baud < 50 || cfg.baud > 2000000) return "baud must be 50 to 2000000";
    if (cfg.dataBits < 5 || cfg.dataBits > 9) return "5 to 9 data bits";
    if (cfg.stopBits < 1 || cfg.stopBits > 2) return "1 or 2 stop bits";
    if (words.empty()) return "no words to send";
    for (uint16_t w : words) {
        if (w >> cfg.dataBits) return "a word does not fit in the data bits";
    }
    if (cfg.fault == Fault::Parity && cfg.parity == Parity::None) return "no parity bit to spoil";
    if (cfg.fault != Fault::None && cfg.faultWord >= words.size()) return "no such word for the fault";
    if (tooLong(p, words.size() * 13)) return "the pattern has too many changes";
    const bool mark = !cfg.idleLow;
    if (!p.setIdle(ch, mark)) return "the channel idles at the other level";

    const uint64_t start = std::max(at, p.end(ch));
    uint64_t bit = 2;
    bool level = mark;
    auto send = [&](bool one) {
        const bool next = one == mark;
        if (next != level) {
            p.set(ch, start + ticks(bit, cfg.baud), next);
            level = next;
        }
        bit++;
    };
    for (size_t i = 0; i < words.size(); i++) {
        const bool faulty = i == cfg.faultWord;
        send(false);
        int ones = 0;
        for (int k = 0; k < cfg.dataBits; k++) {
            const int place = cfg.msbFirst ? cfg.dataBits - 1 - k : k;
            const bool one = (words[i] >> place) & 1;
            ones += one;
            send(one);
        }
        if (cfg.parity != Parity::None) {
            bool parity = (ones % 2 == 1) == (cfg.parity == Parity::Even);
            if (faulty && cfg.fault == Fault::Parity) parity = !parity;
            send(parity);
        }
        for (int k = 0; k < cfg.stopBits; k++) send(!(faulty && cfg.fault == Fault::Stop));
        // After a missing stop bit the line has to rest before the next start.
        const uint32_t rest = cfg.gapBits + (faulty && cfg.fault == Fault::Stop ? 2 : 0);
        for (uint32_t k = 0; k < rest; k++) send(true);
    }
    // Back to idle, also after a fault in the last word.
    send(true);
    send(true);
    p.setEnd(ch, start + ticks(bit, cfg.baud));
    return nullptr;
}

const char* addI2c(Pattern& p, const I2c& cfg, const std::vector<uint16_t>& data, uint64_t at) {
    constexpr int SCL = 0, SDA = 1;
    if (cfg.rate < 100 || cfg.rate > 1000000) return "rate must be 100 to 1000000";
    if (cfg.address > 0x7f) return "the address has 7 bits";
    for (uint16_t b : data) {
        if (b > 0xff) return "data are bytes";
    }
    if (cfg.nack > static_cast<int>(data.size())) return "no such byte to leave unacknowledged";
    if (tooLong(p, (data.size() + 2) * 36)) return "the pattern has too many changes";
    if (!p.setIdle(SCL, true) || !p.setIdle(SDA, true)) return "an I2C bus idles high";

    // Time counts in quarters of a clock period.
    const uint64_t start = std::max({at, p.end(SCL), p.end(SDA)});
    uint64_t quarter = 0;
    auto set = [&](int ch, uint64_t q, bool level) { p.set(ch, start + ticks(quarter + q, 4ULL * cfg.rate), level); };

    if (p.busHeld) {
        // Repeated start: release both lines, then SDA falls while SCL is high.
        set(SDA, 1, true);
        set(SCL, 2, true);
        set(SDA, 3, false);
        set(SCL, 4, false);
        quarter += 4;
    } else {
        quarter += 4;  // bus free
        set(SDA, 2, false);
        set(SCL, 4, false);
        quarter += 4;
    }
    auto clockBit = [&](bool one) {
        set(SDA, 1, one);
        set(SCL, 2, true);
        set(SCL, 4, false);
        quarter += 4;
    };
    for (size_t i = 0; i <= data.size(); i++) {
        const uint8_t byte = i == 0 ? static_cast<uint8_t>(cfg.address << 1 | (cfg.read ? 1 : 0))
                                    : static_cast<uint8_t>(data[i - 1]);
        for (int k = 7; k >= 0; k--) clockBit((byte >> k) & 1);
        const bool last = i == data.size();
        const bool nack = static_cast<int>(i) == cfg.nack || (cfg.read && last && i > 0);
        clockBit(nack);
    }
    if (cfg.stop) {
        set(SDA, 1, false);
        set(SCL, 2, true);
        set(SDA, 3, true);
        quarter += 8;
    }
    p.busHeld = !cfg.stop;
    const uint64_t end = start + ticks(quarter, 4ULL * cfg.rate);
    p.setEnd(SCL, end);
    p.setEnd(SDA, end);
    return nullptr;
}

const char* addSpi(Pattern& p, const Spi& cfg, const std::vector<uint16_t>& words, uint64_t at) {
    constexpr int CLK = 0, DATA = 1;
    if (cfg.rate < 100 || cfg.rate > 2000000) return "rate must be 100 to 2000000";
    if (cfg.mode > 3) return "mode must be 0 to 3";
    if (cfg.bits < 4 || cfg.bits > 16) return "4 to 16 bits per word";
    if (words.empty()) return "no words to send";
    for (uint16_t w : words) {
        if (cfg.bits < 16 && (w >> cfg.bits)) return "a word does not fit in the bits";
    }
    if (tooLong(p, words.size() * cfg.bits * 3)) return "the pattern has too many changes";
    const bool cpol = cfg.mode & 2, cpha = cfg.mode & 1;
    if (!p.setIdle(CLK, cpol) || !p.setIdle(DATA, false)) return "the channels idle at other levels";

    uint64_t start = std::max({at, p.end(CLK), p.end(DATA)});
    for (uint16_t word : words) {
        // Time counts in half clock periods, with one period of rest before the word.
        auto when = [&](uint64_t half) { return start + ticks(half, 2ULL * cfg.rate); };
        uint64_t half = 2;
        for (int k = 0; k < cfg.bits; k++) {
            const int place = cfg.msbFirst ? cfg.bits - 1 - k : k;
            const bool one = (word >> place) & 1;
            // Phase 0 puts the data out half a period before the first edge, phase 1
            // on that edge.
            p.set(DATA, when(cpha ? half + 1 : half), one);
            p.set(CLK, when(half + 1), !cpol);
            p.set(CLK, when(half + 2), cpol);
            half += 2;
        }
        // Phase 0 leaves half a period for the last bit to be held.
        start = when(half + 1) + cfg.pauseNs;
    }
    p.setEnd(CLK, start);
    p.setEnd(DATA, start);
    return nullptr;
}

const char* addCan(Pattern& p, int ch, const Can& cfg, const std::vector<uint16_t>& data, uint64_t at) {
    if (ch < 0 || ch >= CHANNELS) return "no such channel";
    if (cfg.rate < 1000 || cfg.rate > 1000000) return "rate must be 1k to 1M";
    if (cfg.id >> (cfg.extended ? 29 : 11)) return "the identifier does not fit: 11 bits, or 29 with ext=1";
    if (data.size() > 8) return "up to 8 data bytes";
    if (cfg.remote && !data.empty()) return "a remote frame has no data";
    if (cfg.length > 8) return "the length is 0 to 8";
    for (uint16_t b : data) {
        if (b > 0xff) return "data are bytes";
    }
    // At most 128 bits and their stuff bits.
    if (tooLong(p, 160)) return "the pattern has too many changes";
    if (!p.setIdle(ch, true)) return "a CAN receive line idles high";

    std::vector<bool> bits = {false};
    auto push = [&](uint32_t value, int count) {
        for (int k = count - 1; k >= 0; k--) bits.push_back((value >> k) & 1);
    };
    if (cfg.extended) {
        push(cfg.id >> 18, 11);
        push(3, 2);  // SRR and IDE
        push(cfg.id & 0x3ffff, 18);
        bits.push_back(cfg.remote);
        push(0, 2);
    } else {
        push(cfg.id, 11);
        bits.push_back(cfg.remote);
        push(0, 2);
    }
    push(cfg.remote ? cfg.length : static_cast<uint32_t>(data.size()), 4);
    for (uint16_t b : data) push(b, 8);
    uint32_t crc = 0;
    for (bool bit : bits) {
        const bool top = ((crc >> 14) & 1) != bit;
        crc = (crc << 1) & 0x7fff;
        if (top) crc ^= 0x4599;
    }
    push(cfg.badCrc ? crc ^ 1 : crc, 15);

    // Stuffing: after five equal bits one of the other kind.
    std::vector<bool> line;
    bool last = true;
    int run = 0;
    for (size_t i = 0; i < bits.size(); i++) {
        const bool b = bits[i];
        line.push_back(b);
        run = b == last ? run + 1 : 1;
        last = b;
        if (run == 5) {
            line.push_back(!b);
            last = !b;
            run = 1;
        }
    }
    if (cfg.errorFrame) {
        // Cut off after the identifier by an error flag and its delimiter.
        line.resize(cfg.extended ? 34 : 14);
        line.insert(line.end(), 6, false);
        line.insert(line.end(), 8, true);
    } else {
        line.push_back(true);  // CRC delimiter
        line.push_back(!cfg.ack);
        line.insert(line.end(), 8, true);  // acknowledge delimiter and end of frame
    }
    line.insert(line.end(), 3, true);  // pause between frames

    // The line has to rest before the start bit.
    const uint64_t start = std::max(at, p.end(ch));
    constexpr uint64_t LEAD = 8;
    bool level = true;
    for (size_t i = 0; i < line.size(); i++) {
        if (line[i] != level) {
            p.set(ch, start + ticks(LEAD + i, cfg.rate), line[i]);
            level = line[i];
        }
    }
    p.setEnd(ch, start + ticks(LEAD + line.size(), cfg.rate));
    return nullptr;
}

const char* addLin(Pattern& p, int ch, const Lin& cfg, const std::vector<uint16_t>& data, uint64_t at) {
    if (ch < 0 || ch >= CHANNELS) return "no such channel";
    if (cfg.baud < 1000 || cfg.baud > 20000) return "baud must be 1000 to 20000";
    if (cfg.id > 0x3f) return "the identifier has 6 bits";
    if (cfg.breakBits < 8 || cfg.breakBits > 40) return "a break of 8 to 40 bits";
    if (data.size() > 8) return "up to 8 data bytes";
    for (uint16_t b : data) {
        if (b > 0xff) return "data are bytes";
    }
    if (tooLong(p, (data.size() + 4) * 10)) return "the pattern has too many changes";
    if (!p.setIdle(ch, true)) return "a LIN bus idles high";

    auto bit = [&](int n) { return (cfg.id >> n) & 1; };
    const int p0 = bit(0) ^ bit(1) ^ bit(2) ^ bit(4);
    const int p1 = (bit(1) ^ bit(3) ^ bit(4) ^ bit(5)) ^ 1;
    uint8_t pid = cfg.id | (p0 << 6) | (p1 << 7);
    if (cfg.badParity) pid ^= 0x80;
    std::vector<uint8_t> bytes = {0x55, pid};
    if (!data.empty()) {
        // Diagnostic frames always use the classic check sum.
        unsigned sum = cfg.enhanced && cfg.id < 0x3c ? pid : 0;
        for (uint16_t b : data) {
            sum += b;
            if (sum > 0xff) sum -= 0xff;
            bytes.push_back(static_cast<uint8_t>(b));
        }
        uint8_t check = static_cast<uint8_t>(~sum);
        if (cfg.badChecksum) check ^= 1;
        bytes.push_back(check);
    }

    const uint64_t start = std::max(at, p.end(ch));
    uint64_t n = 4;  // rest
    bool level = true;
    auto send = [&](bool one) {
        if (one != level) {
            p.set(ch, start + ticks(n, cfg.baud), one);
            level = one;
        }
        n++;
    };
    for (int k = 0; k < cfg.breakBits; k++) send(false);
    send(true);
    for (uint8_t byte : bytes) {
        send(false);
        for (int k = 0; k < 8; k++) send((byte >> k) & 1);
        send(true);
        send(true);  // space between bytes
    }
    send(true);
    send(true);
    p.setEnd(ch, start + ticks(n, cfg.baud));
    return nullptr;
}

const char* addOneWire(Pattern& p, int ch, bool presence, const std::vector<uint16_t>& data, uint64_t at) {
    if (ch < 0 || ch >= CHANNELS) return "no such channel";
    for (uint16_t b : data) {
        if (b > 0xff) return "data are bytes";
    }
    if (tooLong(p, data.size() * 16 + 4)) return "the pattern has too many changes";
    if (!p.setIdle(ch, true)) return "a 1-Wire line idles high";

    // Standard speed; times in nanoseconds.
    uint64_t t = std::max(at, p.end(ch)) + 50000;
    auto low = [&](uint64_t length, uint64_t then) {
        p.set(ch, t, false);
        p.set(ch, t + length, true);
        t += length + then;
    };
    if (presence) {
        low(480000, 30000);
        low(120000, 330000);
    } else {
        low(480000, 480000);
    }
    for (uint16_t byte : data) {
        for (int k = 0; k < 8; k++) {
            if ((byte >> k) & 1) {
                low(6000, 64000);
            } else {
                low(60000, 10000);
            }
        }
    }
    p.setEnd(ch, t + 50000);
    return nullptr;
}

const char* addPulses(Pattern& p, int ch, uint64_t widthNs, uint64_t gapNs, uint32_t count, uint64_t at) {
    if (ch < 0 || ch >= CHANNELS) return "no such channel";
    if (widthNs < MIN_STEP_NS || gapNs < MIN_STEP_NS) return "changes closer than 150 ns";
    if (widthNs > MAX_LENGTH_NS || gapNs > MAX_LENGTH_NS) return "the pattern is longer than 4 s";
    if (count == 0 || count > MAX_EDGES / 2 || tooLong(p, 2 * count)) return "too many pulses";
    if (!p.setIdle(ch, false)) return "the channel idles high";
    uint64_t t = std::max(at, p.end(ch)) + gapNs;
    for (uint32_t i = 0; i < count; i++) {
        p.set(ch, t, true);
        p.set(ch, t + widthNs, false);
        t += widthNs + gapNs;
    }
    p.setEnd(ch, t);
    return nullptr;
}

}  // namespace siggen
