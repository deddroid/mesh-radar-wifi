# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/). The firmware, `csi-view` and `radar-portal` also
carry their own version numbers.

## [Unreleased]

### Added

- A demo that runs in the browser, published with GitHub Pages: the portal's pages on the
  example house, with simulated data and a person to drag from room to room.
- Home Assistant over MQTT: `radar-portal --mqtt HOST:PORT` publishes a "Radar-Wifi" device
  with discovery: motion in the house and in each well-covered room (held 30 s), motion level,
  probable room (off by default), freshness of the data, calibration state and the listener's
  status. Entities go unavailable when the portal stops or the data is older than 10 s. The
  MQTT client is part of the portal, with no new dependency.
- The portal works out motion and rooms itself (`src/presence.rs`), with the rules of the live
  page; checked against the page on 90 real reports, with identical results.
- `deploy/install.sh` also installs the collector in the portal's container
  (`deploy/radar-collector.service`), so collection no longer needs a PC that stays on.

### Changed

- `radar-portal` without `--allow` now lets every private network in (it was this PC only),
  so the portal opens through a VPN into the home network; an address from the internet is
  still refused. `--allow` narrows it to the networks you name, as before: to keep a VPN in
  that case, name its network too (e.g. `--allow 10.1.0.0/24`).
- A refused client is told its own address, which is the network to add to `--allow`.
- `csi-view` builds without its window: `--no-default-features` gives the collector alone
  (network only, under 1 MB, no graphics libraries); the serial port is the `serial` feature.
  Without a window, a failure to read the device names is written to the log.

### Fixed

- `csi-view` no longer grows to about 120 MB of memory over a few hours: frames older than
  two minutes are dropped, where a device heard once a second used to keep 40 minutes of them.
  The heatmap of a slow link now covers the last two minutes, like the charts beside it.

## [0.1.0] - 2026-12-04

First public version: experimental, measured in one home with one listener.

### Added

- `csi-listener` 0.8.1, firmware for the Waveshare ESP32-C6-LCD-1.47: passive listening on one
  2.4 GHz channel, CSI stream over USB or Wi-Fi, display with the busiest links, Wi-Fi set-up
  from USB or from its own access point, updates over the network with rollback.
- `csi-view` 0.1.0: live view of every transmitter → receiver pair with two motion measures,
  recording, `csi-stats` for recordings, stimulation of quiet devices, `--headless` and a
  systemd user service, `--router` to choose the router the device names are read from.
- `radar-portal` 0.1.0: floor plan with devices and rooms, live motion map, calibration by
  walking through each room, listener status and updates. Starts with an example house;
  `--plan-image` shows your own drawing.
- Protocol description in `docs/PROTOCOL.md`.

### Verified on hardware

- Waveshare ESP32-C6-LCD-1.47 (ESP32-C6FH8 rev v0.2), ESP-IDF v6.1.1, firmware 0.8.1: listening
  on channel 6 at 250–400 frames per second, stream over USB and over Wi-Fi, update over the
  network, restart from the portal.
- Not verified: saving the network from the set-up access point with a phone, the physical
  BOOT button, the rollback of a firmware that does not join the network, any other board,
  any system other than Linux.

[Unreleased]: https://github.com/deddroid/mesh-radar-wifi/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/deddroid/mesh-radar-wifi/releases/tag/v0.1.0
