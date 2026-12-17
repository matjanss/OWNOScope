#include "outputs.h"

#include <Arduino.h>
#include <cmath>

#include "command.h"
#include "driver/dac_cosine.h"
#include "driver/gpio.h"
#include "driver/ledc.h"
#include "driver/rtc_io.h"
#include "waves.h"

namespace outputs {
namespace {

enum class Mode { Level, Timer, Cosine, Dac };

Mode mode[2] = {Mode::Level, Mode::Level};
dac_cosine_handle_t cosine[2] = {nullptr, nullptr};
uint32_t cosineHz[2] = {0, 0};
// The cosine generator's size in volts, and whether it is upside down.
float cosineVpp[2] = {0, 0};
bool cosineInverted[2] = {false, false};
// The fastest sine that can be made by DMA.
constexpr uint32_t DMA_SINE_HZ = 50000;

const dac_channel_t DAC[2] = {DAC_CHAN_0, DAC_CHAN_1};  // GPIO25, GPIO26
const ledc_channel_t LEDC[2] = {LEDC_CHANNEL_0, LEDC_CHANNEL_1};
const ledc_timer_t TIMER[2] = {LEDC_TIMER_0, LEDC_TIMER_1};

void digital(int ch, bool high) {
    const gpio_num_t pin = static_cast<gpio_num_t>(PIN[ch]);
    rtc_gpio_deinit(pin);
    gpio_reset_pin(pin);
    gpio_set_level(pin, high);
    gpio_set_direction(pin, GPIO_MODE_OUTPUT);
}

std::string format(const char* fmt, ...) {
    char buffer[200];
    va_list args;
    va_start(args, fmt);
    vsnprintf(buffer, sizeof buffer, fmt, args);
    va_end(args);
    return buffer;
}

std::string failed(const char* what, esp_err_t e) { return format("ERR %s: %s", what, esp_err_to_name(e)); }

// Start a timer and put a channel on it, `shift` steps after the timer's zero.
std::string drive(int ch, ledc_timer_t timer, uint32_t duty, uint32_t shift) {
    ledc_channel_config_t c = {};
    c.gpio_num = PIN[ch];
    c.speed_mode = LEDC_HIGH_SPEED_MODE;
    c.channel = LEDC[ch];
    c.timer_sel = timer;
    c.duty = duty;
    c.hpoint = shift;
    const esp_err_t e = ledc_channel_config(&c);
    if (e != ESP_OK) return failed("ledc channel", e);
    mode[ch] = Mode::Timer;
    return "";
}

std::string startTimer(ledc_timer_t timer, uint32_t hz, const siggen::LedcPlan& plan) {
    ledc_timer_config_t t = {};
    t.speed_mode = LEDC_HIGH_SPEED_MODE;
    t.duty_resolution = static_cast<ledc_timer_bit_t>(plan.bits);
    t.timer_num = timer;
    t.freq_hz = hz;
    t.clk_cfg = LEDC_USE_APB_CLK;
    const esp_err_t e = ledc_timer_config(&t);
    return e == ESP_OK ? "" : failed("ledc timer", e);
}

// Duty in steps of the timer, never fully off or on.
uint32_t dutySteps(double duty, uint8_t bits) {
    const uint32_t full = 1u << bits;
    const uint32_t steps = static_cast<uint32_t>(std::lround(duty / 100.0 * full));
    return steps < 1 ? 1 : steps > full - 1 ? full - 1 : steps;
}

siggen::Wave sineWave(uint32_t hz, float vpp, bool inverted) {
    siggen::Wave w;
    w.shape = siggen::Shape::Sine;
    w.hz = static_cast<float>(hz);
    w.vpp = vpp;
    w.phase = inverted ? 180 : 0;
    return w;
}

// The DMA takes over both DACs, so a cosine on the other channel goes on as a wave.
std::string makeRoom(int ch) {
    const int other = 1 - ch;
    if (!cosine[other]) return "";
    if (cosineHz[other] > DMA_SINE_HZ) return "ERR the other channel's sine is too fast to run beside a wave";
    const siggen::Wave w = sineWave(cosineHz[other], cosineVpp[other], cosineInverted[other]);
    release(other);
    const esp_err_t e = waves::start(other, w);
    if (e != ESP_OK) return failed("dac", e);
    mode[other] = Mode::Dac;
    return "";
}

}  // namespace

void begin() {
    digital(0, false);
    digital(1, false);
}

void release(int ch) {
    waves::stop(ch);
    if (mode[ch] == Mode::Timer) ledc_stop(LEDC_HIGH_SPEED_MODE, LEDC[ch], 0);
    if (cosine[ch]) {
        dac_cosine_stop(cosine[ch]);
        dac_cosine_del_channel(cosine[ch]);
        cosine[ch] = nullptr;
    }
    digital(ch, false);
    mode[ch] = Mode::Level;
}

void off() {
    release(0);
    release(1);
}

std::string level(int ch, bool high) {
    release(ch);
    gpio_set_level(static_cast<gpio_num_t>(PIN[ch]), high);
    return format("OK CH%d %s", ch + 1, high ? "high" : "low");
}

std::string dc(int ch, double volts) {
    if (volts < 0 || volts > 3.3) return "ERR 0 to 3.3 V";
    release(ch);
    const std::string no = makeRoom(ch);
    if (!no.empty()) return no;
    siggen::Wave flat;
    flat.offset = static_cast<float>(volts);
    const esp_err_t e = waves::start(ch, flat);
    if (e != ESP_OK) return failed("dac", e);
    mode[ch] = Mode::Dac;
    const uint8_t code = static_cast<uint8_t>(std::lround(volts / 3.3 * 255));
    return format("OK CH%d dc code=%u nominal=%.3fV", ch + 1, code, code * 3.3 / 255);
}

std::string wave(int ch, const siggen::Wave& w) {
    release(ch);
    const std::string no = makeRoom(ch);
    if (!no.empty()) return no;
    const esp_err_t e = waves::start(ch, w);
    if (e != ESP_OK) return failed("dac", e);
    mode[ch] = Mode::Dac;
    return format("OK CH%d wave hz=%.2f vpp=%.3f offset=%.3f", ch + 1, w.hz, w.vpp, w.offset);
}

std::string ramp(int ch, float vpp, float seconds) {
    if (!waves::ramp(ch, vpp, seconds)) return "ERR no wave on that channel";
    return format("OK CH%d ramp to vpp=%.3f over %.3fs", ch + 1, vpp, seconds);
}

std::string fire() { return waves::fire() ? "OK fired" : "ERR nothing waits to be fired"; }

std::string floating(int ch) {
    release(ch);
    const gpio_num_t pin = static_cast<gpio_num_t>(PIN[ch]);
    gpio_set_direction(pin, GPIO_MODE_DISABLE);
    gpio_set_pull_mode(pin, GPIO_FLOATING);
    return format("OK CH%d floating", ch + 1);
}

std::string square(int ch, uint32_t hz, double duty) {
    siggen::LedcPlan plan;
    if (!siggen::planLedc(hz, plan)) return "ERR 1 Hz to 20 MHz";
    if (duty <= 0 || duty >= 100) return "ERR duty between 0 and 100";
    release(ch);
    std::string e = startTimer(TIMER[ch], hz, plan);
    const uint32_t steps = dutySteps(duty, plan.bits);
    if (e.empty()) e = drive(ch, TIMER[ch], steps, 0);
    if (!e.empty()) return e;
    return format("OK CH%d square hz=%.4f duty=%.4f", ch + 1, plan.hz, 100.0 * steps / (1u << plan.bits));
}

std::string pair(uint32_t hz, double duty, uint64_t delayNs) {
    siggen::LedcPlan plan;
    if (!siggen::planLedc(hz, plan)) return "ERR 1 Hz to 20 MHz";
    if (duty <= 0 || duty >= 100) return "ERR duty between 0 and 100";
    const uint32_t full = 1u << plan.bits;
    const double period = 1e9 / plan.hz;
    if (delayNs >= period) return "ERR the delay must be shorter than a period";
    const uint32_t shift = static_cast<uint32_t>(std::llround(delayNs / period * full)) % full;
    const uint32_t steps = dutySteps(duty, plan.bits);
    off();
    std::string e = startTimer(TIMER[0], hz, plan);
    if (e.empty()) e = drive(0, TIMER[0], steps, 0);
    if (e.empty()) e = drive(1, TIMER[0], steps, shift);
    if (!e.empty()) return e;
    return format("OK pair hz=%.4f duty=%.4f delay=%.1fns", plan.hz, 100.0 * steps / full, period * shift / full);
}

std::string sine(int ch, uint32_t hz, int attenuation, bool inverted) {
    dac_cosine_atten_t atten;
    switch (attenuation) {
        case 0: atten = DAC_COSINE_ATTEN_DB_0; break;
        case 6: atten = DAC_COSINE_ATTEN_DB_6; break;
        case 12: atten = DAC_COSINE_ATTEN_DB_12; break;
        case 18: atten = DAC_COSINE_ATTEN_DB_18; break;
        default: return "ERR atten must be 0, 6, 12 or 18";
    }
    if (hz < 130 || hz > 100000) return "ERR sine from 130 Hz to 100 kHz";
    const int other = 1 - ch;
    if (cosine[other] && cosineHz[other] != hz) return "ERR both sines share one frequency";
    release(ch);
    const float vpp = 3.2f / (1 << (attenuation / 6));
    if (waves::driving(other)) {
        if (hz > DMA_SINE_HZ) return "ERR beside a wave a sine goes up to 50 kHz";
        const esp_err_t e = waves::start(ch, sineWave(hz, vpp, inverted));
        if (e != ESP_OK) return failed("dac", e);
        mode[ch] = Mode::Dac;
        return format("OK CH%d sine hz~%lu atten=%d", ch + 1, static_cast<unsigned long>(hz), attenuation);
    }
    dac_cosine_config_t c = {};
    c.chan_id = DAC[ch];
    c.freq_hz = hz;
    c.clk_src = DAC_COSINE_CLK_SRC_DEFAULT;
    c.atten = atten;
    c.phase = inverted ? DAC_COSINE_PHASE_180 : DAC_COSINE_PHASE_0;
    esp_err_t e = dac_cosine_new_channel(&c, &cosine[ch]);
    if (e == ESP_OK) e = dac_cosine_start(cosine[ch]);
    if (e != ESP_OK) return failed("cosine", e);
    cosineHz[ch] = hz;
    cosineVpp[ch] = vpp;
    cosineInverted[ch] = inverted;
    mode[ch] = Mode::Cosine;
    // The generator steps coarsely; the scope tells the real frequency.
    return format("OK CH%d sine hz~%lu atten=%d", ch + 1, static_cast<unsigned long>(hz), attenuation);
}

}  // namespace outputs
