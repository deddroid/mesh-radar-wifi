#include "health.h"

#include <math.h>
#include <stdio.h>
#include "driver/temperature_sensor.h"
#include "esp_chip_info.h"
#include "esp_flash.h"
#include "esp_image_format.h"
#include "esp_ota_ops.h"
#include "sdkconfig.h"
#include "esp_heap_caps.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"

static temperature_sensor_handle_t s_sensor;
static uint32_t s_idle_before;
static uint32_t s_time_before;
static volatile uint8_t s_cpu_percent;
static volatile uint32_t s_frames_per_second;
static health_t s_fixed; // only the fields that never change

void health_init(void)
{
    temperature_sensor_config_t config = TEMPERATURE_SENSOR_CONFIG_DEFAULT(-10, 80);
    if (temperature_sensor_install(&config, &s_sensor) != ESP_OK
        || temperature_sensor_enable(s_sensor) != ESP_OK) {
        s_sensor = NULL; // the page then shows no temperature
    }

    esp_chip_info_t chip;
    esp_chip_info(&chip);
    snprintf(s_fixed.chip, sizeof s_fixed.chip, "%s rev %u.%u", CONFIG_IDF_TARGET, chip.revision / 100,
             chip.revision % 100);
    s_fixed.cores = chip.cores;
    s_fixed.cpu_mhz = CONFIG_ESP_DEFAULT_CPU_FREQ_MHZ;
    esp_flash_get_size(NULL, &s_fixed.flash_bytes);
    const esp_partition_t *running = esp_ota_get_running_partition();
    s_fixed.slot_bytes = running->size;
    esp_image_metadata_t image;
    esp_partition_pos_t where = {.offset = running->address, .size = running->size};
    if (esp_image_get_metadata(&where, &image) == ESP_OK) {
        s_fixed.app_bytes = image.image_len;
    }
}

void health_sample(uint32_t frames_per_second)
{
    s_frames_per_second = frames_per_second;
    // FreeRTOS counts the time each task runs with the esp_timer clock (microseconds);
    // what the idle task did not get in the last second is the load. Both counters are
    // 32-bit and wrap together, so the differences stay right.
    uint32_t idle = ulTaskGetIdleRunTimeCounter();
    uint32_t now = (uint32_t)esp_timer_get_time();
    uint32_t elapsed = now - s_time_before;
    uint32_t idled = idle - s_idle_before;
    if (elapsed > 0) {
        uint32_t idle_percent = (uint64_t)idled * 100 / elapsed;
        s_cpu_percent = idle_percent >= 100 ? 0 : 100 - idle_percent;
    }
    s_idle_before = idle;
    s_time_before = now;
}

static const char *reset_reason_name(void)
{
    switch (esp_reset_reason()) {
    case ESP_RST_POWERON: return "power on";
    case ESP_RST_SW: return "restart requested";
    case ESP_RST_PANIC: return "crash";
    case ESP_RST_INT_WDT:
    case ESP_RST_TASK_WDT:
    case ESP_RST_WDT: return "watchdog";
    case ESP_RST_BROWNOUT: return "power dip";
    case ESP_RST_USB: return "USB";
    case ESP_RST_EXT: return "reset pin";
    default: return "other";
    }
}

void health_get(health_t *out)
{
    *out = s_fixed;
    out->temperature_c = NAN;
    if (s_sensor) {
        temperature_sensor_get_celsius(s_sensor, &out->temperature_c);
    }
    out->cpu_percent = s_cpu_percent;
    out->frames_per_second = s_frames_per_second;
    out->heap_free = heap_caps_get_free_size(MALLOC_CAP_DEFAULT);
    out->heap_min = heap_caps_get_minimum_free_size(MALLOC_CAP_DEFAULT);
    out->heap_total = heap_caps_get_total_size(MALLOC_CAP_DEFAULT);
    out->heap_largest = heap_caps_get_largest_free_block(MALLOC_CAP_DEFAULT);
    out->reset_reason = reset_reason_name();
}
