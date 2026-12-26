#!/bin/bash
set -eu
MATH_TEST=1 stdbuf -oL "$1" --window > "$RUNNER_TEMP/scene.log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for n in {1..30}; do
    kill -0 "$pid"
    if grep -q '^Loaded' "$RUNNER_TEMP/scene.log"; then break; fi
    sleep 1
done
grep -q '^Loaded' "$RUNNER_TEMP/scene.log"
id=$(xdotool search --name '^Math Screensaver$' | head -1)
xdotool windowfocus "$id"
sleep 3
import -window "$id" artifacts/linux.png
test "$(identify -format '%k' artifacts/linux.png)" -gt 20
xdotool key Escape
timeout 10 tail --pid="$pid" -f /dev/null
wait "$pid"
trap - EXIT
