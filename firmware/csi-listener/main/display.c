#include "display.h"

#include <stdio.h>
#include <string.h>
#include "driver/gpio.h"
#include "driver/spi_master.h"
#include "esp_heap_caps.h"
#include "esp_lcd_panel_io.h"
#include "esp_lcd_panel_ops.h"
#include "esp_lcd_panel_st7789.h"
#include "freertos/FreeRTOS.h"
#include "freertos/semphr.h"
#include "font5x7.h"
#include "names.h"

// Waveshare ESP32-C6-LCD-1.47 wiring.
#define PIN_MOSI 6
#define PIN_SCLK 7
#define PIN_CS 14
#define PIN_DC 15
#define PIN_RST 21
#define PIN_BACKLIGHT 22
#define PANEL_OFFSET 34 // the 172-pixel glass sits at column 34 of the 240-wide controller

// Landscape after swap_xy.
#define WIDTH 320
#define HEIGHT 172
#define SCALE 2
#define CHAR_W ((FONT_W + 1) * SCALE)
#define TEXT_H ((FONT_H + 1) * SCALE)
#define BAND_H 16 // rows rendered per SPI transfer
// The glass has rounded corners: keep text and bars away from the edges.
#define MARGIN_X 12
#define MARGIN_TOP 8

// RGB565, byte-swapped because the panel expects the high byte first.
#define RGB565(r, g, b) ((((r) & 0xF8) << 8) | (((g) & 0xFC) << 3) | ((b) >> 3))
#define RGB(r, g, b) ((uint16_t)((RGB565(r, g, b) >> 8) | (RGB565(r, g, b) << 8)))

#define COLOR_BG RGB(0, 0, 0)
#define COLOR_TEXT RGB(255, 255, 255)
#define COLOR_DIM RGB(150, 150, 150)
#define COLOR_ACCENT RGB(80, 160, 255)
#define COLOR_BAR_BG RGB(55, 55, 55)

static esp_lcd_panel_handle_t s_panel;
static SemaphoreHandle_t s_transfer_done;
static uint16_t *s_band; // WIDTH x BAND_H pixels, DMA-capable

// Panel-specific settings from the Waveshare example driver (Vernon_ST7789T.c, Apache-2.0):
// porch, gate and power voltages, VCOM and gamma curves for this glass. Without them the
// controller defaults give washed-out colours and a bluish black. Left out on purpose:
// 0xB0 (RAM control, would switch the pixel byte order) and 0xC0 (LCM control).
static void panel_tune(esp_lcd_panel_io_handle_t io)
{
    esp_lcd_panel_io_tx_param(io, 0xB2, (uint8_t[]){0x0c, 0x0c, 0x00, 0x33, 0x33}, 5);
    esp_lcd_panel_io_tx_param(io, 0xB7, (uint8_t[]){0x75}, 1);
    esp_lcd_panel_io_tx_param(io, 0xBB, (uint8_t[]){0x1A}, 1);
    esp_lcd_panel_io_tx_param(io, 0xC2, (uint8_t[]){0x01, 0xff}, 2);
    esp_lcd_panel_io_tx_param(io, 0xC3, (uint8_t[]){0x13}, 1);
    esp_lcd_panel_io_tx_param(io, 0xC4, (uint8_t[]){0x20}, 1);
    esp_lcd_panel_io_tx_param(io, 0xC6, (uint8_t[]){0x0F}, 1);
    esp_lcd_panel_io_tx_param(io, 0xD0, (uint8_t[]){0xA4, 0xA1}, 2);
    esp_lcd_panel_io_tx_param(io, 0xE0, (uint8_t[]){0xD0, 0x0D, 0x14, 0x0D, 0x0D, 0x09, 0x38,
                                                   0x44, 0x4E, 0x3A, 0x17, 0x18, 0x2F, 0x30}, 14);
    esp_lcd_panel_io_tx_param(io, 0xE1, (uint8_t[]){0xD0, 0x09, 0x0F, 0x08, 0x07, 0x14, 0x37,
                                                   0x44, 0x4D, 0x38, 0x15, 0x16, 0x2C, 0x2E}, 14);
}

