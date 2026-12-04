#pragma once

#include <stdint.h>

// HE20 SU frames carry 245 sub-carriers (490 bytes); everything else is smaller.
#define CSI_MAX_LEN 512

// One received PPDU with its channel estimate, copied out of the Wi-Fi task.
typedef struct {
    uint32_t timestamp_us;      // rx_ctrl.timestamp: local radio clock, microseconds
    uint8_t mac[6];             // transmitter (802.11 addr2)
    uint8_t dmac[6];            // destination (802.11 addr1); ff:ff:ff:ff:ff:ff for broadcast
    int8_t rssi;                // dBm
    int8_t noise_floor;         // dBm
    uint8_t format;             // rx_ctrl.cur_bb_format, see wifi_rx_bb_format_t
    uint8_t rate;               // L-SIG rate field (11b rate for 11b frames)
    uint8_t channel;
    uint8_t first_word_invalid; // first 4 bytes of buf are garbage (hardware limitation)
    uint16_t sig_len;           // MPDU length in bytes
    uint16_t len;               // bytes valid in buf
    uint16_t full_len;          // CSI length reported by the driver (> len when truncated)
    int8_t buf[CSI_MAX_LEN];    // pairs of (imaginary, real), one per sub-carrier
} csi_frame_t;

// True for 802.11ax PPDUs (HE SU, MU, ER SU, TB).
static inline int csi_format_is_he(uint8_t format)
{
    return format >= 4 && format <= 7;
}
