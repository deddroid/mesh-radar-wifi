# csi-listener serial protocol

The `csi-listener` firmware (ESP32-C6, `firmware/csi-listener`) writes plain text on its
USB-Serial/JTAG port (`/dev/ttyACM0` on Linux). The baud rate is ignored (native USB).
One record per line, fields separated by commas, lines end with `\n`.
Lines that start with anything else (boot ROM output, `I (123) tag: ...` log lines) are not
records and must be ignored.

## Records

### `CSI` — one received frame and its channel estimate

```
CSI,<seq>,<ts_us>,<mac>,<dmac>,<rssi>,<noise>,<format>,<rate>,<channel>,<sig_len>,<fwi>,<len>,<base64>
```

| Field | Meaning |
|---|---|
| `seq` | Counter of CSI lines written since boot. Gaps = lines lost on the way out (USB or network buffer full). Frames dropped earlier, when the capture queue was full, never get a number: they are counted in `STAT` (`dropped`). |
| `ts_us` | `rx_ctrl.timestamp`: listener radio clock in µs, 32-bit, wraps after ~71 min. |
| `mac` | Transmitter address (802.11 addr2), `aa:bb:cc:dd:ee:ff`. |
| `dmac` | Receiver address (802.11 addr1); `ff:ff:ff:ff:ff:ff` for broadcast. Added in firmware 0.2.0: 0.1.0 lines have 12 fields after `CSI` and no `dmac`. |
| `rssi` | dBm. |
| `noise` | Noise floor, dBm. |
| `format` | `rx_ctrl.cur_bb_format`: 0 11b, 1 11g, 2 HT, 3 VHT, 4 HE SU, 5 HE MU, 6 HE ER SU, 7 HE TB. |
| `rate` | L-SIG rate field (11b rate for 11b frames). |
| `channel` | Primary channel. |
| `sig_len` | MPDU length in bytes. |
| `fwi` | `1` if the first 4 bytes of the CSI are invalid (hardware limitation). |
| `len` | CSI length in bytes as reported by the driver. |
| `base64` | The CSI bytes, standard base64 with padding. At most 512 bytes are sent; if `len` > 512 the payload holds the first 512. |

The CSI bytes are signed 8-bit pairs `(imaginary, real)`, one pair per sub-carrier, in blocks
of 64 entries, each already in frequency order: entry `k` is sub-carrier `k − 32`. Observed on
the ESP32-C6 with ESP-IDF v6.1.1 (62,000 frames recorded on 26/11/2026): entries 0–3, 32 (DC)
and 61–63 are always zero; 11g frames have 128 bytes (one block, sub-carriers −26…+26; entries
4, 5, 59, 60 carry only leakage, non-zero in two frames out of three); HT frames have 128 or
256 bytes (one or two blocks, sub-carriers −28…+28 in each). HE SU frames would be 490 bytes (245
sub-carriers) but none were heard at home so far.

A receiver should check that the decoded payload length equals `min(len, 512)`; a shorter
payload means the line was cut (for example when the port is opened mid-line).

### `STAT` — counters, once per second

```
STAT,<uptime_ms>,<received>,<invalid>,<dropped>,<serial_dropped>,<links>,<free_heap>
```

| Field | Meaning |
|---|---|
| `received` | CSI callbacks with a valid channel estimate, since boot. |
| `invalid` | Callbacks without a valid estimate (skipped). |
| `dropped` | Valid reports lost because the capture queue was full. |
| `serial_dropped` | Lines not written because the USB buffer was full (nobody reading, or host too slow). |
| `links` | Links heard in the last second: (transmitter, receiver, HE or not, CSI length) combinations, so one access point talking to five clients counts five or more. |
| `free_heap` | Bytes. |

### `INFO` — identity, at boot and every 10 s

```
INFO,<firmware>,<version>,<channel>,<listener_mac>
```

`channel` is where the radio listens now: the configured one, or the access point's once the
listener has joined a network.

### `NET` — network state, after every `INFO` when a network is saved (firmware 0.5.0+)

```
NET,<ssid>,<ip or ->,<ap_rssi>,<client>,<net_dropped>
```

`ip` is `-` while not joined; `client` is `1` while a TCP client receives the records;
`net_dropped` counts records that client was too slow to take.

## Over the network (firmware 0.5.0+)

With a Wi-Fi network and a token saved (see the commands below) the listener offers, besides USB:

| Service | Use |
|---|---|
| TCP 9750 | The same records as on USB. The client first sends `HELLO,<token>\n`; a wrong token closes the connection. It may then send `NAME` lines. One client at a time. |
| `GET /` (HTTP 80) | A small status page; in set-up mode also the form to choose the network (0.6.0+). |
| `GET /status` | JSON: firmware, version, uptime, channel, ssid (the network in use), backup, ip, rssi, client, dropped, running slot, set-up mode; from 0.7.0 also `temperature_c` (chip, `null` without sensor), `cpu_percent` (last second), `frames_per_second`, `free_heap`, `heap_min`, `heap_total` (bytes), `reset_reason`; from 0.8.0 also `chip` (model and revision), `cores`, `cpu_mhz`, `mac`, `flash_bytes`, `app_bytes` and `slot_bytes` (firmware size and the size of its slot), `heap_largest` (largest free block), `built`, `idf`. No token. |
| `GET /scan`, `POST /setup` | Set-up mode only (0.6.0+): networks in range; save `ssid` and `password` (form fields; `slot=backup` for the second network, 0.7.0+) and restart. `/setup` answers clients of the listener's own access point and, from 0.7.0, any request with `X-Token`. |
| `POST /ota` | Firmware image as the body, header `X-Token`. Written to the spare slot; the listener restarts into it and returns to the old one if the new one has not joined the network within 120 s. |
| `POST /reboot` | Header `X-Token`. |

Without a saved network the listener never transmits; without a token it joins the network but
offers nothing.

## Commands from the PC (firmware 0.4.0+)

The PC may write lines to the USB port, and a TCP client to its connection. Unknown or malformed
lines are ignored; lines longer than 127 characters (63 from the network) are dropped.

```
NAME,<mac>,<name>              USB and network
WIFI,<ssid>,<password>         USB only (0.5.0+): save the network and restart; "WIFI," forgets it
WIFI2,<ssid>,<password>        USB only (0.7.0+): backup network, tried after three failures of the
                               main one; "WIFI2," removes it
TOKEN,<token>                  USB only (0.5.0+): save the token and restart
REBOOT                         USB only (0.5.0+)
SETUP                          USB only (0.6.0+): open the set-up access point
```

Settings change only from the USB port: whoever can plug a cable in already owns the board.
The password is everything after the second comma (it may contain commas; the network name
may not). `firmware/csi-listener/tools/provision.sh` sends both without showing the password.

Short name (at most 8 printable ASCII characters, no commas) shown on the display for that MAC.
The firmware keeps up to 96 names in RAM and forgets them at reset. `csi-view` answers every
`INFO` record with one `NAME` line per device it knows from the router (`ap-home` and `ap-iot` for a router
with the networks "Home" and "Home-IoT", `tapo170`, `plug165`, `dev133`…), so names come back within 10 s of a reset.

## Recording format (csi-view)

`csi-view --record FILE` and the Record button save every received line prefixed by the
host time:

```
<unix_ms>\t<line as received>
```

`csi-stats FILE` replays such a file.
