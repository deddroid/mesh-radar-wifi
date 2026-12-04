#pragma once

#include <stdint.h>
#include "esp_err.h"
#include "link_table.h"

#define DISPLAY_TOP_LINKS 4

// What the screen shows; built once per second by the capture task.
typedef struct {
    uint8_t channel;
    uint16_t links;
    uint32_t frames_per_second;
    uint32_t dropped;        // queue + serial drops since boot
    int top_count;
    link_summary_t top[DISPLAY_TOP_LINKS];
} display_model_t;

// ST7789 172x320 on the Waveshare ESP32-C6-LCD-1.47, used in landscape.
esp_err_t display_init(void);

// Redraws the whole screen. Blocks until the SPI transfers are done.
void display_show(const display_model_t *m);

// Shows up to 6 short lines of text instead (set-up instructions); the first is a title.
void display_show_text(const char *const lines[], int count);

// Full scale of the motion bar, in the same unit as link_summary_t.motion.
// Chosen from the home test of 26/11/2026: turbulence std on router -> listener links was
// about 4 with the room still and about 13 with a person walking across the link (PC tool,
// 2 s windows; the firmware uses the last 32 frames, which is shorter on busy links).
#define DISPLAY_MOTION_FULL_SCALE 15.0f
