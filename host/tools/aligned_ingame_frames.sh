#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-aligned-frames
DISPLAY_NUM=:96
DISC=${DISC:-/home/ymsr/Downloads/_archives/tp_extract/Legend of Zelda, The - Twilight Princess (Europe, Australia) (En,Fr,De,Es,It).rvz}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
FPS=5
mkdir -p "$ROOT"
rm -rf "$ROOT"/* 
mkdir -p "$ROOT/original-frames" "$ROOT/host-frames"
printf '1280 720\n' > "$ROOT/window.txt"
cleanup() {
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/build/paired-linux/dusklight$'); do kill -9 "$p" 2>/dev/null || true; done
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/target-real/debug/dusklight-host$'); do kill -9 "$p" 2>/dev/null || true; done
  sleep 2
}
trap cleanup EXIT
cleanup
record() {
  local name=$1 app=$2 region=$3 screen=$4
  local core_env=()
  local rate_log="$ROOT/$name-rate.log"
  if [[ $name == host ]]; then
    core_env=(DUSK_CORE_HIDDEN=1 DUSK_CORE_BACKEND=vulkan DUSK_DISC_PATH="$DISC"
      DUSK_CORE_RATE_LOG="$rate_log"
      DUSK_CORE_LIB=$TOOLS/../../build/paired-linux/libdusk_core_bridge.so)
    rate_log="$ROOT/$name-repose-rate.log"
  fi
  local start_ns
  start_ns=$(date +%s%N)
  ffmpeg -y -loglevel error -f x11grab -framerate $FPS -video_size 1280x720 \
    -i "$DISPLAY_NUM+$region" -t 30 "$ROOT/$name.mp4" &
  local rec=$!
  sleep 0.2
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
    VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
    DUSK_IGNORE_ABNORMAL_GAP=1 DUSK_IGNORE_PAUSE=1 DUSK_IGNORE_FOCUS=1 \
    "${core_env[@]}" DUSK_RATE_LOG="$rate_log" DUSK_REMEMBER_WINDOW_SIZE=1 \
    DUSK_WINDOW_SETTINGS="$ROOT/window.txt" DUSK_SCREEN=$screen \
    DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
    "$app" --backend vulkan --dvd "$DISC" --cvar game.enableTouchControls=true \
    --cvar video.rememberWindowSize=true --cvar video.lastWindowWidth=1280 \
    --cvar video.lastWindowHeight=720 \
    > "$ROOT/$name.log" 2>&1 &
  local pid=$!
  wait "$rec"
  echo "$start_ns" > "$ROOT/$name-start.txt"
  kill -9 "$pid" 2>/dev/null || true
  cleanup
  ffmpeg -y -loglevel error -i "$ROOT/$name.mp4" -fps_mode passthrough \
    "$ROOT/$name-frames/%03d.png"
}
record original "$TOOLS/../../build/paired-linux/dusklight" 640,0 prelaunch
record host "$TOOLS/../target-real/debug/dusklight-host" 0,0 game
python3 - "$ROOT" "$FPS" <<'PY'
import pathlib, re, subprocess, sys
root = pathlib.Path(sys.argv[1]); fps = int(sys.argv[2])
targets = (150, 300, 450)

def tick_times(name):
    rows=[]
    for line in (root/f'{name}-rate.log').read_text().splitlines():
        w=re.search(r'wall=([\d.]+)',line); s=re.search(r'sims=(\d+)',line)
        if w and s: rows.append((float(w.group(1)),int(s.group(1))))
    return rows

def frame_for(name, target):
    start = int((root/f'{name}-start.txt').read_text())/1e9
    cumulative = 0
    wall = None
    for w, sims in tick_times(name):
        cumulative += sims
        if cumulative >= target:
            wall = w - (cumulative-target)/max(1,sims)
            break
    if wall is None:
        return None, None
    index = max(1, round((wall - start)*fps)+1)
    path = root/f'{name}-frames/{index:03d}.png'
    return path if path.exists() else None, wall-start

for target in targets:
    a, ta = frame_for('original', target)
    b, tb = frame_for('host', target)
    if a and b:
        result = subprocess.run(['compare','-metric','RMSE',str(a),str(b),'null:'],
                                capture_output=True,text=True).stderr.strip()
        print(f'tick={target} original_t={ta:.2f}s host_t={tb:.2f}s RMSE={result}')
    else:
        print(f'tick={target} missing original={a} host={b}')
PY
