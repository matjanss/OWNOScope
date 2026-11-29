#include "player.h"

#include <Arduino.h>
#include <atomic>

#include "esp_cpu.h"
#include "soc/gpio_struct.h"

namespace player {
namespace {

struct Item {
    uint32_t cycles;
    uint32_t levels;  // as bits of the GPIO output register
};

// Frames up to this long are played with interrupts off. The interrupt watchdog
// allows 300 ms.
constexpr uint64_t QUIET_NS = 50000000ULL;
// Head start for the loop before the first change.
constexpr uint32_t LEAD_CYCLES = 2400;

int pins[siggen::CHANNELS];
std::vector<Item> items;
uint32_t idleBits = 0;
uint32_t pinMask = 0;
uint32_t lengthCycles = 0;
uint32_t restMs = 1;
bool quiet = true;
std::atomic<bool> wanted{false};
std::atomic<bool> busy{false};
TaskHandle_t task = nullptr;
portMUX_TYPE mux = portMUX_INITIALIZER_UNLOCKED;

uint32_t bitsOf(uint8_t levels) {
    uint32_t bits = 0;
    for (int c = 0; c < siggen::CHANNELS; c++) {
        if (levels & (1 << c)) bits |= 1u << pins[c];
    }
    return bits;
}

// Both pins change in one register write. Nothing else writes the output register
// while a pattern plays.
inline void IRAM_ATTR write(uint32_t bits) { GPIO.out = (GPIO.out & ~pinMask) | bits; }

void IRAM_ATTR frame(const Item* list, size_t n) {
    write(idleBits);
    const uint32_t start = esp_cpu_get_cycle_count() + LEAD_CYCLES;
    for (size_t i = 0; i < n; i++) {
        while (static_cast<int32_t>(esp_cpu_get_cycle_count() - start - list[i].cycles) < 0) {
            if (!wanted.load(std::memory_order_relaxed)) return;
        }
        write(list[i].levels);
    }
    while (static_cast<int32_t>(esp_cpu_get_cycle_count() - start - lengthCycles) < 0) {
        if (!wanted.load(std::memory_order_relaxed)) return;
    }
}

void run(void*) {
    for (;;) {
        ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
        while (wanted) {
            if (quiet) {
                taskENTER_CRITICAL(&mux);
                frame(items.data(), items.size());
                taskEXIT_CRITICAL(&mux);
            } else {
                frame(items.data(), items.size());
            }
            // Rest in short pieces so that a stop is quick. The rest also lets the
            // idle task feed its watchdog.
            for (uint32_t left = restMs; left > 0 && wanted;) {
                const uint32_t piece = left > 10 ? 10 : left;
                vTaskDelay(pdMS_TO_TICKS(piece));
                left -= piece;
            }
        }
        write(idleBits);
        busy = false;
    }
}

}  // namespace

void begin(int pin1, int pin2) {
    pins[0] = pin1;
    pins[1] = pin2;
    pinMask = (1u << pin1) | (1u << pin2);
    xTaskCreatePinnedToCore(run, "player", 4096, nullptr, 2, &task, 0);
}

void start(const std::vector<siggen::Step>& steps, uint8_t idle, uint64_t lengthNs, uint64_t periodNs) {
    stop();
    const uint64_t mhz = getCpuFrequencyMhz();
    items.clear();
    items.reserve(steps.size());
    for (const siggen::Step& s : steps) {
        items.push_back({static_cast<uint32_t>(s.ns * mhz / 1000), bitsOf(s.levels)});
    }
    idleBits = bitsOf(idle);
    lengthCycles = static_cast<uint32_t>(lengthNs * mhz / 1000);
    const uint64_t rest = periodNs > lengthNs ? (periodNs - lengthNs) / 1000000 : 0;
    restMs = rest < 1 ? 1 : static_cast<uint32_t>(rest);
    quiet = lengthNs <= QUIET_NS;
    wanted = true;
    busy = true;
    xTaskNotifyGive(task);
}

void stop() {
    wanted = false;
    while (busy) delay(1);
}

bool running() { return busy; }

}  // namespace player
