# radar-portal

LAN web page for Radar-Wifi: the house plan with every Wi-Fi device on it, editable from any
PC or phone at home. It starts with an example house: see "Your own plan" below.

- **Plan:** drag a device from the list onto the plan (on touch screens, by its handle), or choose
  "Place on plan" and click; drag a point to move it; click it to edit name, short name (as on the listener's
  display), type, MAC addresses and notes. Positions are in metres from the plan origin
  (top-left corner of the building outline, x to the right, y down). The editor shows the distance to the router and to the listener.
- **Types:** fixed (router, cameras, appliances), movable (plugs, power strips, the USB listener),
  planned (not installed yet, e.g. listeners in wall boxes), mobile (phones, laptops: no position).
  Each type has its own colour and shape. In the list each type is a group that can be folded
  (remembered by the browser); the search box filters by name, MAC, notes or IP address, and
  the chips above it by type. The IP addresses are the router's leases as sent by `csi-view`.
- **Zoom:** both plans zoom with the wheel, with a pinch or with the − / + buttons (up to 8×,
  ⤢ fits the plan again) and pan by dragging the background; points and labels keep their
  size on screen, so a device can be placed precisely.
- **Fits the screen:** on a desktop the page never scrolls as a whole: the plan takes the
  height that is left and the lists scroll inside their cards. On a phone it is one column.
- **New devices:** asks the router (DHCP leases and BSSIDs, read-only over SSH) and Home Assistant
  (device registry) for Wi-Fi devices not on the plan yet; add or hide each one.
- **Rooms** (Set up → Rooms): name each room, change its outline or add and delete rooms. An
  outline is a list of corners in metres: drag them on the plan (they land on a 5 cm grid, or
  on the x or y of a nearby corner, so shared walls line up), type their coordinates, click
  new ones on the plan, or build the room from its measures: a first corner, then one side
  after the other as a direction and a length. Every side shows its length and the room its
  area and perimeter, to check against a drawing. A switch hides the scanned drawing: the
  rooms are then drawn as walls and are the whole plan, in both views. Deleting a room also
  forgets the walk recorded in it.
- **Three views.** *Live* (`#live`, the default) is what you look at every day; *Set up*
  (`#config`) holds the plan editor, discovery, rooms and calibration; *Listener* (`#listener`)
  shows the board itself.
- **Listener view:** what the board reports, grouped by subject and read every two seconds:
  *Status* (uptime, last restart, frames per second, reader connected), *Network* (network,
  address, MAC, signal, channel, backup network), *Board* (chip, cores and clock, temperature,
  CPU load), *Memory* (free RAM and its lowest value, largest free block, flash size, firmware
  size against its slot), *Firmware* (version, slot, build date, ESP-IDF). Below: firmware update (upload `csi-listener.bin`), main and backup Wi-Fi network,
  restart. The portal keeps the listener's token (`--listener`, `--listener-token-file`), so the
  page never sees it.
