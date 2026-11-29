#!/usr/bin/env bash
set -uo pipefail
ROOT=/tmp/opencode/dusk-side-by-side
ORIGINAL=/tmp/opencode/dusk-build/dusklight
HOST=/home/ymsr/Documents/Games/repame/dusklight-re/host/target/debug/dusklight-host
CORE=/tmp/opencode/dusk-build/libdusk_core_bridge.so
mkdir -p "$ROOT"
rm -f "$ROOT/original.ppm" "$ROOT/original.png" "$ROOT/host.png"
for p in $(pgrep -f "^$ORIGINAL$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
for p in $(pgrep -f "^$HOST$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
sleep 1

env -u WAYLAND_DISPLAY DISPLAY=:0 DUSK_HOST_HIDDEN=1 DUSK_CAPTURE_PPM="$ROOT/original.ppm" \
  "$ORIGINAL" > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=:97 DUSK_CORE_LIB="$CORE" \
  DUSK_SCREEN=prelaunch DUSK_VERSION= DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
  DUSK_WINDOW_WIDTH=1280 DUSK_WINDOW_HEIGHT=720 \
  "$HOST" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$ORIGINAL_PID" "$HOST_PID" 2>/dev/null || true' EXIT

HOST_WINDOW=''
for _ in $(seq 1 150); do
  HOST_WINDOW=$(DISPLAY=:97 xdotool search --name 'Dusklight - Repose host' 2>/dev/null | tail -1 || true)
  [[ -n $HOST_WINDOW ]] && break
  sleep 0.2
done
[[ -n $HOST_WINDOW ]] || { echo 'FAIL host window'; exit 1; }
sleep 12
[[ -f $ROOT/original.ppm ]] || { echo 'FAIL original capture'; exit 1; }
convert "$ROOT/original.ppm" -resize 1280x720! "$ROOT/original.png"
DISPLAY=:97 import -window "$HOST_WINDOW" "$ROOT/host.png" 2>/dev/null
echo "original_pid=$ORIGINAL_PID host_pid=$HOST_PID host_window=$HOST_WINDOW isolated=true"
echo "original size=$(identify -format '%wx%h' "$ROOT/original.png")"
echo "host size=$(identify -format '%wx%h' "$ROOT/host.png")"
echo "RMSE=$(compare -metric RMSE "$ROOT/original.png" "$ROOT/host.png" null: 2>&1)"
echo "original mean=$(identify -format '%[fx:mean]' "$ROOT/original.png")"
echo "host mean=$(identify -format '%[fx:mean]' "$ROOT/host.png")"
