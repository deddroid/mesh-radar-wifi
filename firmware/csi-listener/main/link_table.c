#include "link_table.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

#define LINK_MAX 64
#define MOTION_WINDOW 32
#define LINK_EXPIRE_MS 30000

typedef struct {
    bool used;
    uint8_t mac[6];
    uint8_t dmac[6];
    bool he;
    uint16_t csi_len;
    uint32_t last_seen_ms;
    uint16_t frames_this_second;
    uint16_t fps;
    float rssi;
    float turbulence[MOTION_WINDOW];
    uint8_t turbulence_count;
    uint8_t turbulence_next;
} link_t;

static link_t s_links[LINK_MAX];

// The C6 has no FPU: integer square root keeps the per-sub-carrier work cheap.
static uint32_t isqrt(uint32_t v)
{
    uint32_t root = 0;
    uint32_t bit = 1u << 30;
    while (bit > v) {
        bit >>= 2;
    }
    while (bit) {
        if (v >= root + bit) {
            v -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }
        bit >>= 2;
    }
    return root;
}

float csi_turbulence(const csi_frame_t *f)
{
    int start = f->first_word_invalid ? 4 : 0;
    uint32_t sum = 0;
    uint64_t sum_sq = 0;
    uint32_t n = 0;
    // An 11g frame uses sub-carriers -26..+26 (entries 6..58 of the 64 reported). The
    // driver also fills +-27 and +-28 with leakage in two frames out of three: left in,
    // they move the result at random from frame to frame, which reads as motion.
    bool legacy = f->format == 1 && f->len % 128 == 0;
    for (int i = start; i + 1 < f->len; i += 2) {
        int32_t im = f->buf[i];
        int32_t re = f->buf[i + 1];
        uint32_t power = (uint32_t)(im * im + re * re);
        if (power == 0) {
            continue; // guard, DC or null sub-carrier
        }
        int entry = (i / 2) % 64;
        if (legacy && (entry == 4 || entry == 5 || entry == 59 || entry == 60)) {
            continue;
        }
        // Scale by 16 before the root to keep one more digit of amplitude.
        uint32_t amp = isqrt(power * 256u);
        sum += amp;
        sum_sq += (uint64_t)amp * amp;
        n++;
    }
    if (n < 8 || sum == 0) {
        return 0.0f;
    }
    float mean = (float)sum / n;
    float var = (float)sum_sq / n - mean * mean;
    return var > 0 ? sqrtf(var) / mean : 0.0f;
}

static link_t *find_or_create(const uint8_t mac[6], const uint8_t dmac[6], bool he, uint16_t csi_len,
                              uint32_t now_ms)
{
    link_t *free_slot = NULL;
    link_t *oldest = &s_links[0];
    for (int i = 0; i < LINK_MAX; i++) {
        link_t *l = &s_links[i];
        if (!l->used) {
            if (!free_slot) {
                free_slot = l;
            }
            continue;
        }
        if (l->he == he && l->csi_len == csi_len && memcmp(l->mac, mac, 6) == 0
            && memcmp(l->dmac, dmac, 6) == 0) {
            return l;
        }
        // Ages, not times: the millisecond clock wraps after 49.7 days.
        if (now_ms - l->last_seen_ms > now_ms - oldest->last_seen_ms) {
            oldest = l;
        }
    }
    // Table full: recycle the link heard least recently.
    link_t *l = free_slot ? free_slot : oldest;
    memset(l, 0, sizeof *l);
    l->used = true;
    memcpy(l->mac, mac, 6);
    memcpy(l->dmac, dmac, 6);
    l->he = he;
    l->csi_len = csi_len;
    l->last_seen_ms = now_ms;
    return l;
}

void link_table_add(const csi_frame_t *f, uint32_t now_ms)
{
    link_t *l = find_or_create(f->mac, f->dmac, csi_format_is_he(f->format), f->len, now_ms);
    l->last_seen_ms = now_ms;
    l->frames_this_second++;
    l->rssi = l->turbulence_count == 0 ? f->rssi : 0.9f * l->rssi + 0.1f * f->rssi;

    l->turbulence[l->turbulence_next] = csi_turbulence(f);
    l->turbulence_next = (l->turbulence_next + 1) % MOTION_WINDOW;
    if (l->turbulence_count < MOTION_WINDOW) {
        l->turbulence_count++;
    }
}

void link_table_tick_second(uint32_t now_ms)
{
    for (int i = 0; i < LINK_MAX; i++) {
        link_t *l = &s_links[i];
        if (!l->used) {
            continue;
        }
        l->fps = l->frames_this_second;
        l->frames_this_second = 0;
        if (now_ms - l->last_seen_ms > LINK_EXPIRE_MS) {
            l->used = false;
        }
    }
}

static float motion_of(const link_t *l)
{
    int n = l->turbulence_count;
    if (n < 4) {
        return 0.0f;
    }
    float mean = 0;
    for (int i = 0; i < n; i++) {
        mean += l->turbulence[i];
    }
    mean /= n;
    float var = 0;
    for (int i = 0; i < n; i++) {
        float d = l->turbulence[i] - mean;
        var += d * d;
    }
    return sqrtf(var / n) * 100.0f;
}

static int by_fps_desc(const void *a, const void *b)
{
    const link_summary_t *x = a;
    const link_summary_t *y = b;
    return (int)y->fps - (int)x->fps;
}

int link_table_top(link_summary_t *out, int max)
{
    link_summary_t all[LINK_MAX];
    int n = 0;
    for (int i = 0; i < LINK_MAX; i++) {
        const link_t *l = &s_links[i];
        if (!l->used || l->fps == 0) {
            continue;
        }
        all[n] = (link_summary_t){
            .he = l->he,
            .rssi = (int8_t)lroundf(l->rssi),
            .fps = l->fps,
            .motion = motion_of(l),
        };
        memcpy(all[n].mac, l->mac, 6);
        memcpy(all[n].dmac, l->dmac, 6);
        n++;
    }
    qsort(all, n, sizeof all[0], by_fps_desc);
    if (n > max) {
        n = max;
    }
    memcpy(out, all, n * sizeof all[0]);
    return n;
}

int link_table_count(void)
{
    int n = 0;
    for (int i = 0; i < LINK_MAX; i++) {
        if (s_links[i].used && s_links[i].fps > 0) {
            n++;
        }
    }
    return n;
}
