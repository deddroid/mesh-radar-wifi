#!/bin/sh
# Gives the listener its Wi-Fi network and a secret token, through the USB port.
#
#   ./provision.sh [/dev/ttyACM0]         asks for the network name and password
#   ./provision.sh --forget [/dev/ttyACM0]  back to passive: the listener forgets the network
#
# The password goes straight from your keyboard to the listener: it is not shown, not
# saved on this PC and not passed on any command line. The token is created here once
# and kept in ~/.config/radar-wifi/listener-token (readable by you only); csi-view and
# tools/ota.sh show it to the listener.
#
# The network must be on 2.4 GHz. Close csi-view first: only one program can use the port.
set -eu

FORGET=no
if [ "${1:-}" = "--forget" ]; then
    FORGET=yes
    shift
fi
PORT=${1:-/dev/ttyACM0}
TOKEN_FILE="$HOME/.config/radar-wifi/listener-token"

if pgrep -x csi-view >/dev/null; then
    echo "csi-view is running and holds $PORT: close it and run this again." >&2
    exit 1
fi
[ -c "$PORT" ] || { echo "$PORT not found: is the listener plugged in?" >&2; exit 1; }

# Sends one command line; the listener saves it and restarts.
send() {
    stty -F "$PORT" 115200 raw -echo
    printf '%s\n' "$1" > "$PORT"
    sleep 4
    i=0
    while [ ! -c "$PORT" ] && [ $i -lt 20 ]; do sleep 0.5; i=$((i + 1)); done
}

if [ "$FORGET" = yes ]; then
    send "WIFI,"
    echo "Network forgotten: the listener is passive again."
    exit 0
fi

printf 'Network name (2.4 GHz): '
IFS= read -r SSID
case "$SSID" in
    "" | *,*) echo "The name cannot be empty or contain a comma." >&2; exit 1 ;;
esac
printf 'Password (not shown): '
if [ -t 0 ]; then stty -echo; fi
IFS= read -r PASSWORD || true
if [ -t 0 ]; then stty echo; fi
echo

if [ ! -s "$TOKEN_FILE" ]; then
    mkdir -p "$(dirname "$TOKEN_FILE")"
    (umask 077; head -c 24 /dev/urandom | base64 | tr -d '/+=\n' > "$TOKEN_FILE")
    echo "Token created in $TOKEN_FILE"
fi

send "TOKEN,$(cat "$TOKEN_FILE")"
send "WIFI,$SSID,$PASSWORD"
PASSWORD=

echo "Saved. Waiting up to 30 s for the listener to join $SSID..."
stty -F "$PORT" 115200 raw -echo
# NET,<ssid>,<ip or ->,<rssi>,<client>,<dropped>: an address in the third field means joined.
if LINE=$(timeout 30 grep -a -m1 '^NET,[^,]*,[0-9]' "$PORT"); then
    echo "Joined: address $(echo "$LINE" | cut -d, -f3), signal $(echo "$LINE" | cut -d, -f4) dBm."
    echo "csi-view can now use:  --port tcp://$(echo "$LINE" | cut -d, -f3)"
else
    echo "Not joined yet. Check the name and password (run this again), and that the" >&2
    echo "network is on 2.4 GHz. The listener keeps listening meanwhile." >&2
    exit 1
fi
