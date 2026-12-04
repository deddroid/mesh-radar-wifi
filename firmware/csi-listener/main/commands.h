#pragma once

#include <stdbool.h>

// Commands sent to the listener, one per line (see docs/PROTOCOL.md):
//
//   NAME,<mac>,<name>         short device name for the display           (USB and network)
//   WIFI,<ssid>,<password>    join this network and restart; "WIFI," forgets it   (USB only)
//   WIFI2,<ssid>,<password>   second network, tried when the first fails; "WIFI2," (USB only)
//   TOKEN,<token>             secret network clients must show, then restart      (USB only)
//   REBOOT                    restart                                              (USB only)
//   SETUP                     open the set-up access point (see net.h)             (USB only)
//
// Settings can only be changed from the USB port: whoever can plug a cable in already
// owns the board. Unknown or malformed lines are ignored. `line` is modified.
void commands_handle(char *line, bool from_usb);
