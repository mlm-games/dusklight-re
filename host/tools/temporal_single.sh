#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-temporal-single
APP=$1
REGION=$2
NAME=$3
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT/$NAME/frames"
rm -f "$ROOT/$NAME"/*.mp4 "$ROOT/$NAME"/frames/*.png
for p in $(pgrep -f "^$APP$" 2>/dev/null); do kill -9 "$p" 2>/dev/null || true; done
for i in $(seq 1 50); do
  [[ -z $(DISPLAY=:96 xdotool search --name Dusklight 2>/dev/null) ]] && break
  sleep 0.2
done
sleep 1
ffmpeg -y -loglevel error -f x11grab -framerate 10 -video_size 1280x720 \
  -i ":96+$REGION" -t 12 "$ROOT/$NAME/cap.mp4" &
REC=$!
sleep 0.3
if [[ $NAME == original ]]; then
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=:96 LD_LIBRARY_PATH=$LVP \
    VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
    "$APP" --backend vulkan --cvar backend.isoPath= \
    --cvar video.rememberWindowSize=true --cvar video.lastWindowWidth=1280 \
    --cvar video.lastWindowHeight=720 > "$ROOT/$NAME/app.log" 2>&1 &
else
  printf '1280 720\n' > "$ROOT/$NAME/window.txt"
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=:96 \
    DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS="$ROOT/$NAME/window.txt" \
    DUSK_SCREEN=prelaunch DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed \
    DUSK_DISC_STATUS=none "$APP" > "$ROOT/$NAME/app.log" 2>&1 &
fi
APP_PID=$!
wait "$REC"
kill -9 "$APP_PID" 2>/dev/null || true
ffmpeg -y -loglevel error -i "$ROOT/$NAME/cap.mp4" -fps_mode passthrough \
  "$ROOT/$NAME/frames/%03d.png"
python3 - "$ROOT/$NAME" <<'PY'
import pathlib, sys
from PIL import Image
root = pathlib.Path(sys.argv[1])
values = []
for path in sorted((root / 'frames').glob('*.png')):
    im = Image.open(path).convert('RGB').resize((64, 36))
    values.append(sum(sum(p) / 3 for p in im.getdata()) / (64 * 36) / 255)
final = values[-1]
first = next((i for i, v in enumerate(values) if v > 0.01), 0)
t90 = next((i for i, v in enumerate(values) if v >= final * 0.9), len(values) - 1)
print(f'{root.name}: first={first/10:.1f}s t90={(t90-first)/10:.1f}s final={final:.3f}')
print(f'{root.name}_curve=' + ','.join(f'{v:.3f}' for v in values[first:first+18]))
PY
