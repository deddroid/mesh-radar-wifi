#pragma once

#include <stdint.h>
#include "esp_err.h"

// Single WS2812 on GPIO 8, driven by RMT.
esp_err_t status_led_init(void);
void status_led_set(uint8_t r, uint8_t g, uint8_t b);
