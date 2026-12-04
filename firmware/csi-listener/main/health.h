#pragma once

#include <stdint.h>

// How the board itself is doing, for the status page.
typedef struct {
    float temperature_c;       // chip temperature; NAN if the sensor is not available
    uint8_t cpu_percent;       // share of the last second the CPU was not idle
    uint32_t frames_per_second;
    uint32_t heap_free;        // bytes
    uint32_t heap_min;         // lowest free heap since boot
    uint32_t heap_total;
    const char *reset_reason;  // why the board last restarted
    uint32_t heap_largest;     // largest block that can still be allocated
    // Fixed facts about the board and the firmware, read once at start-up.
    char chip[24];             // e.g. "ESP32-C6 rev 0.2"
    uint8_t cores;
    uint16_t cpu_mhz;
    uint32_t flash_bytes;      // size of the flash chip
    uint32_t app_bytes;        // size of the running firmware image
    uint32_t slot_bytes;       // size of the slot it sits in
} health_t;

void health_init(void);

// Call once a second with the frames captured in that second.
void health_sample(uint32_t frames_per_second);

void health_get(health_t *out);
