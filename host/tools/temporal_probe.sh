#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-temporal
DISPLAY_NUM=:96
ORIGINAL=${1:-$TOOLS/../../build/paired-linux/dusklight}
HOST=${2:-$TOOLS/../target/debug/dusklight-host}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -f "$ROOT"/*.png
printf '1280 720\n' > "$ROOT/window-settings.txt"
find_window() {
  local include=$1 exclude=$2 pid=$3
  for _ in $(seq 1 200); do
    local id name owner
    for id in $(DISPLAY=$DISPLAY_NUM xdotool search --name "$include" 2>/dev/null || true); do
      name=$(DISPLAY=$DISPLAY_NUM xdotool getwindowname "$id" 2>/dev/null || true)
      [[ -z $name ]] && continue
      [[ -n $exclude && $name == *"$exclude"* ]] && continue
      owner=$(DISPLAY=$DISPLAY_NUM xprop -id "$id" _NET_WM_PID 2>/dev/null | sed -n 's/.*= //p')
      [[ -n $owner && $owner != "$pid" ]] && continue
      echo "$id"
      return 0
    done
    sleep 0.1
  done
  return 1
}
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
  VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
  "$ORIGINAL" --backend vulkan --cvar backend.isoPath= \
  --cvar video.rememberWindowSize=true \
  --cvar video.lastWindowWidth=1280 --cvar video.lastWindowHeight=720 \
  > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM \
  DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS="$ROOT/window-settings.txt" \
  DUSK_SCREEN=prelaunch DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed \
  DUSK_DISC_STATUS=none "$HOST" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$ORIGINAL_PID" "$HOST_PID" 2>/dev/null || true' EXIT
ORIGINAL_WINDOW=$(find_window '^Dusklight ' 'Repose host' "$ORIGINAL_PID") || exit 1
HOST_WINDOW=$(find_window 'Dusklight - Repose host' '' "$HOST_PID") || exit 1
DISPLAY=$DISPLAY_NUM xdotool windowmove "$ORIGINAL_WINDOW" 1280 0
DISPLAY=$DISPLAY_NUM xdotool windowmove "$HOST_WINDOW" 0 0
START=$(date +%s%N)
for i in $(seq 0 10); do
  ffmpeg -y -loglevel error -f x11grab -video_size 1280x720 \
    -i "$DISPLAY_NUM+1280,0" -frames:v 1 "$ROOT/original-$i.png"
  ffmpeg -y -loglevel error -f x11grab -video_size 1280x720 \
    -i "$DISPLAY_NUM+0,0" -frames:v 1 "$ROOT/host-$i.png"
  NOW=$(date +%s%N)
  ELAPSED=$(( (NOW - START) / 1000000 ))
  RMSE=$(compare -metric RMSE "$ROOT/original-$i.png" "$ROOT/host-$i.png" null: 2>&1)
  printf 't=%4dms RMSE=%s\n' "$ELAPSED" "$RMSE"
  sleep 0.5
done