static bool on_transfer_done(esp_lcd_panel_io_handle_t io, esp_lcd_panel_io_event_data_t *e, void *ctx)
{
    BaseType_t woken = pdFALSE;
    xSemaphoreGiveFromISR(s_transfer_done, &woken);
    return woken == pdTRUE;
}

esp_err_t display_init(void)
{
    s_transfer_done = xSemaphoreCreateBinary();
    s_band = heap_caps_malloc(WIDTH * BAND_H * sizeof(uint16_t), MALLOC_CAP_DMA);
    if (!s_band) {
        return ESP_ERR_NO_MEM;
    }

    spi_bus_config_t bus = {
        .mosi_io_num = PIN_MOSI,
        .miso_io_num = -1,
        .sclk_io_num = PIN_SCLK,
        .quadwp_io_num = -1,
        .quadhd_io_num = -1,
        .max_transfer_sz = WIDTH * BAND_H * sizeof(uint16_t),
    };
    ESP_ERROR_CHECK(spi_bus_initialize(SPI2_HOST, &bus, SPI_DMA_CH_AUTO));

    esp_lcd_panel_io_handle_t io;
    esp_lcd_panel_io_spi_config_t io_cfg = {
        .cs_gpio_num = PIN_CS,
        .dc_gpio_num = PIN_DC,
        .spi_mode = 0,
        .pclk_hz = 40 * 1000 * 1000,
        .trans_queue_depth = 4,
        .on_color_trans_done = on_transfer_done,
        .lcd_cmd_bits = 8,
        .lcd_param_bits = 8,
    };
    ESP_ERROR_CHECK(esp_lcd_new_panel_io_spi((esp_lcd_spi_bus_handle_t)SPI2_HOST, &io_cfg, &io));

    esp_lcd_panel_dev_config_t panel_cfg = {
        .reset_gpio_num = PIN_RST,
        .rgb_ele_order = LCD_RGB_ELEMENT_ORDER_RGB,
        .bits_per_pixel = 16,
    };
    ESP_ERROR_CHECK(esp_lcd_new_panel_st7789(io, &panel_cfg, &s_panel));
    ESP_ERROR_CHECK(esp_lcd_panel_reset(s_panel));
    ESP_ERROR_CHECK(esp_lcd_panel_init(s_panel));
    panel_tune(io);
    ESP_ERROR_CHECK(esp_lcd_panel_invert_color(s_panel, true));
    ESP_ERROR_CHECK(esp_lcd_panel_swap_xy(s_panel, true));
    ESP_ERROR_CHECK(esp_lcd_panel_mirror(s_panel, false, true));
    ESP_ERROR_CHECK(esp_lcd_panel_set_gap(s_panel, 0, PANEL_OFFSET));
    ESP_ERROR_CHECK(esp_lcd_panel_disp_on_off(s_panel, true));

    gpio_config_t bl = {
        .pin_bit_mask = 1ULL << PIN_BACKLIGHT,
        .mode = GPIO_MODE_OUTPUT,
    };
    ESP_ERROR_CHECK(gpio_config(&bl));
    gpio_set_level(PIN_BACKLIGHT, 1);
    return ESP_OK;
}

// ---- drawing into the current band (rows y0 .. y0+BAND_H-1 of the screen) ----

static int s_band_y0;

static void fill_rect(int x, int y, int w, int h, uint16_t color)
{
    int y_start = y > s_band_y0 ? y : s_band_y0;
    int y_end = y + h < s_band_y0 + BAND_H ? y + h : s_band_y0 + BAND_H;
    int x_start = x > 0 ? x : 0;
    int x_end = x + w < WIDTH ? x + w : WIDTH;
    for (int yy = y_start; yy < y_end; yy++) {
        uint16_t *row = &s_band[(yy - s_band_y0) * WIDTH];
        for (int xx = x_start; xx < x_end; xx++) {
            row[xx] = color;
        }
    }
}

