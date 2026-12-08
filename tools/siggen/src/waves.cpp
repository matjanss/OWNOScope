#include "waves.h"

#include <Arduino.h>
#include <atomic>

#include "esp_cpu.h"
#include "esp_task_wdt.h"
#include "outputs.h"
#include "wave.h"

namespace waves {
namespace {

constexpr uint32_t PERIOD_US = 50;

siggen::Wave wave[2];
siggen::WaveState state[2];
bool active[2] = {false, false};
std::atomic<bool> any{false};
// Held while a sample is made and while a wave is changed.
SemaphoreHandle_t lock = nullptr;
TaskHandle_t task = nullptr;

void run(void*) {
    for (;;) {
        ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        const uint32_t cycles = PERIOD_US * getCpuFrequencyMhz();
        uint32_t next = esp_cpu_get_cycle_count();
        while (any) {
            next += cycles;
            while (static_cast<int32_t>(esp_cpu_get_cycle_count() - next) < 0) {
            }
            xSemaphoreTake(lock, portMAX_DELAY);
            for (int c = 0; c < 2; c++) {
                if (active[c]) outputs::dacWrite(c, siggen::nextSample(wave[c], state[c], PERIOD_US * 1e-6f));
            }
            xSemaphoreGive(lock);
            // Fallen far behind: start counting anew rather than catching up.
            if (static_cast<int32_t>(esp_cpu_get_cycle_count() - next) > static_cast<int32_t>(20 * cycles)) {
                next = esp_cpu_get_cycle_count();
            }
        }
    }
}

}  // namespace

void begin() {
    lock = xSemaphoreCreateMutex();
    // A running wave keeps this core busy; the generator has nothing else to do there.
    // So the watchdog is not to wait for that core's idle task.
    esp_task_wdt_config_t watchdog = {};
    watchdog.timeout_ms = 5000;
    watchdog.idle_core_mask = 0;
    watchdog.trigger_panic = true;
    esp_task_wdt_reconfigure(&watchdog);
    xTaskCreatePinnedToCore(run, "waves", 4096, nullptr, 2, &task, 0);
}

void start(int ch, const siggen::Wave& w) {
    xSemaphoreTake(lock, portMAX_DELAY);
    wave[ch] = w;
    state[ch] = siggen::startWave(w);
    active[ch] = true;
    xSemaphoreGive(lock);
    any = true;
    xTaskNotifyGive(task);
}

bool ramp(int ch, float vpp, float seconds) {
    xSemaphoreTake(lock, portMAX_DELAY);
    const bool running = active[ch];
    if (running) siggen::rampWave(state[ch], vpp, seconds);
    xSemaphoreGive(lock);
    return running;
}

void stop(int ch) {
    xSemaphoreTake(lock, portMAX_DELAY);
    active[ch] = false;
    any = active[0] || active[1];
    xSemaphoreGive(lock);
}

}  // namespace waves
