#pragma once

#include <stdint.h>
#include "esp_err.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"

// Starts the radio in promiscuous mode on `channel` and pushes every valid CSI report
// into `frames` (items are csi_frame_t). By itself it never associates and never
// transmits; net_start() may then join a saved network (see net.h).
esp_err_t csi_capture_start(QueueHandle_t frames, uint8_t channel);

typedef struct {
    uint32_t received;  // CSI callbacks with a valid channel estimate
    uint32_t invalid;   // callbacks without a valid estimate (skipped)
    uint32_t dropped;   // valid reports lost because the queue was full
} csi_capture_counters_t;

csi_capture_counters_t csi_capture_counters(void);
