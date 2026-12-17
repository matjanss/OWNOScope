#include "waves.h"

#include <Arduino.h>
#include <atomic>
#include <cstring>

#include "driver/dac_continuous.h"
#include "wave.h"

namespace waves {
namespace {

// Samples of one channel made at a time: about half a millisecond.
constexpr size_t BLOCK = 256;

siggen::Wave wave[2];
siggen::WaveState state[2];
// Each channel's own copy of its sequence.
siggen::SeqStep steps[2][siggen::MAX_STEPS];
bool active[2] = {false, false};
// Held while a block is made and written, and while a wave is changed.
SemaphoreHandle_t lock = nullptr;
// A change is waiting for the lock: the task is to let go of it.
std::atomic<int> changing{0};
// A firing is waiting for the next block: the output is not paused for it.
std::atomic<bool> firing{false};
TaskHandle_t task = nullptr;
dac_continuous_handle_t dma = nullptr;
// The channels the stream drives, a bit each.
int driven = 0;

struct Change {
    Change() {
        changing++;
        xSemaphoreTake(lock, portMAX_DELAY);
    }
    ~Change() {
        xSemaphoreGive(lock);
        changing--;
    }
};

// Set the stream up anew if other channels are to be driven. The one that goes on
// pauses for a moment.
esp_err_t rebuild() {
    const int mask = (active[0] ? 1 : 0) | (active[1] ? 2 : 0);
    if (mask == driven) return ESP_OK;
    if (dma) {
        dac_continuous_disable(dma);
        dac_continuous_del_channels(dma);
        dma = nullptr;
    }
    driven = 0;
    if (!mask) return ESP_OK;
    dac_continuous_config_t c = {};
    c.chan_mask = static_cast<dac_channel_mask_t>(mask);
    c.desc_num = 4;
    c.buf_size = 2048;
    // The chip converts twice as fast as the driver is told (measured on the scope).
    c.freq_hz = mask == 3 ? RATE : RATE / 2;
    c.clk_src = DAC_DIGI_CLK_SRC_DEFAULT;
    // With two channels the samples take turns.
    c.chan_mode = DAC_CHANNEL_MODE_ALTER;
    esp_err_t e = dac_continuous_new_channels(&c, &dma);
    if (e != ESP_OK) {
        dma = nullptr;
        return e;
    }
    e = dac_continuous_enable(dma);
    if (e != ESP_OK) {
        dac_continuous_del_channels(dma);
        dma = nullptr;
        return e;
    }
    driven = mask;
    return ESP_OK;
}

// Whether a wave does something when it is fired.
bool waits(const siggen::Wave& w) { return w.shape == siggen::Shape::Step || w.once; }

void run(void*) {
    static uint8_t block[2 * BLOCK];
    for (;;) {
        ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        while (driven) {
            if (changing) {
                vTaskDelay(1);
                continue;
            }
            xSemaphoreTake(lock, portMAX_DELAY);
            if (firing.exchange(false)) {
                for (int c = 0; c < 2; c++) {
                    if (active[c] && waits(wave[c])) siggen::fire(wave[c], state[c]);
                }
            }
            if (driven) {
                const size_t n = driven == 3 ? 2 : 1;
                for (int c = 0; c < 2; c++) {
                    if (!(driven & (1 << c))) continue;
                    siggen::fill(wave[c], state[c], 1.0f / RATE, block + (n == 2 ? c : 0), BLOCK, n);
                }
                // Waits for room in the DMA's buffers, which lets the core rest.
                dac_continuous_write(dma, block, n * BLOCK, nullptr, 100);
            }
            xSemaphoreGive(lock);
        }
    }
}

}  // namespace

void begin() {
    lock = xSemaphoreCreateMutex();
    xTaskCreatePinnedToCore(run, "waves", 4096, nullptr, 2, &task, 0);
}

esp_err_t start(int ch, const siggen::Wave& w) {
    esp_err_t e;
    {
        Change change;
        wave[ch] = w;
        state[ch] = siggen::startWave(w);
        firing = false;
        for (size_t i = 0; i < w.stepCount; i++) steps[ch][i] = w.steps[i];
        wave[ch].steps = steps[ch];
        // In step with the other channel where the frequencies are the same, so that
        // `phase` means something.
        const int other = 1 - ch;
        if (active[other] && wave[other].hz == w.hz) state[ch].phase = state[other].phase;
        if (active[other] && wave[other].burst != siggen::Burst::None && w.burst != siggen::Burst::None &&
            wave[other].period == w.period && !w.once) {
            state[ch].burstAt = state[other].burstAt;
        }
        if (active[other] && wave[other].mod == w.mod && wave[other].rate == w.rate) {
            state[ch].modPhase = state[other].modPhase;
        }
        // The same sequence on the other channel: go on where it is.
        if (w.stepCount > 0 && active[other] && wave[other].stepCount == w.stepCount && wave[other].repeat == w.repeat &&
            memcmp(steps[other], steps[ch], w.stepCount * sizeof(siggen::SeqStep)) == 0) {
            state[ch].stepAt = state[other].stepAt;
            state[ch].stepSamples = state[other].stepSamples;
            state[ch].phase = state[other].phase;
        }
        active[ch] = true;
        e = rebuild();
        if (e != ESP_OK) {
            active[ch] = false;
            rebuild();
        }
    }
    xTaskNotifyGive(task);
    return e;
}

bool driving(int ch) { return active[ch]; }

bool fire() {
    // Both channels at the same sample: the task does it between two blocks.
    const bool any = (active[0] && waits(wave[0])) || (active[1] && waits(wave[1]));
    if (any) firing = true;
    return any;
}

bool ramp(int ch, float vpp, float seconds) {
    Change change;
    if (active[ch]) siggen::rampWave(state[ch], vpp, seconds);
    return active[ch];
}

void stop(int ch) {
    {
        Change change;
        if (!active[ch]) return;
        active[ch] = false;
        rebuild();
    }
    xTaskNotifyGive(task);
}

}  // namespace waves
