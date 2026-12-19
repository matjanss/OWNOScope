// The waveforms and commands, tested on the PC.
#include <unity.h>

#include <string>
#include <vector>

#include "command.h"
#include "pattern.h"
#include "wave.h"

using namespace siggen;

void setUp() {}
void tearDown() {}

// The level of a channel at a time.
static bool at(const Pattern& p, int ch, uint64_t ns) {
    uint8_t levels = p.idleLevels();
    for (const Step& s : p.compile()) {
        if (s.ns > ns) break;
        levels = s.levels;
    }
    return (levels >> ch) & 1;
}

static std::string apply(Pattern& p, const char* line) { return applyPattern(p, parseCommand(line)); }

static void uart_bits_lie_where_the_baud_rate_puts_them() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "uart 1 10000 8N1 53").c_str());
    // 100 us per bit; two idle bits, start, 0x53 least significant first, stop, two idle.
    const char* expected = "11" "0" "11001010" "1" "11";
    for (int i = 0; expected[i]; i++) TEST_ASSERT_EQUAL(expected[i] == '1', at(p, 0, i * 100000 + 50000));
    TEST_ASSERT_EQUAL_UINT64(1400000, p.length());
    TEST_ASSERT_NULL(p.check());
}

static void the_longest_pattern_compiles_the_same_twice() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "pulse 1 2us 2us count=2000").c_str());
    TEST_ASSERT_EQUAL(MAX_EDGES, p.edgeCount());
    TEST_ASSERT_NULL(p.check());
    TEST_ASSERT_EQUAL(MAX_EDGES, p.compile().size());
    TEST_ASSERT_EQUAL(MAX_EDGES, p.compile().size());
}

static void uart_formats_parity_order_and_idle_low() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "uart 2 10000 9E2 101 order=msb idle=low").c_str());
    // Mark is low here. Data 1 0000 0001 from the top, even parity of two ones is 0.
    const char* logic = "11" "0" "100000001" "0" "11" "11";
    for (int i = 0; logic[i]; i++) TEST_ASSERT_EQUAL(logic[i] != '1', at(p, 1, i * 100000 + 50000));
}

static void uart_faults_spoil_one_word() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "uart 1 10000 8O1 00 00 fault=parity word=1").c_str());
    TEST_ASSERT_TRUE(at(p, 0, (2 + 9) * 100000 + 50000));
    TEST_ASSERT_FALSE(at(p, 0, (2 + 11 + 9) * 100000 + 50000));
    p.clear();
    TEST_ASSERT_EQUAL_STRING("", apply(p, "uart 1 10000 8N1 ff fault=stop").c_str());
    TEST_ASSERT_FALSE(at(p, 0, (2 + 9) * 100000 + 50000));
    TEST_ASSERT_TRUE(at(p, 0, p.length() - 50000));
}

static void a_second_command_follows_on_the_same_channel() {
    Pattern p;
    apply(p, "uart 1 10000 8N1 00");
    const uint64_t first = p.length();
    apply(p, "uart 1 10000 8N1 00");
    TEST_ASSERT_EQUAL_UINT64(2 * first, p.length());
    // The other channel starts at the beginning.
    apply(p, "uart 2 10000 8N1 00");
    TEST_ASSERT_EQUAL_UINT64(first, p.end(1));
    TEST_ASSERT_EQUAL_STRING("the channel idles at the other level", apply(p, "uart 1 9600 8N1 00 idle=low").c_str());
}

// What an I2C listener reads: bits at rising clock edges, S and P for start and stop.
static std::string listen_i2c(const Pattern& p) {
    std::string heard;
    uint8_t before = p.idleLevels();
    for (const Step& s : p.compile()) {
        const bool scl = s.levels & 1, sda = s.levels & 2;
        const bool scl0 = before & 1, sda0 = before & 2;
        // Both lines never change at once.
        TEST_ASSERT_TRUE(scl == scl0 || sda == sda0);
        if (scl && scl0 && sda != sda0) heard += sda ? 'P' : 'S';
        if (scl && !scl0) heard += sda ? '1' : '0';
        before = s.levels;
    }
    return heard;
}

