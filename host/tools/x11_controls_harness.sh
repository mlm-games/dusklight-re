#!/usr/bin/env bash
set -uo pipefail

ROOT=/tmp/opencode/dusk-host-harness
BIN=${1:?usage: x11_controls_harness.sh /path/to/dusklight-host}
DISPLAY_NUM=:97
LOG=$ROOT/control.log
mkdir -p "$ROOT"
rm -f "$LOG"
for p in $(pgrep -f "^$BIN$" 2>/dev/null); do kill "$p" 2>/dev/null || true; done
sleep 1

if ! DISPLAY=$DISPLAY_NUM xdpyinfo >/dev/null 2>&1; then
  LD_LIBRARY_PATH=$(cd "$(dirname "$0")" && pwd)/vendor/nettle-root/usr/lib \
    $(cd "$(dirname "$0")" && pwd)/vendor/xvfb-root/usr/bin/Xvfb "$DISPLAY_NUM" -screen 0 1280x720x24 -nolisten tcp \
    > "$ROOT/xvfb.log" 2>&1 &
  sleep 2
fi

env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM DUSK_HOST_HIDDEN=1 DUSK_SCREEN=prelaunch \
  DUSK_CONTROL_LOG=$LOG DUSK_POINTER_LOG=1 DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed \
  DUSK_DISC_STATUS=unknown DUSK_DISC_DETAIL='Wii • EUR' \
  DUSK_WINDOW_WIDTH=1280 DUSK_WINDOW_HEIGHT=720 \
  "$BIN" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$HOST_PID" 2>/dev/null || true' EXIT

for _ in $(seq 1 100); do
  WINDOW=$(DISPLAY=$DISPLAY_NUM xdotool search --name 'Dusklight' | tail -1 || true)
  if [[ -n ${WINDOW:-} ]]; then
    break
  fi
  sleep 0.1
done
if [[ -z ${WINDOW:-} ]]; then
  echo 'FAIL no window'
  exit 1
fi

DISPLAY=$DISPLAY_NUM xdotool windowfocus "$WINDOW" 2>&1 || true
sleep 2

send_key() {
  DISPLAY=$DISPLAY_NUM xdotool keydown --clearmodifiers "$1"
  sleep 0.3
  DISPLAY=$DISPLAY_NUM xdotool keyup --clearmodifiers "$1"
  sleep 0.5
}

send_key Down
send_key Return
send_key Down
send_key Return
send_key Up
send_key space
send_key F1
send_key Escape
send_key Page_Down
send_key Page_Up
DISPLAY=$DISPLAY_NUM xdotool mousemove --sync 1100 235
sleep 0.8
DISPLAY=$DISPLAY_NUM xdotool mousedown --clearmodifiers 1
sleep 0.6
DISPLAY=$DISPLAY_NUM xdotool mouseup --clearmodifiers 1
sleep 0.8
DISPLAY=$DISPLAY_NUM xdotool mousemove --sync 1100 400
sleep 0.8
DISPLAY=$DISPLAY_NUM import -window "$WINDOW" "$ROOT/hover.png" 2>/dev/null

echo "window=$WINDOW"
echo "control-log:"
cat "$LOG" 2>/dev/null || echo "no events"
for event in focus confirm menu back click hover; do
  grep -q "^$event" "$LOG" && echo "event:$event=present" || echo "event:$event=MISSING"
done
echo "hover-play=$(DISPLAY=$DISPLAY_NUM convert "$ROOT/hover.png" -format '%[pixel:p{1100,235}]' info:)"
echo "hover-mods=$(DISPLAY=$DISPLAY_NUM convert "$ROOT/hover.png" -format '%[pixel:p{1100,400}]' info:)"
echo "host-log-tail:"
tail -3 "$ROOT/host.log"
