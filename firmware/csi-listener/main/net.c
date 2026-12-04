#include "net.h"

#include <errno.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include "esp_app_desc.h"
#include "esp_event.h"
#include "esp_http_server.h"
#include "esp_log.h"
#include "esp_netif.h"
#include "esp_ota_ops.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/stream_buffer.h"
#include "freertos/task.h"
#include "lwip/sockets.h"
#include "esp_mac.h"
#include "esp_random.h"
#include "commands.h"
#include "health.h"
#include "page.h"
#include "settings.h"

static const char *TAG = "net";

// Room for about a quarter of a second of records at full rate; a client slower than
// that loses records instead of slowing the capture down.
#define STREAM_BUFFER_BYTES (32 * 1024)
#define RECONNECT_AFTER_US (10 * 1000 * 1000)
#define HELLO_TIMEOUT_S 5
#define SEND_TIMEOUT_S 3
#define CLIENT_LINE_MAX 64
// The stream task is woken when this much is waiting (or after 50 ms): about one TCP
// segment per send, instead of one send per record.
#define STREAM_SEND_BYTES 1024
// An update whose sender stays silent this many receive timeouts in a row (5 s each) is
// given up: the HTTP server has one task, and it must not wait for ever.
#define OTA_MAX_TIMEOUTS 6
// Failed attempts on one network before trying the other one.
#define ATTEMPTS_PER_NETWORK 3

static settings_t s_settings;
static uint8_t s_listen_channel;
static esp_netif_t *s_netif;
static StreamBufferHandle_t s_stream;
static esp_timer_handle_t s_reconnect_timer;
static esp_timer_handle_t s_confirm_timer;
static esp_timer_handle_t s_restart_timer;
static esp_timer_handle_t s_setup_timer;
static httpd_handle_t s_http;
static volatile bool s_setup;
static bool s_use_backup;
static int s_failures;
static net_setup_t s_setup_info;
static volatile bool s_connected;
static volatile bool s_client;
static volatile bool s_pending_verify;
static volatile uint32_t s_dropped;
static char s_ip[16];

/* ---------- Joining the network ---------- */

static const char *current_ssid(void)
{
    return s_use_backup ? s_settings.backup_ssid : s_settings.ssid;
}

// Points the radio at the network to try next.
static void apply_network(void)
{
    wifi_config_t config = {0};
    // The radio's field holds up to 32 characters with no terminator; ours has one.
    memcpy(config.sta.ssid, current_ssid(), strnlen(current_ssid(), sizeof config.sta.ssid));
    strlcpy((char *)config.sta.password,
            s_use_backup ? s_settings.backup_password : s_settings.password,
            sizeof config.sta.password);
    config.sta.channel = s_listen_channel; // look here first: the search is shorter
    esp_wifi_set_config(WIFI_IF_STA, &config);
}

static void reconnect(void *arg)
{
    if (!s_setup) { // set-up mode needs the radio free to search for networks
        esp_wifi_connect();
    }
}

static void on_wifi_event(void *arg, esp_event_base_t base, int32_t id, void *data)
{
    if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) {
        s_connected = false;
        s_ip[0] = '\0';
        // A failed search may leave the radio on another channel: keep listening where
        // the home network is, and try again later (searching interrupts the listening).
        esp_wifi_set_channel(s_listen_channel, WIFI_SECOND_CHAN_NONE);
        if (++s_failures % ATTEMPTS_PER_NETWORK == 0 && s_settings.backup_ssid[0] != '\0') {
            s_use_backup = !s_use_backup;
            apply_network();
            ESP_LOGW(TAG, "trying %s instead", current_ssid());
        }
        esp_timer_start_once(s_reconnect_timer, RECONNECT_AFTER_US);
    } else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
        const ip_event_got_ip_t *event = data;
        snprintf(s_ip, sizeof s_ip, IPSTR, IP2STR(&event->ip_info.ip));
        s_connected = true;
        s_failures = 0;
        ESP_LOGI(TAG, "joined %s as %s", current_ssid(), s_ip);
        if (s_pending_verify) {
            s_pending_verify = false;
            esp_ota_mark_app_valid_cancel_rollback();
            ESP_LOGI(TAG, "new firmware confirmed");
        }
    }
}