static void i2c_write_with_acknowledges() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "i2c 50 w a5").c_str());
    // The clock rises once more before a stop.
    TEST_ASSERT_EQUAL_STRING("S101000000101001010" "0P", listen_i2c(p).c_str());
    TEST_ASSERT_NULL(p.check());
}

static void i2c_repeated_start_read_and_nack() {
    Pattern p;
    apply(p, "i2c 3c w 00 stop=0 nack=0");
    apply(p, "i2c 3c r 12 34");
    TEST_ASSERT_EQUAL_STRING(
        "S011110001000000000" "1S" "011110010" "000100100" "001101001" "0P", listen_i2c(p).c_str());
}

// Words an SPI listener reads on the sampling edge of a mode.
static std::vector<uint16_t> listen_spi(const Pattern& p, int mode, int bits) {
    const bool rising = mode == 0 || mode == 3;
    std::vector<uint16_t> words;
    uint8_t before = p.idleLevels();
    int n = 0;
    uint16_t word = 0;
    for (const Step& s : p.compile()) {
        const bool clock = s.levels & 1, clock0 = before & 1;
        if (clock != clock0 && clock == rising) {
            // Data holds still across the sampling edge.
            TEST_ASSERT_EQUAL(before & 2, s.levels & 2);
            word = word << 1 | ((s.levels >> 1) & 1);
            if (++n == bits) {
                words.push_back(word);
                n = 0;
                word = 0;
            }
        }
        before = s.levels;
    }
    return words;
}

static void spi_all_modes() {
    for (int mode = 0; mode < 4; mode++) {
        Pattern p;
        const std::string line = "spi a5 01 80 ff mode=" + std::to_string(mode) + " pause=50us";
        TEST_ASSERT_EQUAL_STRING("", apply(p, line.c_str()).c_str());
        TEST_ASSERT_EQUAL((mode & 2) != 0, p.idle(0));
        const std::vector<uint16_t> words = listen_spi(p, mode, 8);
        const std::vector<uint16_t> sent = {0xa5, 0x01, 0x80, 0xff};
        TEST_ASSERT_TRUE(words == sent);
        TEST_ASSERT_NULL(p.check());
    }
    Pattern p;
    apply(p, "spi 123 bits=12 order=lsb");
    TEST_ASSERT_EQUAL_HEX16(0xc48, listen_spi(p, 0, 12).at(0));
}

static void pulses_and_limits() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "pulse 2 200ns 10us count=3").c_str());
    TEST_ASSERT_EQUAL(6, p.compile().size());
    TEST_ASSERT_FALSE(at(p, 1, 9999));
    TEST_ASSERT_TRUE(at(p, 1, 10100));
    TEST_ASSERT_NULL(p.check());
    // Changes on the two channels that nearly coincide cannot be played.
    apply(p, "pulse 1 200ns 10050ns");
    TEST_ASSERT_NOT_NULL(p.check());
    p.clear();
    TEST_ASSERT_EQUAL_STRING("the pattern is empty", p.check());
    TEST_ASSERT_NOT_EQUAL(0, apply(p, "pulse 1 100ns 1us").size());
    apply(p, "pulse 1 1s 1s count=3");
    TEST_ASSERT_EQUAL_STRING("the pattern is longer than 4 s", p.check());
}

static void mistakes_in_commands_are_refused() {
    const char* bad[] = {
        "uart 3 9600 8N1 00",   "uart 1 9600 8X1 00",    "uart 1 9600 8N1",        "uart 1 9600 7N1 80",
        "uart 1 9600 8N1 zz",   "uart 1 9600 8N1 00 oder=msb", "uart 1 9600 8N1 00 order=up",
        "uart 1 9600 8N1 00 fault=parity", "uart 1 3M 8N1 00", "i2c 80 w 00",       "i2c 50 x 00",
        "i2c 50 w 100",         "spi",                   "spi 00 mode=4",          "spi 100",
        "pulse 1 1 1",          "clear now",
    };
    for (const char* line : bad) {
        Pattern p;
        TEST_ASSERT_TRUE_MESSAGE(!apply(p, line).empty(), line);
        TEST_ASSERT_TRUE_MESSAGE(p.empty(), line);
    }
}

