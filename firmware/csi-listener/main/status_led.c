#include "status_led.h"

#include "driver/rmt_tx.h"

#define PIN_LED 8
#define RMT_HZ (10 * 1000 * 1000) // 0.1 us per tick

static rmt_channel_handle_t s_channel;
static rmt_encoder_handle_t s_encoder;

esp_err_t status_led_init(void)
{
    rmt_tx_channel_config_t ch = {
        .gpio_num = PIN_LED,
        .clk_src = RMT_CLK_SRC_DEFAULT,
        .resolution_hz = RMT_HZ,
        .mem_block_symbols = 48,
        .trans_queue_depth = 2,
    };
    ESP_ERROR_CHECK(rmt_new_tx_channel(&ch, &s_channel));

    // WS2812 bit timing: 0 = 0.3 us high + 0.9 us low, 1 = 0.9 us high + 0.3 us low.
    rmt_bytes_encoder_config_t enc = {
        .bit0 = { .level0 = 1, .duration0 = 3, .level1 = 0, .duration1 = 9 },
        .bit1 = { .level0 = 1, .duration0 = 9, .level1 = 0, .duration1 = 3 },
        .flags.msb_first = 1,
    };
    ESP_ERROR_CHECK(rmt_new_bytes_encoder(&enc, &s_encoder));
    ESP_ERROR_CHECK(rmt_enable(s_channel));
    status_led_set(0, 0, 0);
    return ESP_OK;
}

void status_led_set(uint8_t r, uint8_t g, uint8_t b)
{
    static uint8_t grb[3];
    // The previous frame may still be on the wire; the buffer must not change under it.
    rmt_tx_wait_all_done(s_channel, 10);
    grb[0] = g;
    grb[1] = r;
    grb[2] = b;
    rmt_transmit_config_t tx = { .loop_count = 0 };
    rmt_transmit(s_channel, s_encoder, grb, sizeof grb, &tx);
}
