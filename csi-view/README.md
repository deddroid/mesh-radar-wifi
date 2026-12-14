# csi-view

Live viewer and offline statistics for the `csi-listener` ESP32-C6 firmware
(see [`../docs/PROTOCOL.md`](../docs/PROTOCOL.md)).

- **`csi-view`** (GUI, egui): reads `/dev/ttyACM0`, lists every link (transmitter -> receiver) heard with frames per
  second, RSSI and amplitude variation (bar = last 2 s, line = last 2 min), and for the selected
  one shows a heatmap of amplitude per sub-carrier over time plus two trend charts. Device names
  come from the home router's DHCP leases and BSSIDs, read over `ssh router` (read-only; see
  "Device names" below).
  The same short names (`router`, `tapo170`, `plug165`…) are sent to the listener's display with
  `NAME` lines. The Record button saves the raw stream with host timestamps.
- **`csi-stats`** (CLI): replays a recording and prints, per transmitter and per time segment,
  frames per second, RSSI and the mean / 90th percentile of both change measures.

## Measures

Both are independent of the receiver gain (AGC), computed over a sliding window. The window is
the last 2 s when they hold at least 10 frames; a link with fewer gets a window stretched back
to its 10th newest frame, up to 60 s, so a device heard once every few seconds still gets a
measure, from the same number of frames, only slower to react. With fewer than 10 frames in
60 s a link is reported as heard (rate and signal) without measures. A stretched window whose
newest frame is older than half of it is a link that stopped: it goes silent after 2 s like any
other.

- **Amplitude variation (%)**: each frame's |H| is divided by its mean over sub-carriers; for
  each sub-carrier, the standard deviation over the window; averaged over sub-carriers.
- **Turbulence std (%)**: per frame, turbulence = std/mean of |H| across sub-carriers (as in
  ESPectre); over the window, its standard deviation.

Over the window the deviation is a sample estimate (n − 1), so a window of 10 frames and one of
160 read the same on the same link. In 11g frames the four out-of-band entries (±27, ±28) are
zeroed: the driver fills them with leakage in two frames out of three, which on a still 11g
link read as 3% of turbulence std instead of 0.6% (recording of 26/11/2026).

## Usage

```bash
cargo build --release
./target/release/csi-view [--port /dev/ttyACM0] [--record FILE] [--recordings-dir DIR] \
    [--router SSH_HOST | --no-names] [--portal HOST:PORT | --no-portal] [--headless]
./target/release/csi-stats FILE [--names [--router SSH_HOST]] [--min-fps N] [--csv OUT.csv] [--segment LABEL=START-END]...
```

Only one program can read the port at a time: a second `csi-view` on the same port refuses to
start (a lock file in `$XDG_RUNTIME_DIR`), because the listener serves one reader at a time and
the one left waiting would take the silence for a stuck listener and restart it. `--port tcp://csi-listener.lan` reads a listener
that has joined the Wi-Fi (firmware 0.5.0+) instead of the USB port; the token comes from
`~/.config/radar-wifi/listener-token` (`--token-file` to change it). A network connection that
goes quiet for 5 s is opened again; the listener is restarted (its `/reboot` call) only if a
fresh connection stays silent for 15 s.

While running, `csi-view` sends the per-link statistics of the last window (its length, rate, RSSI, turbulence,
amplitude variation) to the house portal twice a second (every trend step: the same numbers the
GUI plots, computed once), plus, for the 12 busiest links, the channel shape averaged over
quarter-second bins for the spectrogram (never the raw CSI): `radar-portal.lan:8080`
by default, see `../portal/README.md`. Errors are printed once when the outcome changes. Nothing is
sent while the listener is silent.

**Stimulation.** Smart plugs transmit every few seconds: too rarely to see motion on their line.
Every 5 minutes `csi-view` asks the portal which devices are placed on the plan
(`GET /api/stimulus`, empty when the user switched it off), reads their IPs from the router's
leases and sends each one a 1-byte UDP datagram to the discard port five times a second; most
devices answer "port unreachable", a frame the listener hears. A device of which not even one
frame is heard in a minute is left alone for 5 minutes; one heard now and then keeps being
stimulated, because those few frames are all there is to measure its line. Measured on
28/11/2026 (listener in the corridor): 22–23 of 35 targets stay stimulated; of the 31 placed
devices 23 are heard all the time (11 before, when a device under 1 frame/s was rested) and 22
have a motion measure. What decides is the signal at the listener, not the distance: above
about −72 dBm every answer is decoded, below −83 dBm about one in twenty (devices send fast
because their link to the router is good, and a fast frame needs a strong signal). Needs both the portal and the router names (`--no-portal` or `--no-names` turn it off).
At the same pace it posts the leases (MAC, IP, name) to the portal (`POST /api/hosts`), which
shows and searches the IP addresses.

**As a service.** `--headless` does everything except the window: reading, recording to
`--record`, sending to the portal, stimulation, names for the listener's display. The state of
the connection goes to stderr, one line per change. `deploy/radar-collector.service` is a systemd
user service that runs it and starts it again whenever it stops:

```bash
install -Dm755 target/release/csi-view ~/.local/bin/csi-view
install -Dm644 deploy/radar-collector.service ~/.config/systemd/user/radar-collector.service
systemctl --user daemon-reload && systemctl --user enable --now radar-collector
journalctl --user -u radar-collector -f        # what it is doing
```

It runs with nobody logged in only if lingering is on (`loginctl enable-linger "$USER"`), and
only while the PC is awake. To use the window, stop the service first
(`systemctl --user stop radar-collector`) and start it again afterwards; left running, it takes
over by itself within 10 s of the window closing. After a new build, install the binary again and
`systemctl --user restart radar-collector`.

**Without the window.** `cargo build --release --no-default-features` builds only the
collector: `--headless` over the network (`--port tcp://…`), no graphics libraries and no serial
port, under 1 MB. That is how it runs beside the portal in its container
([`portal/deploy/radar-collector.service`](../portal/deploy/radar-collector.service)); the
features `gui` (window and serial port) and `serial` (serial port only) bring them back.

**Device names.** They are read from the router with `ssh <host> "cat /tmp/dhcp.leases; iw dev"`,
which works on OpenWrt and its derivatives (dnsmasq leases, `iw`); other routers are not
supported yet, and `--no-names` shows MAC addresses instead (and turns stimulation off). The
host is `router` unless `--router` names another: add an entry to `~/.ssh/config`, with a key
the router accepts, for example

```
Host router
  HostName 192.168.1.1
  User root
  IdentityFile ~/.ssh/id_ed25519
```

If the router does not give the names at start (not reachable yet), they are asked again
every 30 s.

If the open port gives no line for 15 s (the listener sends a `STAT` every second), `csi-view`
restarts the listener like esptool's hard reset (RTS high with DTR low, then RTS low) and counts
it in the status bar. On 27/11/2026 the listener was found silent until a reset; the cause is not
known yet (download mode or stuck USB transmission). The recovery was tested by leaving the chip
in download mode with `esptool --after no-reset chip-id`.

`cargo build --no-default-features` builds the library and `csi-stats` without GUI dependencies.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```