// The levels in the middle of each bit time, as text.
static std::string sampled(const Pattern& p, int ch, uint64_t start, uint64_t bit, int count) {
    std::string out;
    for (int i = 0; i < count; i++) out += at(p, ch, start + i * bit + bit / 2) ? '1' : '0';
    return out;
}

static void can_frames_are_stuffed_and_checked() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "can 1 0 rate=100k").c_str());
    TEST_ASSERT_NULL(p.check());
    // Eight bits of rest, then dominant bits with a recessive stuff bit after each five.
    TEST_ASSERT_EQUAL_STRING("11111111" "000001" "000001" "000001" "0000", sampled(p, 0, 0, 10000, 30).c_str());
    // 34 bits to the end of the check sum (all zero for an all-zero frame) are stuffed
    // into 40; then delimiter, acknowledge, delimiter, end of frame and pause.
    TEST_ASSERT_EQUAL_STRING("1" "0" "11111111111", sampled(p, 0, (8 + 40) * 10000, 10000, 13).c_str());
    TEST_ASSERT_EQUAL_UINT64((8 + 40 + 13) * 10000, p.length());
    p.clear();
    TEST_ASSERT_EQUAL_STRING("", apply(p, "can 2 1ABCDEF0 11 22 ext=1 ack=0").c_str());
    TEST_ASSERT_NULL(p.check());
    TEST_ASSERT_TRUE(!apply(p, "can 1 800").empty());
    TEST_ASSERT_TRUE(!apply(p, "can 1 1 00 remote=1").empty());
}

static void lin_frames_have_break_sync_parity_and_checksum() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "lin 1 23 12 baud=10k").c_str());
    // Rest, break, delimiter, sync 0x55 and the identifier 0x23, protected as 0xA3.
    TEST_ASSERT_EQUAL_STRING("1111" "0000000000000" "1" "0101010101" "1" "0110001011",
                             sampled(p, 0, 0, 100000, 39).c_str());
    // Data 0x12, then the enhanced check sum: ~(0xA3 + 0x12) = 0x4A.
    TEST_ASSERT_EQUAL_STRING("0010010001" "1" "0010100101", sampled(p, 0, 40 * 100000, 100000, 21).c_str());
    TEST_ASSERT_NULL(p.check());
    TEST_ASSERT_TRUE(!apply(p, "lin 1 40").empty());
}

static void one_wire_reset_presence_and_slots() {
    Pattern p;
    TEST_ASSERT_EQUAL_STRING("", apply(p, "onewire 1 01").c_str());
    TEST_ASSERT_TRUE(at(p, 0, 40000));
    TEST_ASSERT_FALSE(at(p, 0, 50000 + 240000));
    TEST_ASSERT_TRUE(at(p, 0, 50000 + 495000));
    TEST_ASSERT_FALSE(at(p, 0, 50000 + 570000));
    // The first slot, a one, begins 960 us after the reset began; the next is a zero.
    const uint64_t first = 50000 + 960000;
    TEST_ASSERT_FALSE(at(p, 0, first + 3000));
    TEST_ASSERT_TRUE(at(p, 0, first + 20000));
    TEST_ASSERT_FALSE(at(p, 0, first + 70000 + 30000));
    TEST_ASSERT_EQUAL_UINT64(first + 8 * 70000 + 50000, p.length());
    TEST_ASSERT_NULL(p.check());
}

