#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-paused-state
DISPLAY_NUM=:96
DISC=${DISC:-/home/ymsr/Downloads/_archives/tp_extract/Legend of Zelda, The - Twilight Princess (Europe, Australia) (En,Fr,De,Es,It).rvz}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
FPS=2
mkdir -p "$ROOT"
rm -rf "$ROOT"/*
mkfifo "$ROOT/original.fifo" "$ROOT/host.fifo"
printf '1280 720\n' > "$ROOT/window.txt"
cleanup() {
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/build/paired-linux/dusklight$'); do kill -9 "$p" 2>/dev/null || true; done
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/target-real/debug/dusklight-host$'); do kill -9 "$p" 2>/dev/null || true; done
  sleep 2
}
trap cleanup EXIT
cleanup
write_fifo() { timeout 3 bash -c 'printf "%s\n" "$2" > "$1"' _ "$1" "$2" || true; }
run_one() {
  local name=$1 app=$2 fifo=$3 screen=$4
  local core_env=()
  local input_env=()
  local region=0,0
  if [[ $name == host ]]; then
    core_env=(DUSK_CORE_HIDDEN=1 DUSK_CORE_BACKEND=vulkan DUSK_DISC_PATH="$DISC"
      DUSK_CORE_LIB=$TOOLS/../../build/paired-linux/libdusk_core_bridge.so)
    input_env=(DUSK_TOUCH_FIFO=$fifo)
  else
    input_env=(LD_PRELOAD=$TOOLS/libinject_sdl_touch.so DUSK_SDL_TOUCH_FIFO=$fifo)
    region=640,0
  fi
  ffmpeg -y -loglevel error -f x11grab -framerate $FPS -video_size 1280x720 \
    -i "$DISPLAY_NUM+$region" -t 26 "$ROOT/$name.mp4" &
  local rec=$!
  sleep 0.2
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
    VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
    DUSK_IGNORE_ABNORMAL_GAP=1 DUSK_IGNORE_PAUSE=1 DUSK_IGNORE_FOCUS=1 \
    "${input_env[@]}" "${core_env[@]}" DUSK_RATE_LOG="$ROOT/$name-rate.log" \
    DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS="$ROOT/window.txt" \
    DUSK_SCREEN=$screen DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed \
    DUSK_DISC_STATUS=none "$app" --backend vulkan --dvd "$DISC" \
    --cvar video.rememberWindowSize=true --cvar video.lastWindowWidth=1280 \
    --cvar video.lastWindowHeight=720 > "$ROOT/$name.log" 2>&1 &
  local pid=$!
  sleep 14
  write_fifo "$fifo" "pad start 1"
  sleep 0.5
  write_fifo "$fifo" "pad start 0"
  sleep 5
  kill -9 "$pid" 2>/dev/null || true
  wait "$rec"
  cleanup
  ffmpeg -y -loglevel error -ss 19 -i "$ROOT/$name.mp4" -frames:v 1 -update 1 "$ROOT/$name.png"
}
run_one original "$TOOLS/../../build/paired-linux/dusklight" "$ROOT/original.fifo" prelaunch
run_one host "$TOOLS/../target-real/debug/dusklight-host" "$ROOT/host.fifo" game
compare -metric RMSE "$ROOT/original.png" "$ROOT/host.png" null: 2>&1
echo
identify -format '%f mean=%[fx:mean]\n' "$ROOT/original.png" "$ROOT/host.png"
