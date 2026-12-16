# mesh-radar-wifi

*Italiano: [README.it.md](README.it.md)*

**Every Wi-Fi device you already own becomes a motion sensor.** Radar-Wifi senses motion at
home from the Wi-Fi traffic that is already there. One ESP32-C6 only listens; the transmitters are the devices you already own (router, smart plugs, cameras).
Every pair "transmitter → listener" is a line across the house, and a body moving near a line
changes the radio channel of that line. A web page draws the lines on your floor plan and
says where something is moving.

The *mesh* in the name is the web of lines between your devices and the listener. It has
nothing to do with mesh Wi-Fi systems: an ordinary router is enough.

> **Experimental.** This is a research project run in one home, with one listener. It shows
> where the method works and where it does not; it is not a presence sensor to rely on.
> What you get depends on how many fixed Wi-Fi devices you have, on where they are, and on
> how well the listener hears them.

**[Try the demo in your browser](https://deddroid.github.io/mesh-radar-wifi/)**: the real pages of the portal on an example
house, with a person you drag from room to room. The data is simulated from geometry alone
(a line reacts when a moving body is near it), so it shows the idea, not what a real home
with walls and weak devices gives. The measurements are further down.

![The set-up view with the example plan](docs/portal-setup.jpg)

*The set-up view of the portal with the example house the project ships with.*

## How it works

| Part | What it is | Folder |
|---|---|---|
| `csi-listener` | Firmware for the Waveshare ESP32-C6-LCD-1.47. Listens on one 2.4 GHz channel and streams, for every frame heard, who sent it, to whom, the signal strength and the channel state information (CSI). | [`firmware/csi-listener`](firmware/csi-listener) |
| `csi-view` | Program for a PC (Rust). Reads the listener over USB or Wi-Fi, groups frames by transmitter → receiver pair, computes two motion measures per pair, shows them live, records, and makes quiet devices transmit. Runs with a window or as a service. | [`csi-view`](csi-view) |
| `radar-portal` | Small web server for the home network (Rust). Floor plan, device positions, live motion map, calibration by walking through each room. | [`portal`](portal) |

The line format between listener and PC is in [`docs/PROTOCOL.md`](docs/PROTOCOL.md).

Three ideas hold it together:

- **Nothing is added to the network.** The listener never transmits while it listens; it uses
  the frames your devices exchange with the router anyway.
- **One line per pair.** Frames are kept apart by transmitter *and* receiver, because the same
  router talking to two devices is two different radio paths.
- **Quiet devices are asked to talk.** A smart plug sends a frame every few seconds. From the
  PC, one UDP byte to its discard port five times a second makes it answer "port unreachable":
  a frame the listener hears.

## What was measured

All in one flat, with one listener (in a study at first, then in the corridor 1.6 m from the
router), between 26 November and 4 December 2026. These are the only numbers behind this project.

| Question | Result |
|---|---|
| Does walking across a line show? | Yes. Router → camera, 60 s each: amplitude variation 8.1% standing still, 26.9% walking across, 12.6% out of the room; turbulence 4.2 → 13.2. Lines that did not cross the path stayed at 3.4–4.3%. |
| How many frames does the listener hear? | 250–400 per second on a busy channel 6; 20–90 pairs at a time. Only 11g and 11n (HT) frames carry usable CSI here. |
| How many devices become usable lines? | Of 31 devices placed on the plan, 26 were heard more than 95% of the time and 22 gave a motion value more than 90% of the time, with stimulation on. |
| What decides whether a device is heard? | The signal at the listener, not the distance: above about −72 dBm every frame is decoded, below −83 dBm about one in twenty. |
| Can the distance be read from the signal strength? | No. With the true positions of 14 transmitters the median error was 197%. |
| What does it cost the ESP32? | About 24% of the CPU at 400 frames per second. Over Wi-Fi a frame reaches the PC with a median delay of 16 ms above the fastest one (74 ms at the 99th percentile). |

**Not measured yet:** how often the room named by the portal is the right one. The room
estimate and the motion map were tried with real quiet-house recordings and with simulated
walks only, so no accuracy figure is claimed.

## Limits

- **It depends on your devices.** A room with no fixed transmitter on the far side of it has
  no line through it and is blind. More fixed devices spread around the house mean more lines.
- **One listener gives lines, not positions.** It tells that something moves near a line, and
  with a calibration which room that probably is. It cannot place a person along the line.
  A single-antenna receiver on a 20 MHz channel has a range resolution of about 7.5 m and no
  sense of direction: the 3D point clouds seen online do not come from this kind of hardware.
- **2.4 GHz only.** The ESP32-C6 does not hear 5 GHz; devices on a 5 GHz network are invisible.
- **Some devices are never heard** as transmitters even though they are on the network (here
  two TVs and an intercom); the cause is not known.
- **Anything that moves counts:** a pet, a fan, a robot vacuum. Telling them from a person is
  not attempted.
- **The calibration belongs to one arrangement.** Moving the listener or the furniture means
  recording the quiet house and the walks again.
- **Device names need an OpenWrt router** reachable over SSH (see [`csi-view`](csi-view)).
  Without it the programs work with MAC addresses, and stimulation is off.
- **One board, one system.** Tested on the Waveshare ESP32-C6-LCD-1.47 and on Linux only.

## What you need

- A Waveshare ESP32-C6-LCD-1.47 (other ESP32-C6 boards need the display and LED code changed).
- A Linux PC that stays on, for `csi-view`. The portal can run on the same PC or elsewhere.
- [ESP-IDF](https://docs.espressif.com/projects/esp-idf/) v6.1.1 for the firmware and a Rust
  toolchain (1.95 or newer) for the two programs.
- A 2.4 GHz Wi-Fi network with a few fixed devices on it.

## Quick start

```bash
git clone https://github.com/deddroid/mesh-radar-wifi && cd mesh-radar-wifi

# 1. Firmware: build and flash over USB
cd firmware/csi-listener
. ~/esp/esp-idf/export.sh
idf.py set-target esp32c6 && idf.py build && idf.py -p /dev/ttyACM0 flash

# 2. Portal: starts with an example house
cd ../../portal
cargo run --release -- --listen 127.0.0.1:8090 --data plan.json

# 3. Viewer: reads the listener on USB and feeds the portal
cd ../csi-view
cargo run --release -- --port /dev/ttyACM0 --portal 127.0.0.1:8090 --no-names
```

Open <http://127.0.0.1:8090>. Then, in this order: make the plan yours and place your devices
([`portal/README.md`](portal/README.md), "Your own plan"); give the listener your Wi-Fi so it
only needs a charger ([`firmware/csi-listener/README.md`](firmware/csi-listener/README.md));
set up the router names so quiet devices are stimulated ([`csi-view/README.md`](csi-view/README.md));
record the quiet house and one walk per room from Set up → Calibrate.

The pages of the portal and of the listener are in English and Italian.

**Home Assistant.** The portal can publish motion over MQTT with discovery: motion in the house
and in each well-covered room, the motion level and the listener's state appear as entities of
a "Radar-Wifi" device ([`portal/README.md`](portal/README.md), "Home Assistant").

## Your data stays yours

Nothing leaves the home network: there is no cloud, no account and no telemetry. Recordings
and the plan hold the MAC addresses and names of your devices, so the repository ignores the
`recordings/` and `local/` folders: keep your plan drawing and your service files there.
With Home Assistant, motion goes to your own MQTT broker only; breathing is not worked out and
device addresses are not sent.

## Credits and licence

Radar-Wifi is free software under the [GNU General Public License v3 or later](LICENSE).
The ideas and projects it builds on, and the code taken from others, are in
[CREDITS.md](CREDITS.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

Idea, home and measurements: Daniele ([deddroid](https://github.com/deddroid)). Code and
documentation written with Claude (Anthropic).
