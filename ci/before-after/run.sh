#!/bin/bash
# The renderer of #159 at d87f759 against the same renderer with the one-pipeline patch.
set -euo pipefail
BASE=d87f75927dfc8342beb7b28834851377d907c435
LAB="$PWD/ci"; W="$RUNNER_TEMP/ba"; mkdir -p "$W/bin" "$W/frames"; S=native/rust-prototype/src
export CARGO_TARGET_DIR="$W/target"
for v in before after broken; do
  git worktree add -q --detach "$W/$v" $BASE; cd "$W/$v"
  if [ $v != before ]; then git apply "$LAB/startup-lab/one-pipeline.patch"; git diff --stat; fi
  if [ $v = after ]; then echo "AFTER $(git hash-object $S/gpu.rs $S/trefoil.wgsl $S/ribbon_picture_tests.rs | tr '\n' ' ')"; fi
  if [ $v = broken ]; then
    # Control: the compact draws lose their instance number.
    [ "$(grep -c '1\.\.2[,)]' $S/gpu.rs)" = 2 ]; perl -pi -e 's/1\.\.2([,)])/0..1$1/' $S/gpu.rs
  fi
  if [ $v = before ]; then cat "$LAB/before-after/dump.rs"; else grep -v '// BEFORE$' "$LAB/before-after/dump.rs"; fi >> $S/ribbon_picture_tests.rs
  cd native/rust-prototype
  exe=$(cargo +1.101.0 test --release --locked --bin math-saver-native --no-run --message-format=json 2>"$W/$v.log" | jq -r 'select(.executable != null and .profile.test) | .executable' | tail -1) || { grep -A12 '^error' "$W/$v.log" | head -80; exit 1; }
  [ -n "$exe" ] || { grep -A12 '^error' "$W/$v.log" | head -80; exit 1; }
  cp "$exe" "$W/bin/$v"; cd "$LAB/.."
done
shasum -a 256 "$W"/bin/*; df -h "$W" | tail -1
export BA_DIR="$W/frames"
draw() { echo "=== $1"; (cd "$W/before/native/rust-prototype"; time "$W/bin/$1" --exact gpu::ribbon_picture_tests::before_after --ignored --nocapture --test-threads=1 2>&1 | grep -aE -A6 '^BA |panicked|assertion|left:|right:|test result|RIBBON' | cut -c1-900); }
BA_WRITE=1 draw before
rc=0
for v in before after after broken; do draw $v || rc=1; done
exit $rc
