# csi-listener

Passive Wi-Fi CSI listener for the **Waveshare ESP32-C6-LCD-1.47**.

The radio sits in promiscuous mode on one 2.4 GHz channel (6 by default). As flashed it opens
its set-up access point for 10 minutes, then closes it and only listens: it never associates
and never transmits again until given a network or put back in set-up mode. Given a Wi-Fi network (0.5.0+, see below) it joins it, keeps
listening on the access point's channel, and can be read, updated and restarted over the
network, so it only needs a wall charger. For every frame heard with a valid channel estimate it streams the transmitter
MAC, RSSI, PHY format, timestamp and the raw CSI over USB (`/dev/ttyACM0`), in the text format
described in [`../../docs/PROTOCOL.md`](../../docs/PROTOCOL.md).

The 172×320 display (landscape) shows the channel, total frames per second and the four busiest
links as "transmitter → receiver" with their frames per second and a motion bar (standard deviation
of the ESPectre turbulence over the last 32 frames; full scale 15, i.e. a person walking across the
link). Device names (`router`, `tapo170`, `plug165`…) are sent by `csi-view` with `NAME` lines;
without them the display shows the last three MAC bytes.
The WS2812 LED is off when nothing is heard, green when quiet, and turns red with motion.

Only ESP-IDF components are used: no LVGL, no managed components. Font (5×7), LCD drawing and
LED driver are in this directory.

## Build and flash

Requires ESP-IDF v6.1.1 (here installed in `~/esp/esp-idf`).

```bash
. ~/esp/esp-idf/export.sh
idf.py set-target esp32c6   # once
idf.py build
idf.py -p /dev/ttyACM0 flash
```

Before the first flash you may want to save the firmware the board ships with:
`esptool --port /dev/ttyACM0 read-flash 0 ALL factory.bin` (restore with `write-flash 0 factory.bin`).
It is the `LVGL_Arduino` example of <https://github.com/waveshareteam/ESP32-C6-LCD-1.47>.

The channel listened to before the listener joins a network is `LISTEN_CHANNEL` in
`main/main.c` (6): set it to the channel of your 2.4 GHz network. Once joined, the listener
follows the access point's channel.

## Network and over-the-air updates (0.5.0+)

```bash
./tools/provision.sh            # once, over USB: asks the 2.4 GHz network name and password
./tools/provision.sh --forget   # back to passive
./tools/ota.sh [host] [image]   # later updates, no cable: default csi-listener.lan, build/csi-listener.bin
```

Without a cable (0.6.0+): hold the BOOT button for 3 s (a board that was never given a network
does it by itself at power-up). The listener opens its own network `csi-listener-xxxx` for
10 minutes; its WPA2 password is on the display. Join it with a phone, open
`http://192.168.4.1`, pick the home network and type its password. The token, which the record
stream and the updates need, is still set over USB with `provision.sh`.

`http://csi-listener.lan/` shows the listener's state at any time, including chip temperature,
CPU load and free memory (0.7.0+), chip, flash, firmware size against its slot, largest free
block and build date (0.8.0+). A second, backup network can be saved (portal → Listener, or
`WIFI2,<name>,<password>` over USB): it is tried after three failed attempts on the main one.
The network can also be changed while connected, from the portal's Listener view.

`provision.sh` also creates a token in `~/.config/radar-wifi/listener-token`; `csi-view --port
tcp://csi-listener.lan` and `ota.sh` show it to the listener. The flash holds two firmware slots
(`partitions.csv`): an update goes to the spare one, and the bootloader returns to the previous
firmware if the new one has not joined the network within two minutes. Services and commands
are in [`../../docs/PROTOCOL.md`](../../docs/PROTOCOL.md).

Moving from 0.4.0 to 0.5.0 changes the partition table, so that one flash must be over USB.

## Layout

| File | Role |
|---|---|
| `main/main.c` | Wiring: capture task (serial + link table), UI task (LCD + LED). |
| `main/csi_capture.c` | Wi-Fi in promiscuous mode, CSI callback → queue. |
| `main/link_table.c` | Per-transmitter frame rate, RSSI and motion value. |
| `main/serial_out.c` | `CSI`, `STAT`, `INFO`, `NET` lines on USB-Serial/JTAG and to the network client; never blocks. |
| `main/serial_in.c`, `main/commands.c`, `main/names.c` | Command lines from USB or the network → names for the display, settings. |
| `main/settings.c` | Wi-Fi networks (main and backup) and token in NVS. |
| `main/health.c` | Chip temperature, CPU load, memory, reason of the last restart. |
| `main/net.c`, `main/page.h` | Joining the network, TCP record stream, HTTP status page / update / restart, set-up access point, update confirmation. |
| `main/display.c`, `main/font5x7.h` | ST7789 driver setup and text/bars drawing. |
| `main/status_led.c` | WS2812 on GPIO 8 via RMT. |

## Board facts

ST7789 over SPI: MOSI 6, SCLK 7, CS 14, DC 15, RST 21, backlight 22; the 172-pixel side starts at
controller column 34; colour order RGB with inversion on; landscape = swap XY + mirror Y. The
panel's voltages, VCOM and gamma come from the Waveshare example driver (`panel_tune` in
`display.c`). The glass has rounded corners: content keeps a 12 px side margin.
WS2812 on GPIO 8.
