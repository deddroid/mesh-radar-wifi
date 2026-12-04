#include "serial_in.h"

#include <stdbool.h>
#include "driver/usb_serial_jtag.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "commands.h"

// "WIFI," + 32-character name + "," + 63-character password.
#define CMD_LINE_MAX 128

static void serial_in_task(void *arg)
{
    char line[CMD_LINE_MAX];
    int len = 0;
    bool discard = false; // current line is too long: skip it up to the next newline
    uint8_t buf[64];
    for (;;) {
        int n = usb_serial_jtag_read_bytes(buf, sizeof buf, portMAX_DELAY);
        for (int i = 0; i < n; i++) {
            char c = (char)buf[i];
            if (c == '\n' || c == '\r') {
                if (!discard && len > 0) {
                    line[len] = '\0';
                    commands_handle(line, true);
                }
                len = 0;
                discard = false;
            } else if (discard) {
                continue;
            } else if (len < CMD_LINE_MAX - 1) {
                line[len++] = c;
            } else {
                discard = true;
            }
        }
    }
}

void serial_in_start(void)
{
    xTaskCreate(serial_in_task, "serial_in", 4096, NULL, 3, NULL);
}
