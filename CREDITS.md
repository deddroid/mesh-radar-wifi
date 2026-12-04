# Credits

Radar-Wifi is free software under the GNU General Public License, version 3 or later
(see `LICENSE`). Anyone may use, study, change and share it; whoever distributes a changed
version must share its source under the same licence and keep these credits.

## What this project brings together

Found nowhere else as one open project when it was written (search of 27 November 2026,
recorded in `STATO.md`):

- an ESP32-C6 that only listens and uses the ordinary devices of a home (router, smart
  plugs, cameras) as transmitters, one link per transmitter/receiver pair;
- making quiet devices transmit from the LAN with one UDP byte to the discard port, so
  they answer "port unreachable";
- a web portal with the real floor plan, a motion map over it, and a calibration done by
  walking through each room, which also records the signal of the phone in the walker's hand.

## Ideas and work this builds on

| What | Who |
|---|---|
| "Turbulence" of a frame (spread of the amplitude across sub-carriers) as a motion measure. Only the idea is used here, no code. | [ESPectre](https://github.com/francescopace/espectre), Francesco Pace |
| Sensing motion passively from the traffic of other devices in a home | Zhu et al., ["Et Tu Alexa? When Commodity WiFi Devices Turn into Adversarial Motion Sensors"](https://arxiv.org/abs/1810.10109), NDSS 2020 |
| Passive CSI capture on the ESP32 | [ESP32-CSI-Tool](https://github.com/StevenMHernandez/ESP32-CSI-Tool), Steven M. Hernandez; [esp-csi](https://github.com/espressif/esp-csi), Espressif |
| Eliciting transmissions from devices in order to sense with them | Abedi and Abari, ["Polite WiFi"](https://arxiv.org/abs/2301.00269); Origin Wireless; Cognitive Systems (patent US11018734B1, known prior art) |
| Imaging motion by projecting link measurements onto a map (radio tomographic imaging) | Wilson and Patwari, [RTI](https://span.ece.utah.edu/uploads/RTI.pdf) and [VRTI](https://arxiv.org/abs/0909.5417) |
| Recognising a place from recorded radio fingerprints, without a device on the person | Nuzzer, Pilot, MonoPHY |
| Locating a carried device by room from its signal | [ESPresense](https://github.com/ESPresense/ESPresense), [Bermuda](https://github.com/agittins/bermuda) (with Bluetooth) |

## Code from others

- Display panel settings (voltages, VCOM, gamma) in `firmware/csi-listener/main/display.c`:
  from the Waveshare ESP32-C6-LCD-1.47 example driver, Copyright Waveshare, Apache License 2.0.
- The 5×7 font of the display (`firmware/csi-listener/main/font5x7.h`) is the classic
  character-LCD glyph set found in many open drivers; it was written out by Claude and not
  copied from one named source.
- Built with ESP-IDF (Espressif, Apache-2.0) and the Rust crates listed in each `Cargo.toml`.
  Nearly all are MIT or Apache-2.0; `serialport` is MPL-2.0, and the fonts shipped with egui
  (Ubuntu, Hack, Noto Emoji, emoji-icon-font) are under the Ubuntu Font Licence, MIT and OFL.

## People

Idea, home, measurements and decisions: Daniele ([deddroid](https://github.com/deddroid)).
Code and documentation written with Claude (Anthropic).
