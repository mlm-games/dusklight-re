#!/usr/bin/env bash
set -uo pipefail
ROOT=/tmp/opencode/dusk-input-parity
DISPLAY_NUM=:96
TOOLS=$(cd "$(dirname "$0")" && pwd)
ORIGINAL=${1:-/home/ymsr/Documents/Games/repame/dusklight-re/build/paired-linux/dusklight}
HOST=${2:-$TOOLS/../target/debug/dusklight-host}
TOUCH_SO=$TOOLS/libinject_sdl_touch.so
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -f "$ROOT"/*.png "$ROOT"/*.log "$ROOT"/*.fifo "$ROOT"/host-control.log "$ROOT"/*-core.log
printf '1280 720\n' > "$ROOT/window-settings.txt"
mkfifo "$ROOT/original.fifo" "$ROOT/host.fifo" "$ROOT/pad.fifo"
MAP='030000005e040000a102000001000000,Xbox 360 pad,a:b0,b:b1,x:b2,y:b3,back:b8,start:b9,dpdown:b12,dpleft:b11,dpright:b13,dpup:b14,leftx:a0,lefty:a1,'
python3 "$TOOLS/virtual_gamepad.py" fifo "$ROOT/pad.fifo" > "$ROOT/pad-server.log" 2>&1 &
PAD_PID=$!
if ! DISPLAY=$DISPLAY_NUM xdpyinfo >/dev/null 2>&1; then
  LD_LIBRARY_PATH=$TOOLS/vendor/nettle-root/usr/lib \
    $TOOLS/vendor/xvfb-root/usr/bin/Xvfb "$DISPLAY_NUM" -screen 0 2560x720x24 -nolisten tcp \
    > "$ROOT/xvfb.log" 2>&1 &
  sleep 2
fi

stop_apps() {
  if [[ -n ${ORIGINAL_PID:-} ]]; then kill "$ORIGINAL_PID" 2>/dev/null || true; fi
  if [[ -n ${HOST_PID:-} ]]; then kill "$HOST_PID" 2>/dev/null || true; fi
  [[ -n ${ORIGINAL_PID:-} ]] && kill -9 "$ORIGINAL_PID" 2>/dev/null || true
  [[ -n ${HOST_PID:-} ]] && kill -9 "$HOST_PID" 2>/dev/null || true
  sleep 1
}
final_cleanup() {
  stop_apps
  if [[ -n ${PAD_PID:-} ]]; then kill -9 "$PAD_PID" 2>/dev/null || true; fi
}
trap final_cleanup EXIT

wait_window() {
  local include=$1 exclude=$2 owner_want=$3
  for _ in $(seq 1 200); do
    local id name owner
    for id in $(DISPLAY=$DISPLAY_NUM xdotool search --name "$include" 2>/dev/null || true); do
      name=$(DISPLAY=$DISPLAY_NUM xdotool getwindowname "$id" 2>/dev/null || true)
      [[ -z $name ]] && continue
      [[ -n $exclude && $name == *"$exclude"* ]] && continue
      owner=$(DISPLAY=$DISPLAY_NUM xprop -id "$id" _NET_WM_PID 2>/dev/null | sed -n 's/.*= //p')
      [[ -n $owner && $owner != "$owner_want" ]] && continue
      echo "$id"
      return 0
    done
    sleep 0.2
  done
  return 1
}

start_apps() {
  stop_apps
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
    VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
    SDL_GAMECONTROLLERCONFIG="$MAP" LD_PRELOAD="$TOUCH_SO" DUSK_SDL_TOUCH_FIFO="$ROOT/original.fifo" \
    DUSK_NAV_LOG="$ROOT/original-nav.log" DUSK_CORE_STATE_LOG="$ROOT/original-core.log" \
    "$ORIGINAL" --backend vulkan --cvar backend.isoPath= \
  --cvar video.rememberWindowSize=true \
    --cvar video.lastWindowWidth=1280 --cvar video.lastWindowHeight=720 \
    > "$ROOT/original.log" 2>&1 &
  ORIGINAL_PID=$!
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM DUSK_TOUCH_FIFO="$ROOT/host.fifo" \
    SDL_GAMECONTROLLERCONFIG="$MAP" \
    SDL_GAMECONTROLLERCONFIG='030000005e040000a102000001000000,Xbox 360 pad,a:b0,b:b1,back:b8,dpdown:b12,dpleft:b11,dpright:b10,dpup:b13,leftshoulder:b4,lefttrigger:a2,leftx:a0,lefty:a1,rightshoulder:b5,righttrigger:a5,rightx:a3,righty:a4,start:b7,x:b2,y:b3,' \
    DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS="$ROOT/window-settings.txt" \
    DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
    DUSK_SCREEN=prelaunch DUSK_CONTROL_LOG="$ROOT/host-control.log" \
    DUSK_CORE_STATE_LOG="$ROOT/host-core.log" \
    "$HOST" > "$ROOT/host.log" 2>&1 &
  HOST_PID=$!
  ORIGINAL_WINDOW=$(wait_window '^Dusklight ' 'Repose host' "$ORIGINAL_PID") || return 1
  HOST_WINDOW=$(wait_window 'Dusklight - Repose host' '' "$HOST_PID") || return 1
  sleep 8
  DISPLAY=$DISPLAY_NUM xdotool mousemove 10 10
}

write_fifo() {
  timeout 3 bash -c 'printf "%s\n" "$2" > "$1"' _ "$1" "$2" || true
}

mark() {
  printf '#%s\n' "$1" >> "$ROOT/original-nav.log"
  printf '#%s\n' "$1" >> "$ROOT/host-control.log"
  printf '#%s\n' "$1" >> "$ROOT/original-core.log"
  printf '#%s\n' "$1" >> "$ROOT/host-core.log"
}

inject_key() {
  local window duration=${2:-0.3}
  for window in "$ORIGINAL_WINDOW" "$HOST_WINDOW"; do
    DISPLAY=$DISPLAY_NUM xdotool windowactivate "$window" 2>/dev/null || true
    DISPLAY=$DISPLAY_NUM xdotool windowfocus "$window" 2>/dev/null || true
    DISPLAY=$DISPLAY_NUM xdotool windowraise "$window" 2>/dev/null || true
    DISPLAY=$DISPLAY_NUM xdotool keydown --clearmodifiers "$1"
    sleep "$duration"
    DISPLAY=$DISPLAY_NUM xdotool keyup --clearmodifiers "$1"
    sleep 0.5
  done
}

inject_pad() {
  local duration=${2:-0.3}
  DISPLAY=$DISPLAY_NUM xdotool windowfocus "$HOST_WINDOW" 2>/dev/null || true
  for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
    write_fifo "$fifo" "pad $1 1"
  done
  sleep "$duration"
  for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
    write_fifo "$fifo" "pad $1 0"
  done
  sleep 0.5
}

inject_axis() {
  DISPLAY=$DISPLAY_NUM xdotool windowfocus "$HOST_WINDOW" 2>/dev/null || true
  for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
    write_fifo "$fifo" "axis lefty 1"
  done
  sleep 0.4
  for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
    write_fifo "$fifo" "axis lefty 0"
  done
  sleep 0.5
}

inject_touch() {
  DISPLAY=$DISPLAY_NUM xdotool windowfocus "$HOST_WINDOW" 2>/dev/null || true
  for _ in 1 2 3; do
    for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
      write_fifo "$fifo" "$(printf 'd %d 0.1 0.1\nd %d 0.1 0.1\nd %d 0.1 0.1' 1 2 3)"
    done
    sleep 0.2
    for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
      write_fifo "$fifo" "$(printf 'u %d 0.1 0.1\nu %d 0.1 0.1\nu %d 0.1 0.1' 1 2 3)"
    done
    sleep 0.6
  done
}

capture() {
  DISPLAY=$DISPLAY_NUM xdotool windowraise "$ORIGINAL_WINDOW"
  sleep 0.4
  DISPLAY=$DISPLAY_NUM import -window "$ORIGINAL_WINDOW" "$ROOT/original-$1.png"
  DISPLAY=$DISPLAY_NUM xdotool windowraise "$HOST_WINDOW"
  sleep 0.4
  DISPLAY=$DISPLAY_NUM import -window "$HOST_WINDOW" "$ROOT/host-$1.png"
}

compare_state() {
  local rmse
  rmse=$(compare -metric RMSE "$ROOT/original-$1.png" "$ROOT/host-$1.png" null: 2>&1)
  echo "screenshot:$1 RMSE=$rmse"
  for f in original host; do
    tesseract "$ROOT/$f-$1.png" "$ROOT/$f-$1" -l afr --psm 11 2>/dev/null
    tr '[:lower:]' '[:upper:]' < "$ROOT/$f-$1.txt" | tr -cs '[:alnum:]' '\n' \
      | grep -v '^$' | sort -u > "$ROOT/$f-$1.tokens"
  done
  echo "ocr:$1 original=$(tr '\n' ' ' < "$ROOT/original-$1.tokens")"
  echo "ocr:$1 host=$(tr '\n' ' ' < "$ROOT/host-$1.tokens")"
}

inject_touch_tap() {
  DISPLAY=$DISPLAY_NUM xdotool windowfocus "$HOST_WINDOW" 2>/dev/null || true
  for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
    write_fifo "$fifo" "d 1 0.2 0.5"
  done
  sleep 0.25
  for fifo in "$ROOT/original.fifo" "$ROOT/host.fifo"; do
    write_fifo "$fifo" "u 1 0.2 0.5"
  done
  sleep 0.5
}

inject_real_pad() {
  DISPLAY=$DISPLAY_NUM xdotool windowfocus "$HOST_WINDOW" 2>/dev/null || true
  for _ in 1 2 3; do
    write_fifo "$ROOT/pad.fifo" "south 1"
    sleep 0.4
    write_fifo "$ROOT/pad.fifo" "south 0"
    sleep 0.6
  done
}

run_case() {
  local stage=$1 kind=$2 value=$3
  start_apps || { echo "FAIL_start_apps:$stage"; return 1; }
  mark "$stage"
  case $kind in
    key) inject_key "$value" ;;
    keyhold) inject_key "$value" 1.25 ;;
    pad) inject_pad "$value" ;;
    padhold) inject_pad "$value" 1.25 ;;
    axis) inject_axis ;;
    touch) inject_touch ;;
    realpad) inject_real_pad ;;
    touchtap) inject_touch_tap ;;
  esac
  case $stage in
    key_down|real_pad_south|touch_menu|touch_tap) capture "$stage"; compare_state "$stage" ;;
  esac
  echo "case:$stage injected"
}

run_case key_down key Down
run_case key_confirm key Return
run_case key_back key Escape
run_case pad_down pad dpdown
run_case pad_confirm pad south
run_case pad_back pad east
run_case pad_stick axis lefty
run_case key_menu key F1
run_case pad_menu pad select
run_case pad_z pad rightshoulder
run_case key_hold keyhold Down
run_case pad_hold padhold dpdown
run_case touch_menu touch tap
run_case real_pad_south realpad south
run_case touch_tap touchtap tap

echo "original-nav-log:"
cat "$ROOT/original-nav.log"
echo "host-control-log:"
cat "$ROOT/host-control.log"
python3 - "$ROOT" <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
key_actions = {91: 'focus', 93: 'focus', 87: 'focus', 86: 'focus',
               72: 'confirm', 1: 'confirm', 81: 'back', 107: 'menu'}
aliases = {'focus_down': 'focus', 'focus_up': 'focus', 'confirm': 'confirm',
           'menu': 'menu', 'back': 'back'}
stages = ('key_down', 'key_confirm', 'key_back', 'pad_down', 'pad_confirm',
          'pad_back', 'pad_stick', 'key_menu', 'pad_menu', 'touch_menu', 'real_pad_south', 'touch_tap', 'pad_z', 'key_hold', 'pad_hold')

def segment(path, stage):
    lines = path.read_text().splitlines()
    marker = f'#{stage}'
    if marker not in lines:
        return []
    after = lines[lines.index(marker) + 1:]
    for i, line in enumerate(after):
        if line.startswith('#'):
            return after[:i]
    return after

def dedupe(values):
    return [v for i, v in enumerate(values) if i == 0 or v != values[i - 1]]

results = []
for stage in stages:
    mapped = []
    original_lines = segment(root / 'original-nav.log', stage)
    for line in original_lines:
        if 'key_' in line:
            mapped.append(key_actions.get(int(line.split('key_')[1]), 'other'))
        elif line in aliases:
            mapped.append(aliases[line])
    host_mapped = [line.split()[0] for line in segment(root / 'host-control.log', stage)
                   if line.startswith(('focus', 'confirm', 'menu', 'back'))]
    is_hold = stage in ('key_hold', 'pad_hold')
    if is_hold and any(line in aliases for line in original_lines):
        mapped = [aliases[line] for line in original_lines if line in aliases]
    if not is_hold:
        mapped, host_mapped = dedupe(mapped), dedupe(host_mapped)
    orig_core = [line for line in segment(root / 'original-core.log', stage)
                 if line.startswith('buttons=')]
    host_core = [line for line in segment(root / 'host-core.log', stage)
                 if line.startswith('buttons=')]
    core_parity = orig_core == host_core
    minimum_actions = 2 if is_hold else 1
    parity = len(mapped) >= minimum_actions and mapped == host_mapped and core_parity
    results.append(parity)
    print(f'stage:{stage} original={mapped} host={host_mapped} parity={parity} '
          f'core_original={orig_core} core_host={host_core} core_parity={core_parity}')
print('ACTION_PARITY=' + ('true' if all(results) else 'false'))
sys.exit(not all(results))
PY
