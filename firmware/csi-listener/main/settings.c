#include "settings.h"

#include <string.h>
#include "nvs.h"

#define NAMESPACE "listener"

static void load(nvs_handle_t h, const char *key, char *out, size_t size)
{
    size_t len = size;
    if (nvs_get_str(h, key, out, &len) != ESP_OK) {
        out[0] = '\0';
    }
}

void settings_load(settings_t *out)
{
    memset(out, 0, sizeof *out);
    nvs_handle_t h;
    if (nvs_open(NAMESPACE, NVS_READONLY, &h) != ESP_OK) {
        return; // nothing saved yet
    }
    size_t len = 0;
    out->provisioned = nvs_get_str(h, "ssid", NULL, &len) == ESP_OK;
    load(h, "ssid", out->ssid, sizeof out->ssid);
    load(h, "password", out->password, sizeof out->password);
    load(h, "ssid2", out->backup_ssid, sizeof out->backup_ssid);
    load(h, "password2", out->backup_password, sizeof out->backup_password);
    load(h, "token", out->token, sizeof out->token);
    nvs_close(h);
}

static esp_err_t store(const char *key1, const char *value1, const char *key2, const char *value2)
{
    nvs_handle_t h;
    esp_err_t err = nvs_open(NAMESPACE, NVS_READWRITE, &h);
    if (err != ESP_OK) {
        return err;
    }
    err = nvs_set_str(h, key1, value1);
    if (err == ESP_OK && key2) {
        err = nvs_set_str(h, key2, value2);
    }
    if (err == ESP_OK) {
        err = nvs_commit(h);
    }
    nvs_close(h);
    return err;
}

esp_err_t settings_set_wifi(bool backup, const char *ssid, const char *password)
{
    if (strlen(ssid) > SETTINGS_SSID_MAX || strlen(password) > SETTINGS_PASSWORD_MAX - 1) {
        return ESP_ERR_INVALID_SIZE; // WPA passphrases are at most 63 characters
    }
    return backup ? store("ssid2", ssid, "password2", password)
                  : store("ssid", ssid, "password", password);
}

esp_err_t settings_set_token(const char *token)
{
    if (strlen(token) > SETTINGS_TOKEN_MAX) {
        return ESP_ERR_INVALID_SIZE;
    }
    return store("token", token, NULL, NULL);
}

bool settings_token_matches(const settings_t *s, const char *candidate)
{
    size_t len = strlen(s->token);
    if (len == 0 || strlen(candidate) != len) {
        return false;
    }
    unsigned char diff = 0;
    for (size_t i = 0; i < len; i++) {
        diff |= (unsigned char)(s->token[i] ^ candidate[i]);
    }
    return diff == 0;
}
