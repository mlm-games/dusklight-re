#!/usr/bin/env bash
set -uo pipefail
ROOT=/tmp/opencode/dusk-intro
mkdir -p $ROOT; rm -f $ROOT/*.png
BIN=/home/ymsr/Documents/Games/repame/dusklight-re/host/target/debug/dusklight-host
for t in 0.0 0.3 0.6 1.0 1.5 3.0; do
  env -u WAYLAND_DISPLAY -u XDG_SESSION_TYPE DISPLAY=:96 DUSK_INTRO_TIME=$t \
    DUSK_REMEMBER_WINDOW_SIZE=1 DUSK_WINDOW_SETTINGS=$ROOT/window.txt \
    DUSK_SCREEN=prelaunch DUSK_VERSION=UNKNOWN-VERSION DUSK_UPDATE_STATE=failed DUSK_DISC_STATUS=none \
    $BIN > $ROOT/host.log 2>&1 &
  P=$!
  printf '1280 720\n' > $ROOT/window.txt
  W=''
  for i in $(seq 1 100); do W=$(DISPLAY=:96 xdotool search --name 'Dusklight - Repose host' 2>/dev/null | tail -1); [[ -n $W ]] && break; sleep 0.1; done
  sleep 2
  DISPLAY=:96 xdotool windowmove $W 0 0
  sleep 2
  ffmpeg -y -loglevel error -f x11grab -video_size 1280x720 -i :96+0,0 -frames:v 1 $ROOT/t-$t.png
  kill -9 $P 2>/dev/null || true
  for p in $(pgrep -f '^/home/ymsr/Documents/Games/repame/dusklight-re/host/target/debug/dusklight-host$'); do kill -9 $p 2>/dev/null || true; done
  sleep 2
  echo -n "t=$t "
  identify -format 'mean=%[fx:mean]\n' $ROOT/t-$t.png
done