static void numbers_with_units() {
    uint64_t ns;
    TEST_ASSERT_TRUE(parseTime("2.5ms", ns));
    TEST_ASSERT_EQUAL_UINT64(2500000, ns);
    TEST_ASSERT_FALSE(parseTime("5", ns));
    TEST_ASSERT_FALSE(parseTime("-1us", ns));
    double hz;
    TEST_ASSERT_TRUE(parseFrequency("1.5M", hz));
    TEST_ASSERT_EQUAL_DOUBLE(1.5e6, hz);
    TEST_ASSERT_FALSE(parseFrequency("1x", hz));
}

static void ledc_hits_the_test_frequencies() {
    const uint32_t exact[] = {1, 2, 50, 1000, 10000, 100000, 1000000, 10000000, 20000000};
    for (uint32_t hz : exact) {
        LedcPlan plan;
        TEST_ASSERT_TRUE(planLedc(hz, plan));
        TEST_ASSERT_FLOAT_WITHIN(hz * 50e-6, hz, plan.hz);
    }
    LedcPlan plan;
    planLedc(1000, plan);
    TEST_ASSERT_EQUAL_DOUBLE(1000.0, plan.hz);
    // Fine duty and delay steps.
    TEST_ASSERT_TRUE(plan.bits >= 14);
    // At 1 MHz equal periods matter more.
    planLedc(1000000, plan);
    TEST_ASSERT_EQUAL(4, plan.bits);
    TEST_ASSERT_EQUAL(0, plan.divider % 256);
    TEST_ASSERT_FALSE(planLedc(0, plan));
    TEST_ASSERT_FALSE(planLedc(30000000, plan));
}

static float volts(uint8_t code) { return code * 3.3f / 255; }

// The lowest and highest sample over so many seconds.
static void extremes(const Wave& w, WaveState& s, float seconds, float& low, float& high) {
    low = 10;
    high = -10;
    for (int i = 0; i < static_cast<int>(seconds / 50e-6f); i++) {
        const float v = volts(nextSample(w, s, 50e-6f));
        low = v < low ? v : low;
        high = v > high ? v : high;
    }
}

// A wave's samples over one period, 200 of them.
static std::vector<float> period(const char* command) {
    Wave w;
    int ch = 0;
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand(command), ch, w).c_str());
    WaveState s = startWave(w);
    uint8_t codes[400];
    // Every other byte, as two channels share a buffer.
    fill(w, s, 1.0f / 200 / w.hz, codes, 200, 2);
    std::vector<float> v;
    for (int i = 0; i < 200; i++) v.push_back(volts(codes[2 * i]));
    return v;
}

// The volts of `count` samples of a running wave, 10 µs apart.
static std::vector<float> run(const Wave& w, WaveState& s, int count) {
    std::vector<float> v;
    for (int i = 0; i < count; i++) v.push_back(volts(nextSample(w, s, 10e-6f)));
    return v;
}

// Samples away from the middle.
static int away(const std::vector<float>& v) {
    int n = 0;
    for (float x : v) n += std::fabs(x - 1.65f) > 0.5f;
    return n;
}

static void bursts_gates_and_steps() {
    Wave w;
    int ch = 0;
    // Three periods of 1 kHz every 10 ms: 300 samples of 1000.
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 square 1k 2 burst=3 period=10ms"), ch, w).c_str());
    WaveState s = startWave(w);
    TEST_ASSERT_INT_WITHIN(1, 300, away(run(w, s, 1000)));
    TEST_ASSERT_INT_WITHIN(1, 300, away(run(w, s, 1000)));

    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 square 1k 2 gate=2ms period=10ms"), ch, w).c_str());
    s = startWave(w);
    TEST_ASSERT_INT_WITHIN(1, 200, away(run(w, s, 1000)));

    // Once: nothing until it is fired, then one burst only.
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 square 1k 2 burst=2 period=10ms once=1"), ch, w).c_str());
    s = startWave(w);
    TEST_ASSERT_EQUAL_INT(0, away(run(w, s, 1000)));
    fire(w, s);
    TEST_ASSERT_INT_WITHIN(1, 200, away(run(w, s, 3000)));
    fire(w, s);
    TEST_ASSERT_INT_WITHIN(1, 200, away(run(w, s, 3000)));

    // A step holds, and each fire makes one edge.
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 step 1 2"), ch, w).c_str());
    s = startWave(w);
    for (float v : run(w, s, 100)) TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.65f, v);
    fire(w, s);
    for (float v : run(w, s, 100)) TEST_ASSERT_FLOAT_WITHIN(0.05f, 2.65f, v);
    fire(w, s);
    for (float v : run(w, s, 100)) TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.65f, v);

    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 square 1k 2 burst=3 gate=1ms"), ch, w).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 square 1k 2 burst=0"), ch, w).empty());
}

