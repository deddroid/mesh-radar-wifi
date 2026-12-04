#pragma once

#include <stddef.h>
#include <stdint.h>

// Short device names (e.g. "router", "tapo170") sent by the PC with NAME lines.
// The firmware itself knows no names: they come from the router's DHCP leases on the PC.
#define NAME_MAX_LEN 8

void names_init(void);

// Stores or replaces the name of `mac`. Thread-safe.
void names_set(const uint8_t mac[6], const char *name);

// Writes a printable label for `mac` into `out` (at least NAME_MAX_LEN + 1 bytes):
// the stored name, "all" for broadcast, or the last three MAC bytes in hex. Thread-safe.
void names_label(const uint8_t mac[6], char *out, size_t out_len);
