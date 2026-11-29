#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-rate
DISPLAY_NUM=:96
ORIGINAL=${1:-$TOOLS/../../build/paired-linux/dusklight}
HOST=${2:-$TOOLS/../target/debug/dusklight-host}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -f "$ROOT"/*.log
for p in $(pgrep -f "^$ORIGINAL$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
for p in $(pgrep -f "^$HOST$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
sleep 1
printf '1280 720\n' > "$ROOT/window-settings.txt"
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
  VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
  DUSK_RATE_LOG="$ROOT/original-rate.log" \
  "$ORIGINAL" --backend vulkan --cvar backend.isoPath= \
  --cvar video.rememberWindowSize=true \
  --cvar video.lastWindowWidth=1280 --cvar video.lastWindowHeight=720 \
  > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM \
  DUSK_RATE_LOG="$ROOT/host-rate.log" DUSK_REMEMBER_WINDOW_SIZE=1 \
  DUSK_WINDOW_SETTINGS="$ROOT/window-settings.txt" DUSK_SCREEN=prelaunch \
  DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
  "$HOST" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$ORIGINAL_PID" "$HOST_PID" 2>/dev/null || true' EXIT
sleep 3
HOST_WINDOW=$(DISPLAY=$DISPLAY_NUM xdotool search --name 'Dusklight - Repose host' 2>/dev/null | tail -1 || true)
[[ -n ${HOST_WINDOW:-} ]] && DISPLAY=$DISPLAY_NUM xdotool windowfocus "$HOST_WINDOW"
sleep 13
echo "original rate:"
tail -8 "$ROOT/original-rate.log" 2>/dev/null || echo none
echo "host rate:"
tail -8 "$ROOT/host-rate.log" 2>/dev/null || echo none