static void waves_are_modulated() {
    Wave w;
    int ch = 0;
    // 1 kHz carriers, keyed or swayed once every 20 ms; 10 µs a sample.
    auto start = [&](const char* command) {
        TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand(command), ch, w).c_str());
        return startWave(w);
    };
    // Rises through the middle in a stretch.
    auto rises = [](const std::vector<float>& v, int from, int to) {
        int n = 0;
        for (int i = from + 1; i < to; i++) n += v[i - 1] < 1.65f && v[i] >= 1.65f;
        return n;
    };
    auto largest = [](const std::vector<float>& v, int from, int to) {
        float top = 0;
        for (int i = from; i < to; i++) top = std::fmax(top, std::fabs(v[i] - 1.65f));
        return top;
    };

    WaveState s = start("wave 1 sine 1k 2 mod=ask rate=50");
    std::vector<float> v = run(w, s, 2000);
    TEST_ASSERT_FLOAT_WITHIN(0.03f, 1.0f, largest(v, 0, 1000));
    TEST_ASSERT_FLOAT_WITHIN(0.03f, 0.0f, largest(v, 1001, 2000));

    s = start("wave 1 sine 1k 2 mod=fsk rate=50 to=3k");
    v = run(w, s, 2000);
    TEST_ASSERT_INT_WITHIN(1, 10, rises(v, 0, 1000));
    TEST_ASSERT_INT_WITHIN(1, 30, rises(v, 1000, 2000));

    s = start("wave 1 sine 1k 2 mod=psk rate=50 shift=180");
    v = run(w, s, 2000);
    // A whole period apart on the two sides of the key, upside down.
    TEST_ASSERT_FLOAT_WITHIN(0.1f, 2.65f, v[24]);
    TEST_ASSERT_FLOAT_WITHIN(0.1f, 0.65f, v[1024]);

    // AM at 100 %: full at the sine's top, nothing at its bottom.
    s = start("wave 1 sine 10k 2 mod=am rate=50 depth=100");
    v = run(w, s, 2000);
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 1.0f, largest(v, 400, 600));
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.5f, largest(v, 0, 20));
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.0f, largest(v, 1490, 1510));

    // FM: faster in the first half of the sine, slower in the second.
    s = start("wave 1 sine 2k 2 mod=fm rate=50 dev=1k");
    v = run(w, s, 2000);
    TEST_ASSERT_INT_WITHIN(1, 26, rises(v, 0, 1000));
    TEST_ASSERT_INT_WITHIN(1, 14, rises(v, 1000, 2000));

    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 sine 1k 2 mod=fm dev=2k"), ch, w).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 sine 1k 2 mod=am burst=3"), ch, w).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 flat 1 0 mod=am"), ch, w).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 sine 1k 2 mod=qam"), ch, w).empty());
}

