#!/bin/bash
# Build on an actual Mac using Apple's SDK and the exact reviewed Rust toolchain.
# No installs, sudo, Gatekeeper changes, network publication or automatic launch.
set -euo pipefail
cd "$(dirname "$0")"
root="$PWD"
if [[ "$(uname -s)" != Darwin ]]; then
    printf '%s\n' 'Build-Mac.command requires macOS and the official Apple SDK. It does not cross-build on Linux/Windows.' >&2
    exit 2
fi
saver=0
window_smoke=0
while (( $# )); do
    case "$1" in
        --saver) saver=1 ;;
        --smoke-window) window_smoke=1 ;;
        --help) printf '%s\n' 'Usage: ./Build-Mac.command [--saver] [--smoke-window]'; exit 0 ;;
        *) printf 'Unknown option: %s\n' "$1" >&2; exit 2 ;;
    esac
    shift
done
case "$(uname -m)" in
    arm64) arch=arm64; target=aarch64-apple-darwin ;;
    x86_64) arch=x86_64; target=x86_64-apple-darwin ;;
    *) printf '%s\n' 'Unsupported macOS architecture.' >&2; exit 2 ;;
esac
# If invoked by a Rosetta terminal on Apple Silicon, do not silently make Intel code.
if [[ "$arch" = x86_64 ]] && [[ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" = 1 ]]; then
    printf '%s\n' 'Run from native Apple Silicon Terminal (not Rosetta) to build the arm64 app.' >&2; exit 2
fi
export MACOSX_DEPLOYMENT_TARGET=11.0
sdk="$(xcrun --sdk macosx --show-sdk-path)"
export SDKROOT="$sdk"
[[ -d "$sdk" ]] || { printf '%s\n' 'Install official Apple Xcode Command Line Tools first (xcode-select --install).' >&2; exit 2; }
xcrun --sdk macosx --find clang >/dev/null
command -v rustup >/dev/null || { printf '%s\n' 'Install official Rust via https://rustup.rs/ and rustup toolchain install 1.101.0 --profile minimal.' >&2; exit 2; }
version="$(rustup run 1.101.0 rustc --version)"
[[ "$version" = 'rustc 1.101.0 '* ]] || { printf '%s\n' 'Exact Rust 1.101.0 is required.' >&2; exit 2; }
repo_root="$(cd "$root/../.." && pwd -P)"
if [[ -f "$root/SOURCE-REVISION" ]]; then
    revision="$(cat "$root/SOURCE-REVISION")"
    [[ -f "$root/SOURCE-SHA256SUMS" ]] || { printf '%s\n' 'Source receipt missing.' >&2; exit 2; }
    (cd "$repo_root"; shasum -a 256 -c "$root/SOURCE-SHA256SUMS")
elif [[ "$(git rev-parse --show-toplevel 2>/dev/null || true)" = "$repo_root" ]]; then
    revision="$(git rev-parse HEAD)"
    if [[ -n "$(git status --porcelain --untracked-files=no)" || -n "$(git ls-files --others --exclude-standard -- "$repo_root/native/rust-prototype/src" "$repo_root/native/rust-prototype/collections" "$repo_root/native/rust-prototype/macos" "$repo_root/collections")" ]]; then
        printf '%s\n' 'Source changes present; commit the desired revision before packaging.' >&2; exit 2
    fi
else
    printf '%s\n' 'Use an exact Git checkout or the provided source ZIP.' >&2; exit 2
fi
[[ "$revision" =~ ^[0-9a-f]{40}$ ]] || { printf '%s\n' 'Invalid source revision.' >&2; exit 2; }
/usr/bin/python3 -c 'import sys; assert sys.version_info >= (3,8)' || { printf '%s\n' 'Apple Python 3.8+ required for local packaging only.' >&2; exit 2; }
# Unique staging result; never overwrite installed apps or screen savers.
build_dir="${MATHSAVER_BUILD_DIR:-$HOME/Downloads/MathSaver-builds}"
mkdir -p "$build_dir"
out="$(mktemp -d "$build_dir/MathSaver-$arch-XXXXXXXX")"
export CARGO_TARGET_DIR="$out/target"
receipt="$out/receipts"
mkdir -p "$receipt"
trap 'printf "Build stopped. Logs and any incomplete artifacts remain in %s\n" "$out" >&2' ERR
/usr/bin/python3 -B -m unittest discover -s macos -p test_packaging.py 2>&1 | tee "$receipt/package-tests.log"
xcrun --sdk macosx clang -std=c11 -Wall -Wextra -Werror macos/test_lifecycle.c -o "$receipt/test-lifecycle"
"$receipt/test-lifecycle"
cargo +1.101.0 test --locked --release --target "$target" --bin math-saver-native -- --test-threads=1 2>&1 | tee "$receipt/native-tests.log"
cargo +1.101.0 build --locked --release --target "$target" --bin math-saver-native 2>&1 | tee "$receipt/app-build.log"
bin="$CARGO_TARGET_DIR/$target/release/math-saver-native"
verify_macho() {
    local binary="$1"
    [[ "$(lipo -archs "$binary")" = "$arch" ]]
    otool -L "$binary" | tee "$receipt/$(basename "$binary")-dependencies.txt"
    # Only Apple system libraries/frameworks; no runtime installation dependencies.
    otool -L "$binary" | tail -n +2 | awk '{print $1}' | while IFS= read -r dep; do
        case "$dep" in /System/Library/*|/usr/lib/*) ;; *) printf 'Unexpected dependency: %s\n' "$dep" >&2; exit 1 ;; esac
    done
}
verify_macho "$bin"
# Offscreen native Metal smoke at real resolution, with a temporary profile.
"$bin" --profile "$receipt/smoke-profile" --curve 'Christmas tree' --garland --capture-size 1920x1080 --capture "$receipt/tree-metal.ppm" 2>&1 | tee "$receipt/metal-smoke.log"
grep -qi 'Metal' "$receipt/metal-smoke.log"
[[ -s "$receipt/tree-metal.ppm" ]]
"$bin" --profile "$receipt/smoke-profile" --curve 'Christmas tree' --garland --chase --capture-zoom 64 --capture-size 1920x1080 --capture "$receipt/tree-chase64-metal.ppm" 2>&1 | tee "$receipt/metal-chase64.log"
grep -qi 'Metal' "$receipt/metal-chase64.log"
[[ -s "$receipt/tree-chase64-metal.ppm" ]]
cargo +1.101.0 metadata --locked --format-version 1 --filter-platform "$target" > "$receipt/cargo-metadata.json"
app="$out/MathSaver.app"
/usr/bin/python3 macos/package_macos.py --kind app --binary "$bin" --output "$app" --metadata "$receipt/cargo-metadata.json" --revision "$revision" --target "$target" --toolchain "$version"
identity="${MATHSAVER_CODESIGN_IDENTITY:--}"
sign_bundle() {
    if [[ "$identity" = - ]]; then
        codesign --force --sign - --timestamp=none "$1"
    else
        codesign --force --options runtime --timestamp --sign "$identity" "$1"
    fi
    codesign --verify --deep --strict --verbose=2 "$1"
    plutil -lint "$1/Contents/Info.plist"
}
sign_bundle "$app"
verify_macho "$app/Contents/MacOS/MathSaver"
ditto -c -k --sequesterRsrc --keepParent "$app" "$out/MathSaver-$arch.app.zip"
if (( window_smoke )); then
    "$app/Contents/MacOS/MathSaver" --profile "$receipt/window-profile" --window --seconds 3 2>&1 | tee "$receipt/window-smoke.log"
fi
if (( saver )); then
    cargo +1.101.0 test --locked --release --target "$target" --lib --features macos-saver saver_scene::tests -- --test-threads=1 2>&1 | tee "$receipt/saver-shared-tests.log"
    # Build optional Rust staticlib, preserving rustc's official native link flags.
    cargo +1.101.0 rustc --locked --release --target "$target" --lib --features macos-saver --crate-type staticlib -- --print native-static-libs 2>&1 | tee "$receipt/saver-static-build.log"
    lib="$CARGO_TARGET_DIR/$target/release/libmath_saver_native.a"
    [[ -s "$lib" ]]
    saverbin="$out/MathSaverSaver"
    /usr/bin/python3 macos/link_saver.py --sdk "$sdk" --arch "$arch" --deployment-target "$MACOSX_DEPLOYMENT_TARGET" --source "$root/macos/MathSaverView.m" --library "$lib" --link-log "$receipt/saver-static-build.log" --output "$saverbin"
    verify_macho "$saverbin"
    saverbundle="$out/MathSaver.saver"
    /usr/bin/python3 macos/package_macos.py --kind saver --binary "$saverbin" --output "$saverbundle" --metadata "$receipt/cargo-metadata.json" --revision "$revision" --target "$target" --toolchain "$version"
    sign_bundle "$saverbundle"
    ditto -c -k --sequesterRsrc --keepParent "$saverbundle" "$out/MathSaver-$arch.saver.zip"
fi
(cd "$out"; shasum -a 256 ./*.zip > SHA256SUMS.txt)
if [[ "${MATHSAVER_KEEP_BUILD:-0}" != 1 ]]; then
    rm -rf "$out/target" # unique build scratch created by this invocation only
fi
printf 'Built locally: %s\n' "$out"
if [[ "$identity" = - ]]; then printf '%s\n' 'Local ad-hoc signing only, not Developer ID notarized. Do not bypass macOS protection.'; fi
printf '%s\n' 'Actual macOS Screen Saver host/configuration/multiple-display acceptance is a separate manual test. Nothing installed.'
