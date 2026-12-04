#include "commands.h"

#include <stdio.h>
#include <string.h>
#include "esp_log.h"
#include "esp_system.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "names.h"
#include "net.h"
#include "settings.h"

static const char *TAG = "commands";

static void restart_soon(void)
{
    vTaskDelay(pdMS_TO_TICKS(300)); // let the log line out
    esp_restart();
}

static void set_name(char *args)
{
    unsigned m[6];
    int consumed = 0;
    if (sscanf(args, "%2x:%2x:%2x:%2x:%2x:%2x,%n",
               &m[0], &m[1], &m[2], &m[3], &m[4], &m[5], &consumed) != 6 || consumed == 0) {
        return;
    }
    const char *name = args + consumed;
    for (const char *c = name; *c; c++) {
        if (*c < 0x20 || *c > 0x7e) {
            return; // the font has printable ASCII only
        }
    }
    uint8_t mac[6] = {m[0], m[1], m[2], m[3], m[4], m[5]};
    names_set(mac, name);
}

static void set_wifi(bool backup, char *args)
{
    // The password is everything after the first comma, so it may contain commas;
    // a network name with a comma cannot be given this way.
    char *comma = strchr(args, ',');
    const char *password = "";
    if (comma) {
        *comma = '\0';
        password = comma + 1;
    }
    esp_err_t err = settings_set_wifi(backup, args, password);
    if (err != ESP_OK) {
        ESP_LOGE(TAG, "network not saved: %s", esp_err_to_name(err));
        return;
    }
    // Never log the password.
    ESP_LOGI(TAG, "%s, restarting", args[0] ? "network saved" : "network forgotten");
    restart_soon();
}

void commands_handle(char *line, bool from_usb)
{
    if (strncmp(line, "NAME,", 5) == 0) {
        set_name(line + 5);
    } else if (!from_usb) {
        return;
    } else if (strncmp(line, "WIFI,", 5) == 0) {
        set_wifi(false, line + 5);
    } else if (strncmp(line, "WIFI2,", 6) == 0) {
        set_wifi(true, line + 6);
    } else if (strncmp(line, "TOKEN,", 6) == 0) {
        esp_err_t err = settings_set_token(line + 6);
        if (err != ESP_OK) {
            ESP_LOGE(TAG, "token not saved: %s", esp_err_to_name(err));
            return;
        }
        ESP_LOGI(TAG, "token saved, restarting");
        restart_soon();
    } else if (strcmp(line, "REBOOT") == 0) {
        restart_soon();
    } else if (strcmp(line, "SETUP") == 0) {
        net_setup_start();
    }
}
