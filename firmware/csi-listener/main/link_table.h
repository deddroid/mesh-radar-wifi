#pragma once

#include <stdbool.h>
#include <stdint.h>
#include "csi_frame.h"

// A "link" is one (transmitter, receiver) pair heard by this listener, split by PHY
// family (HE vs. non-HE) and by CSI length, because each layout has its own sub-carrier
// set and its own turbulence level: mixed in one window they read as motion. Frames from
// an AP to different clients are different links: the AP beamforms per client.
typedef struct {
    uint8_t mac[6];
    uint8_t dmac[6];
    bool he;
    int8_t rssi;        // smoothed, dBm
    uint16_t fps;       // frames in the last full second
    float motion;       // std of turbulence over the last MOTION_WINDOW frames, in percent
} link_summary_t;

// Single-threaded: call all functions from the same task.
void link_table_add(const csi_frame_t *f, uint32_t now_ms);

// Rolls the per-second counters and forgets links silent for a while.
void link_table_tick_second(uint32_t now_ms);

// Fills `out` with up to `max` links, most active first. Returns how many.
int link_table_top(link_summary_t *out, int max);

// Links heard in the last few seconds.
int link_table_count(void);

// Amplitude turbulence of one frame: std/mean of |H| over its non-empty
// sub-carriers (as in ESPectre). Independent of AGC gain.
float csi_turbulence(const csi_frame_t *f);
