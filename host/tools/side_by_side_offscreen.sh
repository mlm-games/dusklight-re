#!/usr/bin/env bash
set -uo pipefail
ROOT=/tmp/opencode/dusk-side-by-side
DISPLAY_NUM=:96
ORIGINAL=${1:-/home/ymsr/Documents/Games/repame/dusklight-re/build/paired-linux/dusklight}
HOST=${2:-/home/ymsr/Documents/Games/repame/dusklight-re/host/target/debug/dusklight-host}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -f "$ROOT/original.png" "$ROOT/host.png"
for p in $(pgrep -f "^$ORIGINAL$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
for p in $(pgrep -f "^$HOST$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
sleep 1
if ! DISPLAY=$DISPLAY_NUM xdpyinfo >/dev/null 2>&1; then
  LD_LIBRARY_PATH=$(cd "$(dirname "$0")" && pwd)/vendor/nettle-root/usr/lib \
    $(cd "$(dirname "$0")" && pwd)/vendor/xvfb-root/usr/bin/Xvfb "$DISPLAY_NUM" -screen 0 2560x720x24 -nolisten tcp \
    > "$ROOT/xvfb.log" 2>&1 &
  sleep 2
fi
printf '1280 720\n' > "$ROOT/window-settings.txt"
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
  VK_ICD_FILENAMES=$(cd "$(dirname "$0")" && pwd)/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
  "$ORIGINAL" --backend vulkan --cvar backend.isoPath= \
  --cvar video.rememberWindowSize=true \
  --cvar video.lastWindowWidth=1280 --cvar video.lastWindowHeight=720 \
  > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM DUSK_SCREEN=prelaunch \
  DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS="$ROOT/window-settings.txt" \
  DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
  "$HOST" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$ORIGINAL_PID" "$HOST_PID" 2>/dev/null || true' EXIT
wait_window() {
  local include=$1
  local exclude=$2
  for _ in $(seq 1 200); do
    local id name owner
    for id in $(DISPLAY=$DISPLAY_NUM xdotool search --name "$include" 2>/dev/null || true); do
      name=$(DISPLAY=$DISPLAY_NUM xdotool getwindowname "$id" 2>/dev/null || true)
      [[ -z $name ]] && continue
      [[ -n $exclude && $name == *"$exclude"* ]] && continue
      owner=$(DISPLAY=$DISPLAY_NUM xprop -id "$id" _NET_WM_PID 2>/dev/null | sed -n 's/.*= //p')
      if [[ -n $owner && $owner != "$3" ]]; then
        continue
      fi
      echo "$id"
      return 0
    done
    sleep 0.2
  done
  return 1
}
ORIGINAL_WINDOW=$(wait_window '^Dusklight ' 'Repose host' "$ORIGINAL_PID") || { echo FAIL_original_window; exit 1; }
HOST_WINDOW=$(wait_window 'Dusklight - Repose host' '' "$HOST_PID") || { echo FAIL_host_window; exit 1; }
sleep 14
echo "original_geom=$(DISPLAY=$DISPLAY_NUM xdotool getwindowgeometry "$ORIGINAL_WINDOW" | tr '\n' ' ')"
echo "host_geom=$(DISPLAY=$DISPLAY_NUM xdotool getwindowgeometry "$HOST_WINDOW" | tr '\n' ' ')"
echo "original_map=$(DISPLAY=$DISPLAY_NUM xwininfo -id "$ORIGINAL_WINDOW" | grep 'Map State' | tr -d ' ')"
echo "host_map=$(DISPLAY=$DISPLAY_NUM xwininfo -id "$HOST_WINDOW" | grep 'Map State' | tr -d ' ')"
echo "remembered_size=$(tr '\n' ' ' < "$ROOT/window-settings.txt")"
DISPLAY=$DISPLAY_NUM xdotool windowraise "$ORIGINAL_WINDOW"
sleep 1
DISPLAY=$DISPLAY_NUM import -window "$ORIGINAL_WINDOW" "$ROOT/original.png"
DISPLAY=$DISPLAY_NUM xdotool windowraise "$HOST_WINDOW"
sleep 1
DISPLAY=$DISPLAY_NUM import -window "$HOST_WINDOW" "$ROOT/host.png"
[[ -s $ROOT/original.png ]] || { echo FAIL_original_capture; exit 1; }
[[ -s $ROOT/host.png ]] || { echo FAIL_host_capture; exit 1; }
echo "original_window=$ORIGINAL_WINDOW host_window=$HOST_WINDOW same_display=$DISPLAY_NUM"
echo "original size=$(identify -format '%wx%h' "$ROOT/original.png")"
echo "host size=$(identify -format '%wx%h' "$ROOT/host.png")"
echo "RMSE=$(compare -metric RMSE "$ROOT/original.png" "$ROOT/host.png" null: 2>&1)"
echo "original mean=$(identify -format '%[fx:mean]' "$ROOT/original.png")"
echo "host mean=$(identify -format '%[fx:mean]' "$ROOT/host.png")"
for f in original host; do
  tesseract "$ROOT/$f.png" "$ROOT/$f" -l afr --psm 11 2>/dev/null
  tr '[:lower:]' '[:upper:]' < "$ROOT/$f.txt" | tr -cs '[:alnum:]' '\n' \
    | grep -v '^$' | sort -u > "$ROOT/$f.tokens"
done
echo "original OCR: $(tr '\n' ' ' < "$ROOT/original.tokens")"
echo "host OCR: $(tr '\n' ' ' < "$ROOT/host.tokens")"
expected='TWILIT REALM PRESENTS DISC IMAGE SETTINGS MODS VERSION UNKNOWN NO FAILED CHECK FOR UPDATES DEVICE ASSIGNED CONFIGURE PORT IN'
missing=''
for token in $expected; do
  grep -qx "$token" "$ROOT/original.tokens" || missing="$missing original:$token"
  grep -qx "$token" "$ROOT/host.tokens" || missing="$missing host:$token"
done
if [[ -n $missing ]]; then
  echo "OCR_MISSING:$missing"
else
  echo "OCR_TEXT_PARITY=true"
fi
echo "ocr_only_original=$(comm -23 "$ROOT/original.tokens" "$ROOT/host.tokens" | tr '\n' ' ')"
echo "ocr_only_host=$(comm -13 "$ROOT/original.tokens" "$ROOT/host.tokens" | tr '\n' ' ')"