static void waves_step_through_a_sequence() {
    Wave w;
    int ch = 0;
    SeqStep steps[2];
    TEST_ASSERT_EQUAL_STRING("", parseStep(parseCommand("seq add 1k 2 10ms"), steps[0]).c_str());
    TEST_ASSERT_EQUAL_STRING("", parseStep(parseCommand("seq add 3k 1 5ms"), steps[1]).c_str());
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 sine 1k 2 seq=loop"), ch, w).c_str());
    w.steps = steps;
    w.stepCount = 2;
    auto rises = [](const std::vector<float>& v) {
        int n = 0;
        for (size_t i = 1; i < v.size(); i++) n += v[i - 1] < 1.65f && v[i] >= 1.65f;
        return n;
    };
    auto top = [](const std::vector<float>& v) {
        float t = 0;
        for (float x : v) t = std::fmax(t, x - 1.65f);
        return t;
    };
    WaveState s = startWave(w);
    for (int round = 0; round < 2; round++) {
        const std::vector<float> first = run(w, s, 1000), second = run(w, s, 500);
        TEST_ASSERT_INT_WITHIN(1, 10, rises(first));
        TEST_ASSERT_FLOAT_WITHIN(0.05f, 1.0f, top(first));
        TEST_ASSERT_INT_WITHIN(1, 15, rises(second));
        TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.5f, top(second));
    }
    // Once: the last step stays.
    w.repeat = false;
    s = startWave(w);
    run(w, s, 1000);
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.5f, top(run(w, s, 500)));
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.5f, top(run(w, s, 2000)));

    TEST_ASSERT_TRUE(!parseStep(parseCommand("seq add 1k 2 10us"), steps[0]).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 sine 1k 2 seq=loop mod=am"), ch, w).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 flat 1 0 seq=once"), ch, w).empty());
}

static void waves_have_their_shapes_duty_and_phase() {
    const std::vector<float> triangle = period("wave 1 triangle 1k 2");
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 1.65f, triangle[199]);
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 2.65f, triangle[49]);
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 0.65f, triangle[149]);
    const std::vector<float> up = period("wave 1 up 1k 2");
    TEST_ASSERT_TRUE(up[1] < up[100] && up[100] < up[190]);
    const std::vector<float> down = period("wave 1 down 1k 2");
    TEST_ASSERT_TRUE(down[1] > down[100] && down[100] > down[190]);
    const std::vector<float> square = period("wave 1 square 1k 2 duty=20");
    int high = 0;
    for (float v : square) high += v > 1.65f;
    TEST_ASSERT_INT_WITHIN(2, 40, high);
    const std::vector<float> ahead = period("wave 1 sine 1k 2 phase=90");
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 2.65f, ahead[199]);
    float low = 10, top = -10;
    for (float v : period("wave 1 flat 1k 0 pink=0.5")) {
        low = v < low ? v : low;
        top = v > top ? v : top;
    }
    TEST_ASSERT_TRUE(top - low > 0.2f && top - low < 1.01f);
}

static void waves_have_their_size_offset_and_additions() {
    Wave w;
    int ch = 0;
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 2 square 1k 1.0 offset=1.5"), ch, w).c_str());
    TEST_ASSERT_EQUAL(1, ch);
    WaveState s = startWave(w);
    float low, high;
    extremes(w, s, 0.01f, low, high);
    TEST_ASSERT_FLOAT_WITHIN(0.01f, 1.0f, low);
    TEST_ASSERT_FLOAT_WITHIN(0.01f, 2.0f, high);
    // Stepped, then ramped half of the way in half of the time.
    rampWave(s, 0.2f, 0);
    extremes(w, s, 0.01f, low, high);
    TEST_ASSERT_FLOAT_WITHIN(0.02f, 0.2f, high - low);
    rampWave(s, 1.2f, 1.0f);
    extremes(w, s, 0.5f, low, high);
    TEST_ASSERT_FLOAT_WITHIN(0.03f, 0.7f, s.vpp);
    extremes(w, s, 1.0f, low, high);
    TEST_ASSERT_FLOAT_WITHIN(0.001f, 1.2f, s.vpp);

    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 flat 1 0 hum=0.1 noise=0.02"), ch, w).c_str());
    s = startWave(w);
    extremes(w, s, 0.1f, low, high);
    TEST_ASSERT_FLOAT_WITHIN(0.03f, 0.14f, high - low);

    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 flat 1 0 spike=1 every=10ms"), ch, w).c_str());
    s = startWave(w);
    int spikes = 0;
    for (int i = 0; i < 2000; i++) spikes += volts(nextSample(w, s, 50e-6f)) > 2.5f;
    TEST_ASSERT_INT_WITHIN(1, 10, spikes);

    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 sine 1k 3.3 offset=3.3 spike=3.3 hum=3.3"), ch, w).c_str());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 square 1k 4"), ch, w).empty());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 saw 1k 1"), ch, w).empty());
    float vpp, seconds;
    TEST_ASSERT_EQUAL_STRING("", parseRamp(parseCommand("ramp 1 0.5 time=2s"), ch, vpp, seconds).c_str());
    TEST_ASSERT_FLOAT_WITHIN(0.001f, 2.0f, seconds);
}