static void draw_text(int x, int y, const char *s, uint16_t color)
{
    for (; *s; s++, x += CHAR_W) {
        char c = *s;
        if (c < FONT_FIRST || c > FONT_LAST) {
            c = '?';
        }
        const uint8_t *glyph = font5x7[c - FONT_FIRST];
        for (int col = 0; col < FONT_W; col++) {
            for (int bit = 0; bit < FONT_H; bit++) {
                if (glyph[col] & (1 << bit)) {
                    fill_rect(x + col * SCALE, y + bit * SCALE, SCALE, SCALE, color);
                }
            }
        }
    }
}

static int text_width(const char *s)
{
    return (int)strlen(s) * CHAR_W - SCALE; // no spacing after the last glyph
}

static uint16_t motion_color(float fraction)
{
    if (fraction < 0.33f) {
        return RGB(60, 200, 110);
    }
    if (fraction < 0.66f) {
        return RGB(250, 200, 40);
    }
    return RGB(250, 70, 60);
}

// Everything on screen, expressed in absolute coordinates; called once per band.
//
//   ch 6                     170 frames/s
//   router -> tapo170                49/s
//   [=========motion bar=========        ]
//   ... up to DISPLAY_TOP_LINKS links
static void draw_screen(const display_model_t *m)
{
    char text[40];
    fill_rect(0, 0, WIDTH, HEIGHT, COLOR_BG);

    snprintf(text, sizeof text, "ch %u", m->channel);
    draw_text(MARGIN_X, MARGIN_TOP, text, COLOR_ACCENT);
    snprintf(text, sizeof text, "%lu frames/s", (unsigned long)m->frames_per_second);
    draw_text(WIDTH - MARGIN_X - text_width(text), MARGIN_TOP, text, COLOR_DIM);

    const int bar_w = WIDTH - 2 * MARGIN_X;
    const int row_h = 34;
    int y = MARGIN_TOP + TEXT_H + 8;
    for (int i = 0; i < m->top_count; i++, y += row_h) {
        const link_summary_t *l = &m->top[i];
        char from[NAME_MAX_LEN + 1];
        char to[NAME_MAX_LEN + 1];
        names_label(l->mac, from, sizeof from);
        names_label(l->dmac, to, sizeof to);
        snprintf(text, sizeof text, "%s" FONT_ARROW "%s", from, to);
        draw_text(MARGIN_X, y, text, COLOR_TEXT);
        snprintf(text, sizeof text, "%u/s", l->fps);
        draw_text(WIDTH - MARGIN_X - text_width(text), y, text, COLOR_DIM);

        float fraction = l->motion / DISPLAY_MOTION_FULL_SCALE;
        if (fraction > 1.0f) {
            fraction = 1.0f;
        }
        int bar_y = y + TEXT_H + 3;
        fill_rect(MARGIN_X, bar_y, bar_w, 9, COLOR_BAR_BG);
        fill_rect(MARGIN_X, bar_y, (int)(bar_w * fraction), 9, motion_color(fraction));
    }
}

// Renders the screen band by band; `draw` paints the whole picture and fill_rect keeps
// only what falls in the current band.
static void render(void (*draw)(const void *), const void *what)
{
    for (s_band_y0 = 0; s_band_y0 < HEIGHT; s_band_y0 += BAND_H) {
        int rows = HEIGHT - s_band_y0 < BAND_H ? HEIGHT - s_band_y0 : BAND_H;
        draw(what);
        esp_lcd_panel_draw_bitmap(s_panel, 0, s_band_y0, WIDTH, s_band_y0 + rows, s_band);
        xSemaphoreTake(s_transfer_done, portMAX_DELAY);
    }
}

static void draw_model(const void *model)
{
    draw_screen(model);
}

void display_show(const display_model_t *m)
{
    render(draw_model, m);
}

typedef struct {
    const char *const *lines;
    int count;
} text_screen_t;

static void draw_lines(const void *what)
{
    const text_screen_t *t = what;
    fill_rect(0, 0, WIDTH, HEIGHT, COLOR_BG);
    for (int i = 0; i < t->count; i++) {
        draw_text(MARGIN_X, MARGIN_TOP + i * (TEXT_H + 10), t->lines[i], i == 0 ? COLOR_ACCENT : COLOR_TEXT);
    }
}

void display_show_text(const char *const lines[], int count)
{
    text_screen_t t = {.lines = lines, .count = count};
    render(draw_lines, &t);
}
