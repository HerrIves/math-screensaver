#!/usr/bin/env bash
set -euo pipefail
test "$(id -u)" -eq 1001
test ! -S /var/run/docker.sock
test -w "$RUNNER_TOOL_CACHE"
[[ "${RUNNER_NAME:-}" =~ ^math-screensaver-perf-[0-9a-f]{32}$ ]]
[[ "${RUNNER_LABEL:-}" == "$RUNNER_NAME" ]]
IFS= read -r token
test -n "$token"
./config.sh --unattended --ephemeral --disableupdate \
  --url https://github.com/HerrIves/math-screensaver \
  --token "$token" --name "$RUNNER_NAME" \
  --labels "math-screensaver-performance,$RUNNER_LABEL" --work _work
unset token
exec ./run.sh </dev/null
