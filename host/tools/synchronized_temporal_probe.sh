#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-sync-temporal
DISPLAY_NUM=:96
ORIGINAL=${1:-$TOOLS/../../build/paired-linux/dusklight}
HOST=${2:-$TOOLS/../target/debug/dusklight-host}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -rf "$ROOT/original-frames" "$ROOT/host-frames" "$ROOT"/*.mp4
for p in $(pgrep -f "^$ORIGINAL$" 2>/dev/null); do kill -9 "$p" 2>/dev/null || true; done
for p in $(pgrep -f "^$HOST$" 2>/dev/null); do kill -9 "$p" 2>/dev/null || true; done
sleep 1
mkdir -p "$ROOT/original-frames" "$ROOT/host-frames"
printf '1280 720\n' > "$ROOT/window-settings.txt"
find_window() {
  local include=$1 exclude=$2 pid=$3
  for _ in $(seq 1 400); do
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
    sleep 0.025
  done
  return 1
}
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
  VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
  "$ORIGINAL" --backend vulkan --cvar backend.isoPath= \
  --cvar video.rememberWindowSize=true --cvar video.lastWindowWidth=1280 \
  --cvar video.lastWindowHeight=720 > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!
env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM \
  DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS="$ROOT/window-settings.txt" \
  DUSK_SCREEN=prelaunch DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed \
  DUSK_DISC_STATUS=none "$HOST" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
trap 'kill "$ORIGINAL_PID" "$HOST_PID" 2>/dev/null || true' EXIT
ORIGINAL_WINDOW=$(find_window '^Dusklight ' 'Repose host' "$ORIGINAL_PID") || exit 1
DISPLAY=$DISPLAY_NUM xdotool windowmove "$ORIGINAL_WINDOW" 1280 0
ffmpeg -y -loglevel error -f x11grab -framerate 10 -video_size 1280x720 \
  -window_id "$ORIGINAL_WINDOW" -i "$DISPLAY_NUM" -t 12 "$ROOT/original.mp4" &
ORIGINAL_REC=$!
HOST_WINDOW=$(find_window 'Dusklight - Repose host' '' "$HOST_PID") || exit 1
DISPLAY=$DISPLAY_NUM xdotool windowmove "$HOST_WINDOW" 0 0
ffmpeg -y -loglevel error -f x11grab -framerate 10 -video_size 1280x720 \
  -window_id "$HOST_WINDOW" -i "$DISPLAY_NUM" -t 12 "$ROOT/host.mp4" &
HOST_REC=$!
wait "$ORIGINAL_REC" "$HOST_REC"
ffmpeg -y -loglevel error -i "$ROOT/original.mp4" -fps_mode passthrough "$ROOT/original-frames/%03d.png"
ffmpeg -y -loglevel error -i "$ROOT/host.mp4" -fps_mode passthrough "$ROOT/host-frames/%03d.png"
python3 - "$ROOT" <<'PY'
import pathlib, sys
from PIL import Image
root = pathlib.Path(sys.argv[1])

def curve(directory):
    values = []
    for path in sorted(directory.glob('*.png')):
        im = Image.open(path).convert('RGB').resize((64, 36))
        values.append(sum(sum(p) / 3 for p in im.getdata()) / (64 * 36) / 255)
    return values

for name in ('original', 'host'):
    values = curve(root / f'{name}-frames')
    final = values[-1]
    first = next((i for i, v in enumerate(values) if v > final * 0.1), 0)
    t90 = next((i for i, v in enumerate(values) if v >= final * 0.9), len(values) - 1)
    print(f'{name}: frames={len(values)} first={first/10:.1f}s '
          f't90={(t90-first)/10:.1f}s final_mean={final:.3f}')
    print(f'{name}_curve=' + ','.join(f'{v:.3f}' for v in values[:16]))
PY
