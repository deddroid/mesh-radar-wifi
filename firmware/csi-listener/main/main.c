// csi-listener: passive Wi-Fi CSI listener for the Waveshare ESP32-C6-LCD-1.47.
//
// Data flow:
//   Wi-Fi task --(csi_frame_t queue)--> capture task --> USB serial lines
//   Wi-Fi task --(csi_frame_t queue)--> capture task --> stream buffer --> TCP client (net.c)
//   USB serial / TCP command lines --> commands --> name table (read by the UI task), settings
//                                                    \--> link table --(model)--> UI task --> LCD, LED

#include <stdio.h>
#include "driver/gpio.h"
#include "esp_log.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/task.h"
#include "nvs_flash.h"

#include "csi_capture.h"
#include "display.h"
#include "health.h"
#include "link_table.h"
#include "names.h"
#include "net.h"
#include "serial_in.h"
#include "serial_out.h"
#include "status_led.h"

// Channel listened to until the listener joins a network: after that it follows the
// channel of the access point. Set it to the channel of your 2.4 GHz network.
#define LISTEN_CHANNEL 6
#define FRAME_QUEUE_LEN 48
#define INFO_EVERY_S 10
// The BOOT button; held this many seconds it opens the Wi-Fi set-up access point.
#define SETUP_BUTTON GPIO_NUM_9
#define SETUP_HOLD_S 3

static const char *TAG = "main";

static QueueHandle_t s_frames;
static QueueHandle_t s_model; // length 1, overwritten every second

static uint32_t now_ms(void)
{
    return (uint32_t)(esp_timer_get_time() / 1000);
}

// Joined to a network the radio follows the access point's channel.
static uint8_t current_channel(void)
{
    uint8_t channel = LISTEN_CHANNEL;
    wifi_second_chan_t second;
    esp_wifi_get_channel(&channel, &second);
    return channel;
}

static void publish_second(uint32_t t, uint32_t *last_received)
{
    csi_capture_counters_t c = csi_capture_counters();
    link_table_tick_second(t);
    int links = link_table_count();
    serial_out_stat(t, c, links);

    display_model_t m = {
        .channel = current_channel(),
        .links = links,
        .frames_per_second = c.received - *last_received,
        .dropped = c.dropped,
    };
    health_sample(m.frames_per_second);
    m.top_count = link_table_top(m.top, DISPLAY_TOP_LINKS);
    xQueueOverwrite(s_model, &m);
    *last_received = c.received;
}

static void capture_task(void *arg)
{
    static csi_frame_t frame; // too big for comfort on the stack
    uint32_t seq = 0;
    uint32_t last_received = 0;
    uint32_t next_second = now_ms() + 1000;
    uint32_t seconds = 0;

    serial_out_info(LISTEN_CHANNEL);
    for (;;) {
        if (xQueueReceive(s_frames, &frame, pdMS_TO_TICKS(50)) == pdTRUE) {
            uint32_t t = now_ms();
            serial_out_frame(seq++, &frame);
            link_table_add(&frame, t);
        }
        uint32_t t = now_ms();
        if ((int32_t)(t - next_second) >= 0) {
            next_second += 1000;
            publish_second(t, &last_received);
            if (++seconds % INFO_EVERY_S == 0) {
                serial_out_info(LISTEN_CHANNEL);
            }
        }
    }
}

static void ui_task(void *arg)
{
    display_model_t m;
    int held_s = 0;
    for (;;) {
        xQueueReceive(s_model, &m, portMAX_DELAY); // once a second

        held_s = gpio_get_level(SETUP_BUTTON) == 0 ? held_s + 1 : 0;
        if (held_s == SETUP_HOLD_S) {
            net_setup_start();
        }
        net_setup_t setup;
        if (net_setup(&setup)) {
            // At most 24 characters fit on a line.
            char password[40];
            snprintf(password, sizeof password, "Password: %s", setup.password);
            const char *const lines[] = {
                "WI-FI SET-UP", "Join the network:", setup.ssid, password, "Then open:", "http://192.168.4.1",
            };
            display_show_text(lines, 6);
            status_led_set(0, 0, 24);
            continue;
        }
        display_show(&m);

        // LED: off when nothing is heard, green when quiet, towards red with motion.
        float strongest = 0;
        for (int i = 0; i < m.top_count; i++) {
            if (m.top[i].motion > strongest) {
                strongest = m.top[i].motion;
            }
        }
        float f = strongest / DISPLAY_MOTION_FULL_SCALE;
        if (f > 1) {
            f = 1;
        }
        if (m.frames_per_second == 0) {
            status_led_set(0, 0, 0);
        } else {
            status_led_set((uint8_t)(24 * f), (uint8_t)(24 * (1 - f)), 0);
        }
    }
}

void app_main(void)
{
    esp_err_t err = nvs_flash_init(); // PHY calibration data lives in NVS
    if (err == ESP_ERR_NVS_NO_FREE_PAGES || err == ESP_ERR_NVS_NEW_VERSION_FOUND) {
        ESP_ERROR_CHECK(nvs_flash_erase());
        err = nvs_flash_init();
    }
    ESP_ERROR_CHECK(err);

    serial_out_init();
    health_init();
    names_init();
    serial_in_start();
    esp_log_level_set("wifi", ESP_LOG_WARN);
    ESP_ERROR_CHECK(status_led_init());
    gpio_config_t button = {
        .pin_bit_mask = 1ULL << SETUP_BUTTON,
        .mode = GPIO_MODE_INPUT,
        .pull_up_en = GPIO_PULLUP_ENABLE,
    };
    ESP_ERROR_CHECK(gpio_config(&button));
    ESP_ERROR_CHECK(display_init());

    s_frames = xQueueCreate(FRAME_QUEUE_LEN, sizeof(csi_frame_t));
    s_model = xQueueCreate(1, sizeof(display_model_t));
    if (!s_frames || !s_model) {
        ESP_LOGE(TAG, "out of memory for queues");
        return;
    }

    xTaskCreate(capture_task, "capture", 6144, NULL, 5, NULL); // link_table_top sorts on the stack
    xTaskCreate(ui_task, "ui", 4096, NULL, 2, NULL);
    ESP_ERROR_CHECK(csi_capture_start(s_frames, LISTEN_CHANNEL));
    net_start();
}
