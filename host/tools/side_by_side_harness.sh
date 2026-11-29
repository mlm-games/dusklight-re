#!/usr/bin/env bash
set -uo pipefail

ROOT=/tmp/opencode/dusk-side-by-side
DISPLAY_NUM=:99
DISC=${DUSK_DISC_PATH:-$HOME/Downloads/tp_extract/Legend of Zelda, The - Twilight Princess (Europe, Australia) (En,Fr,De,Es,It).rvz}
ORIGINAL=${1:-/tmp/opencode/dusk-build/dusklight}
HOST=${2:-/home/ymsr/Documents/Games/repame/dusklight-re/host/target/debug/dusklight-host}
CORE=${3:-/tmp/opencode/dusk-build/libdusk_core_bridge.so}
mkdir -p "$ROOT"

stop_all() {
  pkill -f '^/tmp/opencode/dusk-build/dusklight' 2>/dev/null || true
  pkill -f '^/home/ymsr/Documents/Games/repame/dusklight-re/host/target/debug/dusklight-host$' 2>/dev/null || true
}
stop_all
sleep 1

env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM \
  "$ORIGINAL" --dvd "$DISC" \
  --cvar video.rememberWindowSize=true \
  --cvar video.lastWindowWidth=1024 \
  --cvar video.lastWindowHeight=576 \
  > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!

env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM \
  DUSK_HOST_HIDDEN=1 DUSK_SCREEN=game DUSK_CORE_LIB="$CORE" DUSK_DISC_PATH="$DISC" \
  DUSK_WINDOW_WIDTH=1280 DUSK_WINDOW_HEIGHT=720 \
  "$HOST" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$ORIGINAL_PID" "$HOST_PID" 2>/dev/null || true' EXIT

wait_window() {
  local pattern=$1
  for _ in $(seq 1 150); do
    local id
    id=$(DISPLAY=$DISPLAY_NUM xdotool search --name "$pattern" 2>/dev/null | tail -1 || true)
    if [[ -n $id ]]; then
      echo "$id"
      return 0
    fi
    sleep 0.2
  done
  return 1
}

ORIGINAL_WINDOW=$(wait_window '^Dusklight [0-9]') || { echo 'FAIL original window'; exit 1; }
HOST_WINDOW=$(wait_window 'Dusklight - Repose host') || { echo 'FAIL host window'; exit 1; }

DISPLAY=$DISPLAY_NUM xdotool windowmove "$ORIGINAL_WINDOW" 0 0
DISPLAY=$DISPLAY_NUM xdotool windowmove "$HOST_WINDOW" 1280 0
sleep 12

for label in original host; do
  if [[ $label == original ]]; then
    window=$ORIGINAL_WINDOW
  else
    window=$HOST_WINDOW
  fi
  DISPLAY=$DISPLAY_NUM import -window "$window" "$ROOT/$label.png" 2>/dev/null
  echo "$label window=$window size=$(DISPLAY=$DISPLAY_NUM xdotool getwindowgeometry "$window" | grep Geometry | awk '{print $2}')"
  echo "$label ocr:"
  DISPLAY=$DISPLAY_NUM tesseract "$ROOT/$label.png" stdout --psm 11 2>/dev/null | head -12
done

echo "original-log:"
tail -5 "$ROOT/original.log"
echo "host-log:"
tail -5 "$ROOT/host.log"
