#!/bin/sh
# Sends a firmware image to a listener over the network (it must already run 0.5.0 or
# later and be joined to Wi-Fi). The listener writes it to its spare slot, restarts into
# it and goes back to the old one by itself if the new one does not join the network.
#
#   ./ota.sh [HOST] [IMAGE]     defaults: csi-listener.lan  ../build/csi-listener.bin
set -eu
HOST=${1:-csi-listener.lan}
IMAGE=${2:-$(dirname "$0")/../build/csi-listener.bin}
TOKEN_FILE="$HOME/.config/radar-wifi/listener-token"

[ -s "$TOKEN_FILE" ] || { echo "No token in $TOKEN_FILE: run provision.sh first." >&2; exit 1; }
[ -s "$IMAGE" ] || { echo "$IMAGE not found: build the firmware first (idf.py build)." >&2; exit 1; }

echo "Running now: $(curl -sf -m 5 "http://$HOST/status" || echo unreachable)"
# The token is read from the file by curl itself (-H @file), so it never appears in the
# process list.
HEADER=$(mktemp)
trap 'rm -f "$HEADER"' EXIT
printf 'X-Token: %s\n' "$(cat "$TOKEN_FILE")" > "$HEADER"
curl -f -m 120 -H @"$HEADER" -H 'Content-Type: application/octet-stream' \
    --data-binary @"$IMAGE" "http://$HOST/ota"
echo "Waiting for the restart..."
sleep 12
echo "Running now: $(curl -sf -m 5 "http://$HOST/status" || echo 'not answering yet')"
