#!/bin/bash
set -euo pipefail
image=$(realpath "$1")
version=$2
revision=$3
expected_binary_sha=$4
output=$(realpath "$5")
mkdir -p "$output"
cd "$output"
"$image" --appimage-extract-and-run --build-info "$output/build-info.txt"
printf 'v%s · Build %s\nSource revision: %s.\n' "$version" "${revision:0:8}" "$revision" | cmp - build-info.txt
"$image" --appimage-extract > extraction.log
binary=squashfs-root/usr/bin/math-saver-native
printf '%s  %s\n' "$expected_binary_sha" "$binary" | sha256sum --check
test "$(stat -c '%a' squashfs-root/AppRun)" = 755
test "$(stat -c '%a' "$binary")" = 755
test "$(stat -c '%a' squashfs-root/MathSaver.desktop)" = 644
test -z "$(find squashfs-root -type f \( -perm /6000 -o -perm /0002 \) -print)"
test "$(readlink squashfs-root/.DirIcon)" = mathsaver.svg
file "$image" "$binary" | tee file.txt
ldd "$binary" | tee ldd.txt
if grep -q 'not found' ldd.txt; then
    echo "Missing native dependency" >&2
    exit 1
else
    test "$?" -eq 1
fi
readelf --version-info "$binary" > elf-versions.txt
grep -o 'GLIBC_[0-9.]*' elf-versions.txt | sort -Vu | tail -1 | tee glibc-floor.txt
test -f squashfs-root/usr/share/doc/mathsaver/LICENSE.txt
test -f squashfs-root/usr/share/doc/mathsaver/APPIMAGE-RUNTIME-LICENSE.txt
test -d squashfs-root/usr/share/doc/mathsaver/licenses
# Explicitly select a host software Vulkan driver for this headless test only.
# Do not ship it or force it in AppRun.
lvp=$(find /usr/share/vulkan/icd.d -type f -name 'lvp_icd*.json' -print -quit)
test -n "$lvp"
export VK_DRIVER_FILES="$lvp"
export XDG_RUNTIME_DIR="$output/runtime"
mkdir -m 700 "$XDG_RUNTIME_DIR" "$output/profile"
"$image" --appimage-extract-and-run --backend auto --profile "$output/profile" --curve 'Christmas tree' --garland --capture-size 1280x720 --capture "$output/tree.ppm" 2>&1 | tee capture.log
grep -q 'Offscreen adapter:.*llvmpipe.*backend: Vulkan' capture.log
python3 - <<'PY'
from pathlib import Path
p = Path("tree.ppm").read_bytes()
header = b"P6\n1280 720\n255\n"
assert p.startswith(header) and len(p) == len(header) + 1280*720*3
pixels = p[len(header):]
assert sum(any(rgb) for rgb in zip(pixels[::3], pixels[1::3], pixels[2::3])) > 1000
PY
