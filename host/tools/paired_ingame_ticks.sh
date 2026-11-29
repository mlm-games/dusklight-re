#!/usr/bin/env bash
set -uo pipefail
TOOLS=$(cd "$(dirname "$0")" && pwd)
ROOT=/tmp/opencode/dusk-paired-ingame
DISPLAY_NUM=:96
DISC=${DISC:-/home/ymsr/Downloads/_archives/tp_extract/Legend of Zelda, The - Twilight Princess (Europe, Australia) (En,Fr,De,Es,It).rvz}
LVP=/home/ymsr/.local/share/flatpak/runtime/org.freedesktop.Platform.GL.default/x86_64/26.08/d7085a3efea0de5516128484a291d72d0c422de626af17ded180b74ec3ffe167/files/lib
mkdir -p "$ROOT"
rm -f "$ROOT"/*.log
cleanup() {
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/build/paired-linux/dusklight$'); do kill -9 "$p" 2>/dev/null || true; done
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/target-real/debug/dusklight-host$'); do kill -9 "$p" 2>/dev/null || true; done
  sleep 2
}
trap cleanup EXIT
cleanup
printf '1280 720\n' > "$ROOT/window.txt"

env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM LD_LIBRARY_PATH=$LVP \
  VK_ICD_FILENAMES=$TOOLS/lvp_icd.json DUSK_ALLOW_CPU_ADAPTER=1 \
  DUSK_IGNORE_ABNORMAL_GAP=1 DUSK_IGNORE_PAUSE=1 DUSK_RATE_LOG="$ROOT/original-rate.log" \
  "$TOOLS/../../build/paired-linux/dusklight" --backend vulkan --dvd "$DISC" \
  --cvar video.rememberWindowSize=true --cvar video.lastWindowWidth=1280 \
  --cvar video.lastWindowHeight=720 > "$ROOT/original.log" 2>&1 &
ORIGINAL_PID=$!
sleep 30
kill -9 "$ORIGINAL_PID" 2>/dev/null || true
cleanup

env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=$DISPLAY_NUM \
  DUSK_IGNORE_ABNORMAL_GAP=1 DUSK_IGNORE_PAUSE=1 DUSK_IGNORE_FOCUS=1 \
  DUSK_CORE_HIDDEN=1 DUSK_CORE_BACKEND=null DUSK_DISC_PATH="$DISC" \
  DUSK_CORE_LIB="$TOOLS/../../build/paired-linux/libdusk_core_bridge.so" \
  DUSK_RATE_LOG="$ROOT/host-rate.log" DUSK_REMEMBER_WINDOW_SIZE=1 \
  DUSK_WINDOW_SETTINGS="$ROOT/window.txt" DUSK_SCREEN=prelaunch \
  DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
  "$TOOLS/../target-real/debug/dusklight-host" > "$ROOT/host.log" 2>&1 &
HOST_PID=$!
sleep 30
kill -9 "$HOST_PID" 2>/dev/null || true

python3 - "$ROOT" <<'PY'
import collections, pathlib, re, sys
root = pathlib.Path(sys.argv[1])
def series(name):
    rows = []
    for line in (root / f'{name}-rate.log').read_text().splitlines():
        wall = re.search(r'wall=([\d.]+)', line)
        sims = re.search(r'sims=(\d+)', line)
        scale = re.search(r'scale=([\d.]+)', line)
        pauses = re.search(r'pauses=(\d+)', line)
        if wall and sims:
            rows.append((float(wall.group(1)), int(sims.group(1)),
                         float(scale.group(1)) if scale else 1.0,
                         int(pauses.group(1)) if pauses else 0))
    if not rows:
        return {}, 0, 1.0, 0
    t0 = rows[0][0]
    buckets = collections.defaultdict(int)
    for wall, sims, _, _ in rows:
        buckets[int(wall - t0) // 2] += sims
    steady = rows[4:-2]
    rate = sum(s for _, s, _, _ in steady) / max(0.001, steady[-1][0] - steady[0][0])
    return buckets, rate, rows[-1][2], rows[-1][3]
for name in ('original', 'host'):
    buckets, rate, scale, pauses = series(name)
    print(f'{name}: buckets2s={dict(sorted(buckets.items()))} steady_ticks_per_sec={rate:.2f} scale={scale:.3f} pauses={pauses}')
PY
