#include "names.h"

#include <stdio.h>
#include <string.h>
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"

#define NAMES_MAX 96

typedef struct {
    uint8_t mac[6];
    char name[NAME_MAX_LEN + 1];
} name_entry_t;

static name_entry_t s_names[NAMES_MAX];
static int s_count;
static SemaphoreHandle_t s_lock;

void names_init(void)
{
    s_lock = xSemaphoreCreateMutex();
}

void names_set(const uint8_t mac[6], const char *name)
{
    xSemaphoreTake(s_lock, portMAX_DELAY);
    name_entry_t *e = NULL;
    for (int i = 0; i < s_count; i++) {
        if (memcmp(s_names[i].mac, mac, 6) == 0) {
            e = &s_names[i];
            break;
        }
    }
    if (!e && s_count < NAMES_MAX) {
        e = &s_names[s_count++];
        memcpy(e->mac, mac, 6);
    }
    if (e) {
        strlcpy(e->name, name, sizeof e->name);
    }
    xSemaphoreGive(s_lock);
}

void names_label(const uint8_t mac[6], char *out, size_t out_len)
{
    static const uint8_t broadcast[6] = {0xff, 0xff, 0xff, 0xff, 0xff, 0xff};
    if (memcmp(mac, broadcast, 6) == 0) {
        strlcpy(out, "all", out_len);
        return;
    }
    xSemaphoreTake(s_lock, portMAX_DELAY);
    for (int i = 0; i < s_count; i++) {
        if (memcmp(s_names[i].mac, mac, 6) == 0) {
            strlcpy(out, s_names[i].name, out_len);
            xSemaphoreGive(s_lock);
            return;
        }
    }
    xSemaphoreGive(s_lock);
    snprintf(out, out_len, "%02x%02x%02x", mac[3], mac[4], mac[5]);
}
