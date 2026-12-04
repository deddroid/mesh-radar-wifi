#include "serial_out.h"

#include <stdio.h>
#include "driver/usb_serial_jtag.h"
#include "driver/usb_serial_jtag_vfs.h"
#include "esp_heap_caps.h"
#include "esp_app_desc.h"
#include "esp_mac.h"
#include "esp_wifi.h"
#include "net.h"

// Never wait for the host: when nobody reads the port the TX buffer stays full,
// and waiting would stall capture. The ring buffer takes a line whole or not at all.
#define WRITE_TIMEOUT_TICKS 0

static uint32_t s_serial_dropped;

void serial_out_init(void)
{
    usb_serial_jtag_driver_config_t cfg = {
        .tx_buffer_size = 16 * 1024,
        // The host sends all the device names in one burst (about 30 bytes each, up
        // to 96): what does not fit is discarded by the driver without a word.
        .rx_buffer_size = 4096,
    };
    ESP_ERROR_CHECK(usb_serial_jtag_driver_install(&cfg));
    // Route the console (ESP_LOG, printf) through the same interrupt-driven driver, so
    // log lines and data lines share one byte stream. Log text goes in a character at a
    // time, so a record from a higher-priority task can land inside a log line: the
    // host drops such a line as malformed.
    usb_serial_jtag_vfs_use_driver();
}

static void write_line(const char *line, int len)
{
    if (usb_serial_jtag_write_bytes(line, len, WRITE_TIMEOUT_TICKS) < len) {
        s_serial_dropped++;
    }
    net_out_line(line, len); // the same record for the network client, if any
}

static int base64_encode(const uint8_t *src, int len, char *dst)
{
    static const char alphabet[] =
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    int o = 0;
    int i = 0;
    for (; i + 2 < len; i += 3) {
        uint32_t v = (src[i] << 16) | (src[i + 1] << 8) | src[i + 2];
        dst[o++] = alphabet[(v >> 18) & 63];
        dst[o++] = alphabet[(v >> 12) & 63];
        dst[o++] = alphabet[(v >> 6) & 63];
        dst[o++] = alphabet[v & 63];
    }
    if (i < len) {
        uint32_t v = src[i] << 16;
        if (i + 1 < len) {
            v |= src[i + 1] << 8;
        }
        dst[o++] = alphabet[(v >> 18) & 63];
        dst[o++] = alphabet[(v >> 12) & 63];
        dst[o++] = i + 1 < len ? alphabet[(v >> 6) & 63] : '=';
        dst[o++] = '=';
    }
    return o;
}

void serial_out_frame(uint32_t seq, const csi_frame_t *f)
{
    static char line[96 + (CSI_MAX_LEN + 2) / 3 * 4];
    int n = snprintf(line, sizeof line,
                     "CSI,%lu,%lu,%02x:%02x:%02x:%02x:%02x:%02x,%02x:%02x:%02x:%02x:%02x:%02x,"
                     "%d,%d,%u,%u,%u,%u,%u,%u,",
                     (unsigned long)seq, (unsigned long)f->timestamp_us,
                     f->mac[0], f->mac[1], f->mac[2], f->mac[3], f->mac[4], f->mac[5],
                     f->dmac[0], f->dmac[1], f->dmac[2], f->dmac[3], f->dmac[4], f->dmac[5],
                     f->rssi, f->noise_floor, f->format, f->rate, f->channel,
                     f->sig_len, f->first_word_invalid, f->full_len);
    n += base64_encode((const uint8_t *)f->buf, f->len, line + n);
    line[n++] = '\n';
    write_line(line, n);
}

void serial_out_stat(uint32_t uptime_ms, csi_capture_counters_t c, int links)
{
    char line[128];
    int n = snprintf(line, sizeof line, "STAT,%lu,%lu,%lu,%lu,%lu,%d,%u\n",
                     (unsigned long)uptime_ms, (unsigned long)c.received,
                     (unsigned long)c.invalid, (unsigned long)c.dropped,
                     (unsigned long)s_serial_dropped, links,
                     (unsigned)heap_caps_get_free_size(MALLOC_CAP_DEFAULT));
    write_line(line, n);
}

void serial_out_info(uint8_t fallback_channel)
{
    // Joined to a network the radio follows the access point's channel.
    uint8_t channel = fallback_channel;
    wifi_second_chan_t second;
    esp_wifi_get_channel(&channel, &second);
    uint8_t mac[6];
    esp_read_mac(mac, ESP_MAC_WIFI_STA);
    char line[160];
    const esp_app_desc_t *app = esp_app_get_description();
    int n = snprintf(line, sizeof line, "INFO,%s,%s,%u,%02x:%02x:%02x:%02x:%02x:%02x\n",
                     app->project_name, app->version, channel,
                     mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
    write_line(line, n);

    net_status_t net;
    net_status(&net);
    if (net.configured) {
        n = snprintf(line, sizeof line, "NET,%s,%s,%d,%d,%lu\n", net.ssid,
                     net.connected ? net.ip : "-", net.rssi, net.client,
                     (unsigned long)net.dropped);
        write_line(line, n);
    }
}
