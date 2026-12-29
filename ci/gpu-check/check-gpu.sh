#!/usr/bin/env bash
# Same check for Linux (Vulkan) and macOS (Metal). See check-gpu.ps1.
set -u
cd "$(dirname "$0")"
api=vulkan; [ "$(uname)" = Darwin ] && api=metal
mkdir -p raw
say() { printf '%s\n' "$*" | tee -a results.txt; }
: > results.txt
say "MathSaver ribbon program check"
say "revision $(cat REVISION.txt)"
say "program sha256 $( (sha256sum trial-tests 2>/dev/null || shasum -a 256 trial-tests) | cut -d' ' -f1)"
say "system $(uname -srm)"
seen='|'; worst=0
for power in high low; do
  export WGPU_BACKEND=$api WGPU_POWER_PREF=$power
  file=raw/$api-$power-pictures.txt
  ./trial-tests automatic_camera_flights --nocapture --test-threads=1 > "$file" 2>&1
  line=$(grep -m1 'RIBBON adapter=AdapterInfo' "$file" | sed 's/.*AdapterInfo //')
  if [ -z "$line" ]; then say ""; say "== $api $power: no graphics card for this API"; continue; fi
  name=$(printf '%s' "$line" | sed -E 's/.*name: "([^"]*)".*/\1/')
  case "$seen" in *"|$name|"*) continue;; esac
  seen="$seen$name|"
  say ""
  if printf '%s' "$line" | grep -qE 'device_type: Cpu|llvmpipe|SwiftShader|Paravirtual|Virtual'; then
    say "== $line | NOT A PHYSICAL GRAPHICS CARD, does not count"
    [ $worst -lt 2 ] && worst=2
    [ "${CHECK_VIRTUAL:-0}" = 1 ] || continue
  else
    say "== $line | PHYSICAL"
  fi
  ./trial-tests ribbon_picture_tests:: --nocapture --test-threads=1 > "$file" 2>&1
  verdict=$?
  for pair in original_to_shared original_to_specialized shared_to_specialized; do
    say "PICTURES $pair $(grep PIXELS "$file" | grep -oE "$pair: Difference \{ lit: [0-9]+, max: [0-9]+, count: [0-9]+" | tr -d ',' |
      awk '{lit=$5; max=$7; n=$9; frames++; if(!n)same++; if(max>1||n*1000>lit*3)out++; if(max>worst)worst=max; s=lit?100*n/(lit*3):0; if(s>share)share=s}
           END{printf "frames %d, identical %d, outside the limit %d, largest difference %d/255, largest share %.4f%%",frames,same,out,worst,share}')"
  done
  grep '^test result' "$file" | while read -r l; do say "$l"; done
  if [ $verdict = 0 ]; then say "PICTURES PASSED (exit code 0)"; else say "PICTURES FAILED (exit code $verdict)"; [ $worst = 0 ] && worst=1; fi
  ./trial-tests specialized_ribbon_gpu_time --ignored --nocapture --test-threads=1 > "raw/$api-$power-time.txt" 2>&1 || say "GPU TIME failed"
  say "GPU TIME, shared -> specialized, off screen (not energy)"
  grep '^TIME ' "raw/$api-$power-time.txt" | while read -r l; do say "  $l"; done
done
echo; echo "Done. Please send results.txt. If something FAILED, also send the folder raw."
exit $worst
