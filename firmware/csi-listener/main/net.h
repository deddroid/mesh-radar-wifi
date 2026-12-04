#pragma once

#include <stdbool.h>
#include <stdint.h>

// The optional network side of the listener.
//
// Without a saved Wi-Fi network nothing here transmits: the listener stays passive. With
// one, it joins that network (which must be on a 2.4 GHz channel; it then listens on the
// access point's channel) and, if a token is set, offers:
//
//   TCP 9750  the same text records as the USB port. The client first sends
//             "HELLO,<token>\n"; it may then send NAME lines. One client at a time.
//   HTTP 80   GET  /         a small status page (and the set-up form, see below)
//             GET  /status   JSON, no token
//             POST /ota      firmware image in the body, header X-Token
//             POST /reboot   header X-Token
//
// Set-up mode gives the listener its network without a cable. It starts on a board that
// was never given one, when the BOOT button is held 3 s, or with the USB command SETUP,
// and ends with a restart after NET_SETUP_MINUTES. The listener opens its own access
// point "csi-listener-xxxx" with a random WPA2 password (shown on the display and on the
// USB log); a phone joins it and opens http://192.168.4.1:
//
//             GET  /scan     JSON list of the networks in range
//             POST /setup    form fields ssid, password; only from the set-up access point
//
// A firmware written by /ota is confirmed once it has joined the network; if it does not
// within NET_CONFIRM_SECONDS the bootloader goes back to the previous one.

#define NET_STREAM_PORT 9750
#define NET_CONFIRM_SECONDS 120
#define NET_SETUP_MINUTES 10

typedef struct {
    bool configured;        // a network is saved
    bool connected;         // joined and has an address
    bool client;            // a TCP client is receiving the records
    char ssid[33];
    char ip[16];
    int8_t rssi;            // of the access point, dBm; 0 when not connected
    uint32_t dropped;       // records not sent to the client because it was too slow
} net_status_t;

// Creates the network interface. Call after the default event loop exists and before
// esp_wifi_init(). `listen_channel` is where to listen while not joined to a network.
void net_init(uint8_t listen_channel);

// Joins the saved network, if any, and starts the services. Call after esp_wifi_start().
void net_start(void);

// Queues one record for the TCP client; dropped (and counted) if there is no room.
// Call from one task only.
void net_out_line(const char *line, int len);

void net_status(net_status_t *out);

typedef struct {
    char ssid[24];
    char password[12];
} net_setup_t;

// Opens the set-up access point (no effect if already open).
void net_setup_start(void);

// True while set-up mode is on; fills `out` with what to show the user.
bool net_setup(net_setup_t *out);