static void give_up_on_new_firmware(void *arg)
{
    if (s_pending_verify) {
        ESP_LOGE(TAG, "new firmware did not join the network: going back");
        esp_ota_mark_app_invalid_rollback_and_reboot();
    }
}

static void restart(void *arg)
{
    esp_restart();
}

// The set-up time is over. A board with a network restarts to join it again. One that
// was never given a network closes the access point and goes on listening: restarting
// would open it again, every time, for ever.
static void end_setup(void *arg)
{
    if (s_settings.ssid[0] != '\0') {
        esp_restart();
    }
    esp_wifi_set_mode(WIFI_MODE_STA);
    s_setup = false;
    ESP_LOGI(TAG, "set-up time over: access point closed, listening only");
}

/* ---------- TCP: the records ---------- */

void net_out_line(const char *line, int len)
{
    if (!s_client) {
        return;
    }
    if (xStreamBufferSpacesAvailable(s_stream) < (size_t)len) {
        s_dropped++;
        return;
    }
    xStreamBufferSend(s_stream, line, len, 0);
}

static bool send_all(int sock, const char *data, size_t len)
{
    while (len > 0) {
        int n = send(sock, data, len, 0);
        if (n <= 0) {
            return false;
        }
        data += n;
        len -= n;
    }
    return true;
}

// Reads "HELLO,<token>\n" and checks the token.
static bool greeted(int sock)
{
    char line[8 + SETTINGS_TOKEN_MAX];
    size_t len = 0;
    // One deadline for the whole line: this is the only stream task, and a client that
    // sends a byte now and then must not hold it.
    TickType_t start = xTaskGetTickCount();
    while (len < sizeof line - 1) {
        if (xTaskGetTickCount() - start > pdMS_TO_TICKS(HELLO_TIMEOUT_S * 1000)) {
            return false;
        }
        int n = recv(sock, line + len, 1, 0);
        if (n <= 0) {
            return false; // closed or HELLO_TIMEOUT_S passed
        }
        if (line[len] == '\n') {
            break;
        }
        if (line[len] != '\r') {
            len++;
        }
    }
    line[len] = '\0';
    return strncmp(line, "HELLO,", 6) == 0 && settings_token_matches(&s_settings, line + 6);
}

static void serve(int sock)
{
    static char chunk[2048];
    char line[CLIENT_LINE_MAX];
    int line_len = 0;
    bool too_long = false; // an over-long line is dropped whole, as on USB
    for (;;) {
        size_t n = xStreamBufferReceive(s_stream, chunk, sizeof chunk, pdMS_TO_TICKS(50));
        if (n > 0 && !send_all(sock, chunk, n)) {
            return;
        }
        char in[64];
        int r = recv(sock, in, sizeof in, MSG_DONTWAIT);
        if (r == 0 || (r < 0 && errno != EAGAIN && errno != EWOULDBLOCK)) {
            return;
        }
        for (int i = 0; i < r; i++) {
            if (in[i] == '\n' || in[i] == '\r') {
                line[line_len] = '\0';
                if (line_len > 0 && !too_long) {
                    commands_handle(line, false);
                }
                line_len = 0;
                too_long = false;
            } else if (line_len < CLIENT_LINE_MAX - 1) {
                line[line_len++] = in[i];
            } else {
                too_long = true;
            }
        }
    }
}

