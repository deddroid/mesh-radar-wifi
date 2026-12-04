#pragma once

#include <stdint.h>
#include "csi_frame.h"
#include "csi_capture.h"

// Text protocol on the USB-Serial/JTAG port and, for a network client, on TCP (net.h):
// one record per line.
// See docs/PROTOCOL.md in the project root.

void serial_out_init(void);

// CSI,<seq>,<ts_us>,<mac>,<dmac>,<rssi>,<noise>,<format>,<rate>,<channel>,<sig_len>,<fwi>,<len>,<base64>
void serial_out_frame(uint32_t seq, const csi_frame_t *f);

// STAT,<uptime_ms>,<received>,<invalid>,<dropped>,<serial_dropped>,<links>,<free_heap>
void serial_out_stat(uint32_t uptime_ms, csi_capture_counters_t c, int links);

// INFO,<firmware>,<version>,<channel>,<listener_mac>
// and, when a network is saved: NET,<ssid>,<ip or ->,<ap_rssi>,<client 0|1>,<net_dropped>
void serial_out_info(uint8_t fallback_channel);
