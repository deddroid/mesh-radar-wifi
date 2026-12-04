#pragma once

#include <stdbool.h>
#include <stddef.h>
#include "esp_err.h"

// Settings kept in flash (NVS), written only by commands on the USB port.
//
// - Wi-Fi network: without one the listener stays purely passive (never transmits).
// - Token: a shared secret; network clients must show it before they get data or may
//   update or restart the listener. Without a token the network services stay off.

#define SETTINGS_SSID_MAX 32
#define SETTINGS_PASSWORD_MAX 64
#define SETTINGS_TOKEN_MAX 64

typedef struct {
    // False on a board whose network was never set (not even to "none").
    bool provisioned;
    char ssid[SETTINGS_SSID_MAX + 1];
    char password[SETTINGS_PASSWORD_MAX + 1];
    // Second network, tried when the first cannot be joined; empty = none.
    char backup_ssid[SETTINGS_SSID_MAX + 1];
    char backup_password[SETTINGS_PASSWORD_MAX + 1];
    char token[SETTINGS_TOKEN_MAX + 1];
} settings_t;

// Loads the settings; missing ones are empty strings.
void settings_load(settings_t *out);

// Empty ssid = forget the network. `backup` chooses the second network.
esp_err_t settings_set_wifi(bool backup, const char *ssid, const char *password);
esp_err_t settings_set_token(const char *token);

// Compares in constant time; false when no token is set.
bool settings_token_matches(const settings_t *s, const char *candidate);
