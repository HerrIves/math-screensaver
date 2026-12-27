#!/usr/bin/env bash
set -euo pipefail
test "$(id -u)" -eq 1001
test ! -S /var/run/docker.sock
test -w "$RUNNER_TOOL_CACHE"
[[ "${RUNNER_NAME:-}" =~ ^math-screensaver-perf-[0-9a-f]{32}$ ]]
[[ "${RUNNER_LABEL:-}" == "$RUNNER_NAME" ]]
if ! IFS= read -r token || [[ -z "$token" ]]; then
  echo "Missing short-lived registration token" >&2
  exit 2
fi
./config.sh --unattended --ephemeral --disableupdate \
  --url https://github.com/HerrIves/math-screensaver \
  --token "$token" --name "$RUNNER_NAME" \
  --labels "math-screensaver-performance,$RUNNER_LABEL" --work _work
unset token
exec ./run.sh </dev/null