static void stream_task(void *arg)
{
    int server = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    struct sockaddr_in addr = {
        .sin_family = AF_INET,
        .sin_port = htons(NET_STREAM_PORT),
        .sin_addr.s_addr = htonl(INADDR_ANY),
    };
    int yes = 1;
    setsockopt(server, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
    if (server < 0 || bind(server, (struct sockaddr *)&addr, sizeof addr) != 0 || listen(server, 1) != 0) {
        ESP_LOGE(TAG, "cannot listen on port %d", NET_STREAM_PORT);
        vTaskDelete(NULL);
    }
    for (;;) {
        int sock = accept(server, NULL, NULL);
        if (sock < 0) {
            vTaskDelay(pdMS_TO_TICKS(500));
            continue;
        }
        struct timeval hello = {.tv_sec = HELLO_TIMEOUT_S};
        setsockopt(sock, SOL_SOCKET, SO_RCVTIMEO, &hello, sizeof hello);
        if (greeted(sock)) {
            struct timeval patience = {.tv_sec = SEND_TIMEOUT_S};
            setsockopt(sock, SOL_SOCKET, SO_SNDTIMEO, &patience, sizeof patience);
            static char stale[256];
            while (xStreamBufferReceive(s_stream, stale, sizeof stale, 0) > 0) {
                // records left over from the previous client
            }
            s_client = true;
            ESP_LOGI(TAG, "client connected");
            serve(sock);
            s_client = false;
            ESP_LOGI(TAG, "client gone");
        }
        close(sock);
    }
}

/* ---------- HTTP: status, update, restart ---------- */

static bool authorised(httpd_req_t *req)
{
    char token[SETTINGS_TOKEN_MAX + 1];
    if (httpd_req_get_hdr_value_str(req, "X-Token", token, sizeof token) != ESP_OK
        || !settings_token_matches(&s_settings, token)) {
        httpd_resp_send_err(req, HTTPD_401_UNAUTHORIZED, "token missing or wrong");
        return false;
    }
    return true;
}

// Copies `in` with quotes and backslashes escaped and control characters dropped.
static void json_escape(const char *in, char *out, size_t size)
{
    size_t o = 0;
    for (; *in && o + 2 < size; in++) {
        if (*in == '"' || *in == '\\') {
            out[o++] = '\\';
        }
        if ((unsigned char)*in >= 0x20) {
            out[o++] = *in;
        }
    }
    out[o] = '\0';
}

static esp_err_t page_get(httpd_req_t *req)
{
    httpd_resp_set_type(req, "text/html; charset=utf-8");
    return httpd_resp_send(req, PAGE_HTML, sizeof PAGE_HTML - 1);
}

static esp_err_t status_get(httpd_req_t *req)
{
    net_status_t s;
    net_status(&s);
    uint8_t channel = 0;
    wifi_second_chan_t second;
    esp_wifi_get_channel(&channel, &second);
    char ssid[2 * sizeof s.ssid];
    char backup[2 * sizeof s_settings.backup_ssid];
    json_escape(s.ssid, ssid, sizeof ssid);
    json_escape(s_settings.backup_ssid, backup, sizeof backup);
    health_t h;
    health_get(&h);
    char temperature[16] = "null";
    if (!isnan(h.temperature_c)) {
        snprintf(temperature, sizeof temperature, "%.1f", h.temperature_c);
    }
    uint8_t mac[6];
    esp_read_mac(mac, ESP_MAC_WIFI_STA);
    const esp_app_desc_t *app = esp_app_get_description();
    static char body[1200];
    snprintf(body, sizeof body,
             "{\"firmware\":\"%s\",\"version\":\"%s\",\"uptime_s\":%lld,\"channel\":%u,"
             "\"ssid\":\"%s\",\"backup\":\"%s\",\"ip\":\"%s\",\"rssi\":%d,\"client\":%s,"
             "\"dropped\":%lu,\"slot\":\"%s\",\"setup\":%s,\"temperature_c\":%s,\"cpu_percent\":%u,"
             "\"frames_per_second\":%lu,\"free_heap\":%lu,\"heap_min\":%lu,\"heap_total\":%lu,"
             "\"heap_largest\":%lu,\"reset_reason\":\"%s\",\"chip\":\"%s\",\"cores\":%u,\"cpu_mhz\":%u,"
             "\"flash_bytes\":%lu,\"app_bytes\":%lu,\"slot_bytes\":%lu,\"built\":\"%s %s\",\"idf\":\"%s\","
             "\"mac\":\"%02x:%02x:%02x:%02x:%02x:%02x\"}",
             app->project_name, app->version, esp_timer_get_time() / 1000000, channel, ssid, backup,
             s.ip, s.rssi, s.client ? "true" : "false", (unsigned long)s.dropped,
             esp_ota_get_running_partition()->label, s_setup ? "true" : "false", temperature,
             h.cpu_percent, (unsigned long)h.frames_per_second, (unsigned long)h.heap_free,
             (unsigned long)h.heap_min, (unsigned long)h.heap_total, (unsigned long)h.heap_largest,
             h.reset_reason, h.chip, h.cores, h.cpu_mhz, (unsigned long)h.flash_bytes,
             (unsigned long)h.app_bytes, (unsigned long)h.slot_bytes, app->date, app->time, app->idf_ver,
             mac[0], mac[1], mac[2], mac[3], mac[4], mac[5]);
    httpd_resp_set_type(req, "application/json");
    return httpd_resp_sendstr(req, body);
}

static esp_err_t reboot_post(httpd_req_t *req)
{
    if (!authorised(req)) {
        return ESP_FAIL;
    }
    httpd_resp_sendstr(req, "restarting\n");
    esp_timer_start_once(s_restart_timer, 500 * 1000);
    return ESP_OK;
}

// Writes the request body into the firmware slot that is not running.
static esp_err_t ota_post(httpd_req_t *req)
{
    if (!authorised(req)) {
        return ESP_FAIL;
    }
    const esp_partition_t *slot = esp_ota_get_next_update_partition(NULL);
    if (slot && (req->content_len == 0 || req->content_len > slot->size)) {
        httpd_resp_send_err(req, HTTPD_400_BAD_REQUEST, "empty, or larger than the firmware slot");
        return ESP_FAIL;
    }
    esp_ota_handle_t ota;
    // With the size known only the sectors the image needs are erased, not the whole
    // slot: capture is disturbed for a third of the time.
    esp_err_t err = slot ? esp_ota_begin(slot, req->content_len, &ota) : ESP_ERR_NOT_FOUND;
    if (err != ESP_OK) {
        httpd_resp_send_err(req, HTTPD_500_INTERNAL_SERVER_ERROR, esp_err_to_name(err));
        return ESP_FAIL;
    }
    static char buf[4096];
    size_t remaining = req->content_len;
    int timeouts = 0;
    while (remaining > 0 && err == ESP_OK) {
        int n = httpd_req_recv(req, buf, remaining < sizeof buf ? remaining : sizeof buf);
        if (n == HTTPD_SOCK_ERR_TIMEOUT) {
            if (++timeouts >= OTA_MAX_TIMEOUTS) {
                err = ESP_ERR_TIMEOUT; // the sender vanished without closing
                break;
            }
            continue;
        }
        timeouts = 0;
        if (n <= 0) {
            err = ESP_FAIL; // the sender went away
            break;
        }
        err = esp_ota_write(ota, buf, n);
        remaining -= n;
    }
    if (err != ESP_OK) {
        esp_ota_abort(ota);
    } else {
        err = esp_ota_end(ota); // checks that the image is a valid firmware
    }
    if (err == ESP_OK) {
        err = esp_ota_set_boot_partition(slot);
    }
    if (err != ESP_OK) {
        ESP_LOGE(TAG, "update refused: %s", esp_err_to_name(err));
        httpd_resp_send_err(req, HTTPD_400_BAD_REQUEST, esp_err_to_name(err));
        return ESP_FAIL;
    }
    ESP_LOGI(TAG, "update written to %s, restarting", slot->label);
    httpd_resp_sendstr(req, "updated, restarting\n");
    esp_timer_start_once(s_restart_timer, 500 * 1000);
    return ESP_OK;
}

/* ---------- Set-up mode: the listener's own access point ---------- */

#define SCAN_MAX 16

// GET /scan: the networks in range, strongest first, each name once.
static esp_err_t scan_get(httpd_req_t *req)
{
    static wifi_ap_record_t found[SCAN_MAX];
    uint16_t count = 0;
    if (s_setup && esp_wifi_scan_start(NULL, true) == ESP_OK) {
        count = SCAN_MAX;
        if (esp_wifi_scan_get_ap_records(&count, found) != ESP_OK) {
            count = 0;
        }
    }
    static char body[SCAN_MAX * 100 + 4];
    size_t len = 0;
    body[len++] = '[';
    for (int i = 0; i < count; i++) {
        bool seen = found[i].ssid[0] == '\0';
        for (int j = 0; j < i && !seen; j++) {
            seen = strcmp((const char *)found[i].ssid, (const char *)found[j].ssid) == 0;
        }
        if (seen) {
            continue;
        }
        char ssid[70];
        json_escape((const char *)found[i].ssid, ssid, sizeof ssid);
        len += snprintf(body + len, sizeof body - len, "%s{\"ssid\":\"%s\",\"rssi\":%d}",
                        len > 1 ? "," : "", ssid, found[i].rssi);
    }
    body[len++] = ']';
    httpd_resp_set_type(req, "application/json");
    return httpd_resp_send(req, body, len);
}

// Decodes one application/x-www-form-urlencoded value in place.
static void url_decode(char *s)
{
    char *out = s;
    for (; *s; s++) {
        unsigned value;
        if (*s == '+') {
            *out++ = ' ';
        } else if (*s == '%' && sscanf(s + 1, "%2x", &value) == 1 && s[1] && s[2]) {
            *out++ = (char)value;
            s += 2;
        } else {
            *out++ = *s;
        }
    }
    *out = '\0';
}

// True for a client joined to the set-up access point (192.168.4.x): only someone who
// read the password on the display can be there.
static bool from_setup_ap(httpd_req_t *req)
{
    struct sockaddr_storage peer;
    socklen_t len = sizeof peer;
    if (getpeername(httpd_req_to_sockfd(req), (struct sockaddr *)&peer, &len) != 0) {
        return false;
    }
    const uint8_t *ip;
    if (peer.ss_family == AF_INET) {
        ip = (const uint8_t *)&((struct sockaddr_in *)&peer)->sin_addr;
    } else {
        ip = (const uint8_t *)&((struct sockaddr_in6 *)&peer)->sin6_addr + 12; // IPv4-mapped
    }
    return ip[0] == 192 && ip[1] == 168 && ip[2] == 4;
}

// POST /setup: saves a network (form fields ssid, password, and slot=backup for the second
// one) and restarts. Allowed to a client of the set-up access point, or with the token.
static esp_err_t setup_post(httpd_req_t *req)
{
    char token[SETTINGS_TOKEN_MAX + 1] = "";
    httpd_req_get_hdr_value_str(req, "X-Token", token, sizeof token);
    if (!(s_setup && from_setup_ap(req)) && !settings_token_matches(&s_settings, token)) {
        httpd_resp_send_err(req, HTTPD_403_FORBIDDEN, "only from the set-up access point or with the token");
        return ESP_FAIL;
    }
    // "ssid=" + 32 characters and "password=" + 63, every one possibly as %XX.
    char body[340];
    if (req->content_len >= sizeof body) {
        httpd_resp_send_err(req, HTTPD_400_BAD_REQUEST, "too long");
        return ESP_FAIL;
    }
    int n = httpd_req_recv(req, body, req->content_len);
    if (n <= 0) {
        return ESP_FAIL;
    }
    body[n] = '\0';
    char ssid[3 * SETTINGS_SSID_MAX + 1] = "";
    char password[3 * SETTINGS_PASSWORD_MAX + 1] = "";
    httpd_query_key_value(body, "ssid", ssid, sizeof ssid);
    char slot[8] = "";
    httpd_query_key_value(body, "password", password, sizeof password);
    httpd_query_key_value(body, "slot", slot, sizeof slot);
    url_decode(ssid);
    url_decode(password);
    bool backup = strcmp(slot, "backup") == 0;
    // The main network needs a name; an empty name removes the backup one.
    if ((ssid[0] == '\0' && !backup) || settings_set_wifi(backup, ssid, password) != ESP_OK) {
        httpd_resp_send_err(req, HTTPD_400_BAD_REQUEST, "network name or password not valid");
        return ESP_FAIL;
    }
    ESP_LOGI(TAG, "network saved from the set-up page, restarting");
    httpd_resp_set_type(req, "text/html; charset=utf-8");
    httpd_resp_sendstr(req, "<meta name=viewport content='width=device-width'>"
                            "<body style='font:16px system-ui;padding:24px'>Saved. The listener is "
                            "restarting and will join the network.<br>Salvato. L'ascoltatore si "
                            "riavvia e si collega alla rete.");
    esp_timer_start_once(s_restart_timer, 1500 * 1000);
    return ESP_OK;
}

// Starts the HTTP server once; later calls do nothing.
static void start_http(void)
{
    if (s_http) {
        return;
    }
    httpd_config_t config = HTTPD_DEFAULT_CONFIG();
    config.stack_size = 8192;
    // lwIP has 10 sockets and the record stream needs two of them: the default 7 HTTP
    // clients (plus the server's own 3) could leave it without. Idle ones are closed.
    config.max_open_sockets = 4;
    config.lru_purge_enable = true;
    if (httpd_start(&s_http, &config) != ESP_OK) {
        s_http = NULL;
        ESP_LOGE(TAG, "cannot start the HTTP server");
        return;
    }
    static const httpd_uri_t routes[] = {
        {.uri = "/", .method = HTTP_GET, .handler = page_get},
        {.uri = "/status", .method = HTTP_GET, .handler = status_get},
        {.uri = "/scan", .method = HTTP_GET, .handler = scan_get},
        {.uri = "/setup", .method = HTTP_POST, .handler = setup_post},
        {.uri = "/reboot", .method = HTTP_POST, .handler = reboot_post},
        {.uri = "/ota", .method = HTTP_POST, .handler = ota_post},
    };
    for (size_t i = 0; i < sizeof routes / sizeof routes[0]; i++) {
        httpd_register_uri_handler(s_http, &routes[i]);
    }
}

void net_setup_start(void)
{
    if (s_setup) {
        return;
    }
    // No look-alike characters: the password is read off a small display and typed.
    static const char alphabet[] = "abcdefghjkmnpqrstuvwxyz23456789";
    for (int i = 0; i < 8; i++) {
        s_setup_info.password[i] = alphabet[esp_random() % (sizeof alphabet - 1)];
    }
    s_setup_info.password[8] = '\0';
    uint8_t mac[6];
    esp_read_mac(mac, ESP_MAC_WIFI_STA);
    snprintf(s_setup_info.ssid, sizeof s_setup_info.ssid, "csi-listener-%02x%02x", mac[4], mac[5]);

    // The access point must share the channel the radio is on.
    uint8_t channel = s_listen_channel;
    wifi_second_chan_t second;
    esp_wifi_get_channel(&channel, &second);
    wifi_config_t ap = {
        .ap = {
            .channel = channel,
            .max_connection = 2,
            .authmode = WIFI_AUTH_WPA2_PSK,
        },
    };
    strlcpy((char *)ap.ap.ssid, s_setup_info.ssid, sizeof ap.ap.ssid);
    strlcpy((char *)ap.ap.password, s_setup_info.password, sizeof ap.ap.password);
    if (esp_wifi_set_mode(WIFI_MODE_APSTA) != ESP_OK || esp_wifi_set_config(WIFI_IF_AP, &ap) != ESP_OK) {
        ESP_LOGE(TAG, "cannot open the set-up access point");
        esp_wifi_set_mode(WIFI_MODE_STA);
        return;
    }
    s_setup = true;
    start_http();
    esp_timer_start_once(s_setup_timer, (uint64_t)NET_SETUP_MINUTES * 60 * 1000 * 1000);
    // The password of this temporary network is meant to be read by whoever is at the board.
    ESP_LOGI(TAG, "set-up: join \"%s\" (password %s), open http://192.168.4.1",
             s_setup_info.ssid, s_setup_info.password);
}

bool net_setup(net_setup_t *out)
{
    if (s_setup) {
        *out = s_setup_info;
    }
    return s_setup;
}

/* ---------- Set-up ---------- */

static esp_timer_handle_t one_shot(esp_timer_cb_t callback, const char *name)
{
    esp_timer_handle_t timer;
    esp_timer_create_args_t args = {.callback = callback, .name = name};
    ESP_ERROR_CHECK(esp_timer_create(&args, &timer));
    return timer;
}

void net_init(uint8_t listen_channel)
{
    s_listen_channel = listen_channel;
    settings_load(&s_settings);
    ESP_ERROR_CHECK(esp_netif_init());
    s_netif = esp_netif_create_default_wifi_sta();
    esp_netif_set_hostname(s_netif, "csi-listener");
    esp_netif_create_default_wifi_ap(); // used only in set-up mode
    s_reconnect_timer = one_shot(reconnect, "reconnect");
    s_confirm_timer = one_shot(give_up_on_new_firmware, "confirm");
    s_restart_timer = one_shot(restart, "restart");
    s_setup_timer = one_shot(end_setup, "setup-end");
}

void net_start(void)
{
    esp_ota_img_states_t state;
    s_pending_verify = esp_ota_get_state_partition(esp_ota_get_running_partition(), &state) == ESP_OK
                       && state == ESP_OTA_IMG_PENDING_VERIFY;

    if (s_settings.ssid[0] == '\0') {
        if (s_pending_verify) {
            // Nothing to join, so there is nothing more to prove.
            s_pending_verify = false;
            esp_ota_mark_app_valid_cancel_rollback();
        }
        if (s_settings.provisioned) {
            ESP_LOGI(TAG, "no network wanted: passive only");
        } else {
            net_setup_start(); // a new board: offer the set-up page for a while
        }
        return;
    }
    if (s_pending_verify) {
        esp_timer_start_once(s_confirm_timer, (uint64_t)NET_CONFIRM_SECONDS * 1000 * 1000);
    }

    ESP_ERROR_CHECK(esp_event_handler_register(WIFI_EVENT, WIFI_EVENT_STA_DISCONNECTED, on_wifi_event, NULL));
    ESP_ERROR_CHECK(esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_wifi_event, NULL));
    apply_network();
    esp_wifi_connect();

    start_http(); // the status page needs no token; updating and restarting do
    if (s_settings.token[0] == '\0') {
        ESP_LOGW(TAG, "no token saved: no record stream, no updates over the network");
        return;
    }
    s_stream = xStreamBufferCreate(STREAM_BUFFER_BYTES, STREAM_SEND_BYTES);
    if (!s_stream) {
        ESP_LOGE(TAG, "out of memory for the stream buffer");
        return;
    }
    xTaskCreate(stream_task, "stream", 4096, NULL, 4, NULL);
}

void net_status(net_status_t *out)
{
    memset(out, 0, sizeof *out);
    out->configured = s_settings.ssid[0] != '\0';
    out->connected = s_connected;
    out->client = s_client;
    out->dropped = s_dropped;
    strlcpy(out->ssid, current_ssid(), sizeof out->ssid);
    strlcpy(out->ip, s_ip, sizeof out->ip);
    wifi_ap_record_t ap;
    if (s_connected && esp_wifi_sta_get_ap_info(&ap) == ESP_OK) {
        out->rssi = ap.rssi;
    }
}