- **Live view:** a small plan with a line from each transmitter to the listener (the listener
  measures the channel tx → listener; the receiver only separates the router's per-client beams),
  dashed when quiet and orange, thicker, with motion; the rooms crossed by the strongest moving
  line are tinted. On top, one sentence says what is happening ("Motion between corridor and
  study"): with one listener the position along the line is unknown, so it names the rooms the
  line crosses. Then a table with column headings (device and IP, motion against its threshold,
  2-minute sparkline, signal, frames per second): click a heading to sort by it (by name by
  default; the choice is remembered). The table has one row for every device of the plan and
  for every unknown transmitter heard since the page opened: a device that is not heard keeps
  its row, grey, and stays selected if it was. A device heard only now and then (under 2 frames
  a second: weak signal at the listener) is marked "now and then": its values come from a
  longer window (up to 60 s, shown in the tooltip and in the detail) and its line on the plan
  is dotted. A device that also has a regular line is judged by that one only. The table is as tall as the plan beside it and
  scrolls inside, under a fixed header; the sentence above has a fixed height, so nothing
  moves when its text changes. Then the detail of the chosen one: real and estimated distance (log-distance model, −40 dBm at 1 m,
  exponent 3, not calibrated), signal, frame rate, motion over 2 minutes and the spectrogram, both with named axes (time
  across; motion with its threshold, or frequency across the Wi-Fi channel, upwards) and a
  scale for the colour (weak → strong amplitude);
  per-receiver numbers behind "Technical details". Data come from `csi-view` and stay in memory.
- **Motion map:** every cell of the plan (0.25 m) collects the motion of the lines passing near it
  (weight `exp(-extra path / 0.4 m)`), quiet lines included, so a quiet line clears what it
  crosses; the result is a red patch where motion is likely. With one listener every line ends
  at the listener, so the patch is a wedge, not a point, and only lines whose device is heard
  well enough (about 5 m here) take part.
- **Calibration** (Set up → Calibrate), recorded by the server so a phone may lock its screen:
  *quiet house* (60 s, nobody moving; the first 5 s are left out, whoever tapped is still
  walking away) gives each line its own motion threshold (median + 3 σ, at least median + 1.5,
  with σ from the median absolute deviation: a few seconds of motion in the recording move
  neither) and a per-device signal reference for the distance. A line counted as moving stays so
  until it is 0.5 below its threshold;
  *walk in each room* (30 s per room) stores how strongly each line reacts there. The live view
  names the room whose recording is most similar to the current pattern (cosine similarity,
  at least 0.6; a second room only within 8% of the best) and falls back to the map's
  geometry when there are no recordings. Saved in `calibration.json` next to the plan.
  Every recording remembers where the listener was on the plan: once the listener is more than
  0.5 m from there, the recording is ignored and the pages say it must be redone.
- **Carried devices** (kind *mobile*, e.g. a phone on the 2.4 GHz network): never used as motion
  lines (a phone in a hand moves its own line everywhere). Each room walk also records the
  signal strength of everything heard; live, a phone is placed in the room whose recorded
  signal is closest to the current one (within 2 standard deviations, at least 3 dB each).
  It locates the phone, not the person. Android uses a different private MAC per network:
  add both to the device.
- **Stimulation** (switch in Calibrate, on by default): `csi-view` asks `GET /api/stimulus` for
  the MACs of the placed and of the mobile devices and makes the quiet ones transmit (see `../csi-view/README.md`).
- **Listeners** (device ids starting with `listener`) are drawn as a blue ring with a dot in
  both views, apart from every device kind.

UI in English and Italian (follows the browser, switch in the header). Light and dark theme:
the button in the header cycles automatic (follows the system) → light → dark, remembered by
the browser.

## Design

One Rust binary (`tiny_http`, `serde`, `serde_json`, `thiserror`, plus the `csi-view` library
without GUI for MAC parsing, the router lease reader, the small HTTP/1.0 client and the live
report constants). The page, scripts, style and plan image are compiled in and served with an
`ETag`, so a browser downloads them once per build.

Four worker threads share the socket: device discovery (seconds, waiting for the router and
Home Assistant) never delays the live view. The plan is kept in memory behind a mutex; a change
is applied to a copy, written atomically (temp file + rename) and only then made current. Live
data is in memory only.

The live page asks twice a second but receives little: `GET /api/live?since=<seq>` answers in
70 bytes when nothing is new, and `GET /api/spectrum/…?after=<n>` returns only the new columns
(about 1 KB instead of 80 KB). The page updates its rows and charts in place and stops asking
while its tab is hidden.

Access is refused (403) to any address outside the allowed networks; loopback is always
allowed. Without `--allow` those are all the private networks (`10.0.0.0/8`, `172.16.0.0/12`,
`192.168.0.0/16`, `100.64.0.0/10`): the home network and a VPN that leads into it, never an
address from the internet. With `--allow` they are only the networks you name, so a VPN has to
be named too. The refusal tells the client its own address, which is the network to add.
A request whose `Host` is not an IP address, a name without dots or a local name (`.lan`,
`.local`, `.localhost`, `.internal`, `.home.arpa`) is refused too: that is a page from outside
whose name was pointed at the portal (DNS rebinding).
Changes must be sent as `application/json` (415 otherwise), which a page on another site cannot
do without a CORS preflight this server never grants. There is no login: the home network is
the boundary.

| Path | Role |
|---|---|
| `src/main.rs` | Options, worker threads, HTTP routes, JSON API, asset cache tags |
| `src/model.rs` | Plan, rooms, devices, validation, atomic save |
| `src/discover.rs` | Router + Home Assistant discovery |
| `src/listener.rs` | Calls to the listener: status, update, network, restart |
| `src/calib.rs` | Calibration recordings: quiet house, room walks, distance fit |
| `src/access.rs` | Client address allow-list, names the portal answers to |
| `src/live.rs` | Live reports from `csi-view`: last report, 2-minute trends and spectrogram columns (memory only) |
| `src/presence.rs` | Motion and rooms worked out on the server, with the same rules as `static/live.js` (which the demo needs) |
| `src/mqtt.rs` | Minimal MQTT 3.1.1 publisher: login, last will, retained messages, pings, reconnection |
| `src/ha.rs` | Home Assistant discovery messages and states |
| `static/` | `index.html`, `app.js` (shared code, set-up view), `calib.js` (calibration panel and thresholds), `live.js` (live view, motion map, room estimate), `listener.js` (listener view), `style.css`, `plan.png` (the example drawing, 59.06 px/m, origin at 53,40) |
| `seed/plan.json` | Initial rooms (with outlines in metres) and devices; outlines are also added at start-up to plans saved before they existed |
| `deploy/` | systemd unit, one-time container setup, install/update script |

## API

| Method | Path | Body / result |
|---|---|---|
| GET | `/api/plan` | whole plan |
| PUT | `/api/devices/{id}` | device → plan |
| DELETE | `/api/devices/{id}` | → plan |
| PUT | `/api/rooms/{id}` | room `{id, name, x, y, polygon}` (3–40 corners, metres; x, y = where the name goes), added or replaced → plan |
| DELETE | `/api/rooms/{id}` | → plan; the walk recorded in that room is forgotten |
| POST | `/api/ignore` | `{"mac": …}` → plan |
| GET | `/api/calibration` | `{recording, last_error, quiet, rooms}` |
| POST | `/api/calibration/start` | `{"kind": "quiet"}` or `{"kind": "room", "room": "C"}` → state |
| POST | `/api/calibration/cancel` | `{}` → state |
| DELETE | `/api/calibration` | forgets everything → state |
| PUT | `/api/settings` | `{"stimulate": bool}` and/or `{"drawing": bool}` (show the scanned drawing) → plan |
| GET | `/api/stimulus` | text, one MAC per line: placed devices to stimulate (empty when off) |
| POST | `/api/hosts` | `[{mac, ip, name}]` from `csi-view` (the router's leases), kept in memory |
| GET | `/api/hosts` | the same list, for the IP shown and searched in the pages |
| GET | `/api/listener` | `{configured, host, status}` (the listener's `/status`) or `{…, error}` |
| POST | `/api/listener/firmware` | firmware image, `application/octet-stream` → sent to the listener's `/ota` |
| POST | `/api/listener/wifi` | `{"backup": bool, "ssid": …, "password": …}`; the listener restarts |
| POST | `/api/listener/reboot` | `{}` |
| GET | `/api/discover` | `{"candidates": […], "errors": […]}` |
| POST | `/api/live` | `{"links": [{tx, rx, family, fps, rssi, turbulence, variation, window}]}` from `csi-view`; `window` = seconds the numbers were measured over (optional, 2 when absent) |
| GET | `/api/live[?since=seq]` | `{age_seconds, seq, trend_len, columns_len, links: [{…, key, trend}]}`; trend = motion of the last 240 reports (2 min); `links` is omitted when `since` is the current `seq` |
| GET | `/api/spectrum/{tx}/{rx or -}/{family}[?after=n]` | `{next, columns}`: quarter-second columns from index `n` (at most the last 480) |

## Run locally

```bash
cargo run --release -- --listen 127.0.0.1:8090 --data /tmp/plan.json
```

Open <http://127.0.0.1:8090>. Options: `--listen 0.0.0.0:8080` opens the portal to the home
network and to a VPN into it, `--allow 192.168.1.0/24` narrows that to the networks you name
(repeatable: add your VPN's network, e.g. `--allow 10.1.0.0/24`, to keep it), `--router router` and
`--ha homeassistant.local:8123 --ha-token-file FILE` are the two sources of "New devices",
`--listener csi-listener.lan --listener-token-file FILE` enables the Listener view,
`--plan-image FILE.png` shows your own drawing.

## Public demo

`demo/` turns the pages into a site that needs no portal and no listener, published at
<https://deddroid.github.io/mesh-radar-wifi/>. `demo/demo.js` answers the `/api/` paths in the browser: the plan is the example
house, and every line gets a motion value from where the visitor drags a person on the plan
(the closer a moving body is to the line, the higher the value; no walls, no noise). Changes
made in Set up stay in memory until the page is reloaded; calibration and the listener view
are not available.

```bash
./demo/build.sh /tmp/demo && python3 -m http.server --directory /tmp/demo 8094
```

## Your own plan

On first run the portal writes the example house (`seed/plan.json`) to the `--data` file; from
then on that file is yours. Two ways to make it your home:

- **Draw the rooms** (no drawing needed): Set up → Rooms, switch off "Show the scanned drawing
  behind the rooms", delete the example rooms and add yours from their measures. Delete the
  example devices and add yours from Set up → New.
- **Show your own drawing** behind the rooms with `--plan-image FILE.png`. For now its geometry
  is fixed: a PNG of 1050 × 810 pixels at 59.06 pixels per metre (a 1:100 drawing at 150 dpi),
  with the top-left corner of the building at pixel (53, 40). That is a sheet of about
  17 × 13 m. Scale and crop your drawing to that; the constants are at the top of
  `static/app.js` if your house needs others.

Keep what describes your home out of Git: the repository ignores a top-level `local/` folder,
where `deploy/install.sh` looks for `plan.png` and `radar-portal.service`.

## Deployment (example: a Proxmox container)

The portal is one binary and one data file: any always-on Linux machine on the home network
will do. This is how it runs here, as `http://radar-portal.lan:8080`: a Debian 13 unprivileged
LXC, 1 core, 256 MB, starts on boot. Created with:

```bash
pct create 101 local:vztmpl/debian-13-standard_13.1-2_amd64.tar.zst --hostname radar-portal \
  --cores 1 --memory 256 --swap 256 --rootfs local-lvm:2 \
  --net0 name=eth0,bridge=vmbr0,ip=dhcp,firewall=0 --unprivileged 1 --onboot 1 --features nesting=1
```

Then, from your PC (`PVE` is the ssh host of the Proxmox server, `CT` the container):

```bash
mkdir -p ../local && cp deploy/radar-portal.service ../local/   # then set your network in it
ROUTER_IP=192.168.1.1 CT=101 PVE=pve ./deploy/setup.sh   # once: service user, HA token, router SSH key
CT=101 PVE=pve ./deploy/install.sh                       # every update: build, check, copy, restart
```

`install.sh` also builds `csi-view` without its window and installs it as the collector
(`deploy/radar-collector.service`), which reads the listener over the network and posts to the
portal on the same machine; `COLLECTOR=0` skips it. It installs `../local/radar-portal.service`,
`../local/radar-collector.service` and `../local/plan.png` when they exist, the example units
otherwise.

`install.sh` refuses a binary that needs a newer glibc than the container has (the binary is
linked on your PC; on 27/11/2026 `log10f` pulled in GLIBC_2.43 and the service did not start on
Debian 13's 2.41) and puts the previous binary and unit back if the service does not come up.

The router (OpenWrt) must authorise the printed key in `/etc/dropbear/authorized_keys` with a
forced command, so it can only read:

```
command="cat /tmp/dhcp.leases; echo '#IW'; iw dev",no-port-forwarding,no-agent-forwarding,no-X11-forwarding,no-pty ssh-ed25519 … radar-portal@lxc
```

Data lives in `/var/lib/radar-portal/plan.json` inside the container; the tokens and the
MQTT password in `/etc/radar-portal/` (root:radar-portal, 640).

## Home Assistant

With `--mqtt HOST:PORT` (and `--mqtt-user NAME --mqtt-password-file FILE` when the broker
wants a login) the portal publishes over MQTT with Home Assistant's discovery: a device
"Radar-Wifi" appears with its entities, no YAML needed. Twice a second it works out the
motion with the rules of the live page (`src/presence.rs`) and sends what changed.

| Entity | Type | State |
|---|---|---|
| Motion | `binary_sensor`, motion | some line is moving; stays on for 30 s after the last movement |
| One per room | `binary_sensor`, motion | the room is among the ones named; only for rooms whose walk, recorded where the listener is now, made at least 3 lines react |
| Motion level | `sensor`, % | strongest line, 0 at its threshold and 100 a person walking, in steps of 10, at most every 5 s |
| Probable room | `sensor` | the room(s) named now, or `none`; off by default (room naming is not measured yet) |
| Live data | `binary_sensor`, connectivity | a `csi-view` report arrived in the last 10 s |
| Calibration | `binary_sensor`, problem | no quiet-house recording for the listener's current position |
| Listener, temperature, frames, signal, firmware | diagnostics | the listener's `/status` every 30 s (with `--listener`) |

The motion entities are unavailable while the portal is down (last will on
`radar-wifi/portal`) or the data is older than 10 s (`radar-wifi/data`), so an automation
never acts on a stale "on". States are retained on `radar-wifi/state` and
`radar-wifi/listener`. A room that stops qualifying loses its entity. Breathing is not
worked out, and the spectrogram, the device addresses and the room of a carried phone are
never sent.

Anything that moves counts (a pet, a robot vacuum), and a person standing still is not seen:
use it to switch something on, not to decide that a room is empty.

## Not done yet

- Telling a person from a pet, or estimating a body's size: the disturbance of a line depends
  more on where the body is than on how big it is; it needs recorded examples and more listeners.

- Calibrating the RSSI model from the placed devices (per-device transmit power differs a lot:
  the PC power strip at 0.8 m arrives at −72 dBm).
- The drawing area is fixed (about 17 × 13 m) and a drawing of your own must be prepared to
  that geometry and given with `--plan-image`: it cannot be loaded or scaled from the page.
- Outlines are not checked for sides that cross each other.
- Walls: every line is a straight segment and the map does not know what it crosses; walls
  only show up through the calibration (thresholds and room recordings).
- More than one listener.
