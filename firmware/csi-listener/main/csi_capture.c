#include "csi_capture.h"

#include <string.h>
#include "esp_event.h"
#include "esp_log.h"
#include "esp_wifi.h"
#include "csi_frame.h"
#include "net.h"

static const char *TAG = "csi_capture";

static QueueHandle_t s_frames;
static volatile uint32_t s_received;
static volatile uint32_t s_invalid;
static volatile uint32_t s_dropped;

// Runs in the Wi-Fi task: copy and return, nothing else.
static void on_csi(void *ctx, wifi_csi_info_t *info)
{
    (void)ctx;
    const wifi_pkt_rx_ctrl_t *rx = &info->rx_ctrl;
    if (!info->buf || info->len == 0 || !rx->rx_channel_estimate_info_vld) {
        s_invalid++;
        return;
    }

    csi_frame_t f;
    f.timestamp_us = rx->timestamp;
    memcpy(f.mac, info->mac, sizeof f.mac);
    memcpy(f.dmac, info->dmac, sizeof f.dmac);
    f.rssi = rx->rssi;
    f.noise_floor = rx->noise_floor;
    f.format = rx->cur_bb_format;
    f.rate = rx->rate;
    f.channel = rx->channel;
    f.first_word_invalid = info->first_word_invalid;
    f.sig_len = rx->sig_len;
    f.full_len = info->len;
    f.len = info->len > CSI_MAX_LEN ? CSI_MAX_LEN : info->len;
    memcpy(f.buf, info->buf, f.len);

    s_received++;
    if (xQueueSend(s_frames, &f, 0) != pdTRUE) {
        s_dropped++;
    }
}

esp_err_t csi_capture_start(QueueHandle_t frames, uint8_t channel)
{
    s_frames = frames;

    ESP_ERROR_CHECK(esp_event_loop_create_default());
    net_init(channel); // the network interface must exist before the Wi-Fi driver starts
    wifi_init_config_t cfg = WIFI_INIT_CONFIG_DEFAULT();
    ESP_ERROR_CHECK(esp_wifi_init(&cfg));
    ESP_ERROR_CHECK(esp_wifi_set_storage(WIFI_STORAGE_RAM));
    // STA mode is required to start the radio. Without a saved network (see net.h) it is
    // never given an SSID, so it neither scans nor associates.
    ESP_ERROR_CHECK(esp_wifi_set_mode(WIFI_MODE_STA));
    ESP_ERROR_CHECK(esp_wifi_start());
    ESP_ERROR_CHECK(esp_wifi_set_ps(WIFI_PS_NONE));

    wifi_bandwidths_t bw = { .ghz_2g = WIFI_BW20 };
    ESP_ERROR_CHECK(esp_wifi_set_bandwidths(WIFI_IF_STA, &bw));

    wifi_promiscuous_filter_t filter = {
        .filter_mask = WIFI_PROMIS_FILTER_MASK_MGMT | WIFI_PROMIS_FILTER_MASK_DATA,
    };
    ESP_ERROR_CHECK(esp_wifi_set_promiscuous_filter(&filter));
    ESP_ERROR_CHECK(esp_wifi_set_promiscuous(true));
    ESP_ERROR_CHECK(esp_wifi_set_channel(channel, WIFI_SECOND_CHAN_NONE));

    // ESP32-C6 (Wi-Fi MAC v2) layout of wifi_csi_config_t.
    wifi_csi_config_t csi = {
        .enable = true,
        .acquire_csi_legacy = true,     // 11g frames (L-LTF)
        .acquire_csi_ht20 = true,       // 11n frames: most IoT devices
        .acquire_csi_ht40 = false,      // the home network is HT20/HE20 only
        .acquire_csi_su = true,         // 11ax SU: router and phones
        .acquire_csi_mu = false,        // MU: HE-LTF layout depends on RU, skip for now
        .acquire_csi_dcm = true,
        .acquire_csi_beamformed = true,
        .acquire_csi_he_stbc = 2,       // sample evenly between HE-LTF1 and HE-LTF2
        .val_scale_cfg = 0,
        .dump_ack_en = false,
    };
    ESP_ERROR_CHECK(esp_wifi_set_csi_config(&csi));
    ESP_ERROR_CHECK(esp_wifi_set_csi_rx_cb(on_csi, NULL));
    ESP_ERROR_CHECK(esp_wifi_set_csi(true));

    ESP_LOGI(TAG, "listening on channel %u (HT20, promiscuous)", channel);
    return ESP_OK;
}

csi_capture_counters_t csi_capture_counters(void)
{
    return (csi_capture_counters_t){
        .received = s_received,
        .invalid = s_invalid,
        .dropped = s_dropped,
    };
}
