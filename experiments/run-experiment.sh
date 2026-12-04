#!/usr/bin/env bash
# Timed experiment: restarts csi-view recording to a file, pings one device at 10/s
# to make it transmit, and announces each phase with a desktop notification + sound.
# Usage: run-experiment.sh <name> <ping-ip> <phase-seconds> "<phase 1 text>" "<phase 2 text>" ...
set -euo pipefail
name=$1; ip=$2; secs=$3; shift 3
root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/recordings/$name.log"
phases="$root/recordings/$name.phases"
sound=/usr/share/sounds/freedesktop/stereo/bell.oga

for p in $(pgrep -x csi-view); do kill "$p"; done
sleep 1
(cd "$root" && nohup ./csi-view/target/release/csi-view --record "$out" --recordings-dir "$root/recordings" >/dev/null 2>&1 &)
sleep 3
ping -i 0.1 -q -w $(( secs * $# + 10 )) "$ip" >/dev/null 2>&1 &
ping_pid=$!

: > "$phases"
i=1
for text in "$@"; do
    echo "$(date +%s%3N) $i $text" >> "$phases"
    notify-send -u critical "Experiment: phase $i of $#" "$text ($secs s)"
    paplay "$sound" 2>/dev/null || true
    sleep "$secs"
    i=$((i + 1))
done
echo "$(date +%s%3N) end" >> "$phases"
notify-send -u critical "Experiment finished" "Thank you, you can come back to the PC"
paplay "$sound" 2>/dev/null || true
kill "$ping_pid" 2>/dev/null || true
echo "recorded $out"
