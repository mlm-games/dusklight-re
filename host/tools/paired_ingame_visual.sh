#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-paired-visual
DISPLAY_NUM=:96
DISC=${DISC:-/home/ymsr/Downloads/_archives/tp_extract/Legend of Zelda, The - Twilight Princess (Europe, Australia) (En,Fr,De,Es,It).rvz}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -rf "$ROOT/original-frames" "$ROOT/host-frames" "$ROOT"/*.log "$ROOT"/*.mp4
mkdir -p "$ROOT/original-frames" "$ROOT/host-frames"
printf '1280 720\n' > "$ROOT/window.txt"
cleanup() {
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/build/paired-linux/dusklight$'); do kill -9 "$p" 2>/dev/null || true; done
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/target-real/debug/dusklight-host$'); do kill -9 "$p" 2>/dev/null || true; done
  sleep 2
}
trap cleanup EXIT
cleanup
find_window() {
  local include=$1 exclude=$2 pid=$3
  for _ in $(seq 1 300); do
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
capture_game() {
  local name=$1 app=$2 screen=$3
  local core_env=()
  if [[ $name == host ]]; then
    core_env=(DUSK_CORE_HIDDEN=1 DUSK_CORE_BACKEND=vulkan DUSK_DISC_PATH="$DISC" \
      DUSK_CORE_LIB=$TOOLS/../../build/paired-linux/libdusk_core_bridge.so)
  fi
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
    VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
    DUSK_IGNORE_ABNORMAL_GAP=1 DUSK_IGNORE_PAUSE=1 DUSK_IGNORE_FOCUS=1 \
    "${core_env[@]}" DUSK_RATE_LOG="$ROOT/$name-rate.log" DUSK_REMEMBER_WINDOW_SIZE=1 \
    DUSK_WINDOW_SETTINGS="$ROOT/window.txt" DUSK_SCREEN=$screen \
    DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
    "$app" --backend vulkan --dvd "$DISC" --cvar video.rememberWindowSize=true \
    --cvar video.lastWindowWidth=1280 --cvar video.lastWindowHeight=720 \
    > "$ROOT/$name.log" 2>&1 &
  local pid=$!
  local window
  window=$(find_window 'Dusklight' 'Repose host' "$pid") || window=$(find_window 'Repose host' '' "$pid") || return 1
  DISPLAY=$DISPLAY_NUM xdotool windowmove "$window" 0 0
  ffmpeg -y -loglevel error -f x11grab -framerate 2 -video_size 1280x720 \
    -window_id "$window" -i "$DISPLAY_NUM" -t 26 "$ROOT/$name.mp4"
  kill -9 "$pid" 2>/dev/null || true
  cleanup
  ffmpeg -y -loglevel error -i "$ROOT/$name.mp4" -fps_mode passthrough \
    "$ROOT/$name-frames/%03d.png"
}
capture_game original "$TOOLS/../../build/paired-linux/dusklight" prelaunch
capture_game host "$TOOLS/../target-real/debug/dusklight-host" game
python3 - "$ROOT" <<'PY'
import pathlib, re, sys
from PIL import Image
root = pathlib.Path(sys.argv[1])
def rate(name):
    rows=[]
    for line in (root/f'{name}-rate.log').read_text().splitlines():
        w=re.search(r'wall=([\d.]+)',line); s=re.search(r'sims=(\d+)',line)
        if w and s: rows.append((float(w.group(1)),int(s.group(1))))
    if not rows: return 0,0
    t0=rows[0][0]
    steady=[(w,s) for w,s in rows if 5 <= w-t0 <= 20]
    return len(rows), round(sum(s for _,s in steady)/max(0.001,steady[-1][0]-steady[0][0]),2)
for name in ('original','host'):
    frames, ticks = rate(name)
    print(f'{name}: rate_rows={frames} steady_ticks_per_sec={ticks}')
for second in (10, 15, 20):
    frame = second * 2 + 1
    a = root/f'original-frames/{frame:03d}.png'
    b = root/f'host-frames/{frame:03d}.png'
    if a.exists() and b.exists():
        import subprocess
        rmse = subprocess.run(['compare','-metric','RMSE',str(a),str(b),'null:'],
                              capture_output=True,text=True).stderr.strip()
        print(f'frame_t={second}s RMSE={rmse}')
    else:
        print(f'frame_t={second}s missing a={a.exists()} b={b.exists()}')
PY