// Amplitude (in volts) of the part of `v` at `hz`, samples `dt` apart.
static float amplitudeAt(const float* v, int n, float dt, float hz) {
    double re = 0, im = 0;
    for (int i = 0; i < n; i++) {
        const double a = 6.283185307179586 * hz * dt * i;
        re += v[i] * std::cos(a);
        im += v[i] * std::sin(a);
    }
    return static_cast<float>(2.0 * std::sqrt(re * re + im * im) / n);
}

void waves_make_two_tones_with_the_hum(void) {
    int ch = 0;
    Wave w;
    // A DIN pair: 250 Hz, and 8 kHz a quarter of its size (the DAC stays within 0 to 3.3 V).
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 sine 250 2.0 hum=0.5 humhz=8000"), ch, w).c_str());
    TEST_ASSERT_TRUE(!parseWave(parseCommand("wave 1 sine 250 2.0 hum=0.5 humhz=60000"), ch, w).empty());
    TEST_ASSERT_EQUAL_STRING("", parseWave(parseCommand("wave 1 sine 250 2.0 hum=0.5 humhz=8000"), ch, w).c_str());
    WaveState s = startWave(w);
    const float dt = 5e-6f;
    const int n = 80000;
    static float v[n];
    for (int i = 0; i < n; i++) v[i] = volts(nextSample(w, s, dt));
    const float low = amplitudeAt(v, n, dt, 250);
    const float high = amplitudeAt(v, n, dt, 8000);
    TEST_ASSERT_FLOAT_WITHIN(0.05f, 1.0f, low);
    TEST_ASSERT_FLOAT_WITHIN(0.0125f, 0.25f, high);
}

int main() {
    UNITY_BEGIN();
    RUN_TEST(waves_make_two_tones_with_the_hum);
    RUN_TEST(uart_bits_lie_where_the_baud_rate_puts_them);
    RUN_TEST(the_longest_pattern_compiles_the_same_twice);
    RUN_TEST(uart_formats_parity_order_and_idle_low);
    RUN_TEST(uart_faults_spoil_one_word);
    RUN_TEST(a_second_command_follows_on_the_same_channel);
    RUN_TEST(i2c_write_with_acknowledges);
    RUN_TEST(i2c_repeated_start_read_and_nack);
    RUN_TEST(spi_all_modes);
    RUN_TEST(can_frames_are_stuffed_and_checked);
    RUN_TEST(lin_frames_have_break_sync_parity_and_checksum);
    RUN_TEST(one_wire_reset_presence_and_slots);
    RUN_TEST(pulses_and_limits);
    RUN_TEST(mistakes_in_commands_are_refused);
    RUN_TEST(numbers_with_units);
    RUN_TEST(ledc_hits_the_test_frequencies);
    RUN_TEST(waves_have_their_size_offset_and_additions);
    RUN_TEST(waves_have_their_shapes_duty_and_phase);
    RUN_TEST(bursts_gates_and_steps);
    RUN_TEST(waves_are_modulated);
    RUN_TEST(waves_step_through_a_sequence);
    return UNITY_END();
}
