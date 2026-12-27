# R46 verification receipt (draft)

Base runtime: integrated native Rust at `1eb7316592bfae81449e2aa7cbabc74c63a6d67c`; subsequent CI-only, Legacy-freeze and local-runner corrections in main (`25d22cb767d2bcabc89abdaf2a41c39a540bf783`), not modified here. Build host: Linux x86-64 Debian 13, Rust `1.101.0 (4fe83d837 2026-12-22)`, signed Debian Mesa 25.0.7 software Vulkan llvmpipe (LLVM 19.1.7), four-core affinity. No Mac hardware, official Apple SDK, Xcode or macOS shell connected.

| Check | Result |
|---|---|
| `cargo fmt --check` | Pass |
| `cargo test --locked --offline --release --bin math-saver-native -- --test-threads=1` | 99 passed, 1 optional benchmark ignored (includes macOS Finder default/explicit launch and legacy display keys) |
| `cargo build --locked --offline --release --bin math-saver-native` | Linux native release pass |
| Linux actual matched captures, prior integrated executable vs current default executable | 51/51 byte-identical native PPM frames: all eight figures 1×/16×/64×, all three point effects in FHD motion, settings/tour/F |
| `cargo test --locked --offline --release --lib --features macos-saver saver_scene::tests -- --test-threads=1` | 2 passed: shared-scene actual Vulkan 3 frames pixel-exact to existing renderer without UI; profile/selection read, no writes |
| `cargo rustc --locked --offline --release --lib --features macos-saver --crate-type staticlib -- --print native-static-libs` | Linux command verified; not a macOS staticlib |
| `python3 -B -m unittest discover -s macos -p test_packaging.py` | 3 passed (portable fake-binary bundle structures, receipts/licenses, safe link flags) |
| `cc -std=c11 -Wall -Wextra -Werror macos/test_lifecycle.c` and actual test execution | Pass: surviving black view reselects on topology change, unchanged target is not recreated, failed attempt no retry, hidden/detached/occluded full view skips drawing; preview visibility rules and restart. Portable decision logic only, no claim of actual Mac event delivery. |
| `bash -n Build-Mac.command`; run on Linux | Syntax pass; correctly refuses Linux (exit 2) |
| Official Rust `aarch64-apple-darwin` std target and dependency fetch | Pass; no third-party SDK |
| `rustc --target aarch64-apple-darwin --crate-type lib --emit metadata src/macos_display.rs` | Type metadata pass, not framework linking |
| `cargo check --locked --offline --target aarch64-apple-darwin --lib --features macos-saver` | **Blocked** in dependency `objc_exception` compiling `exception.m`: Linux GCC rejects `-arch arm64` and `-mmacosx-version-min=11.0`. No official Apple SDK available. No unsupported cross-build attempted. |
| Check collection / same-baseline resource gate | Existing workflow updated only to include the portable regression tests; hosted checks and physical hardware acceptance remain separate. No manual paid Mac CI. |

Renderer identity unchanged: `gpu.rs` Git blob `ad52a4aa64fc7b806b94adf33dfb1d3f8de8f57c`, `camera.rs` `a8e565eb762cae347e24ffa95f920ecfc7f04a95`, `trefoil.wgsl` `9d2bdcfd90b4f98caa90dd4627211473f55d9e1b`, `app.rs` `03d3490049f7e880dae7c05043d20039d5794d85`. The Linux reference executable SHA-256 `c5bf0891d4aa07fa839fe6d53b7005383b340f8014559fff7ba9f80e6f061abc`; candidate executable `ee0cdee39a52c5615334631604cbb726439efd1adc5bcdc7a0f914bbb960b37e`. The platform-specific bridge is absent from the default app feature set. Pixel parity is not a measured resource pass; no physical GPU or refresh-rate claim.

**Open on actual Mac:** run `Build-Mac.command --saver --smoke-window` using official Apple SDK. Verify both signed local bundles and Mach-O architecture/dependencies, actual Metal capture, Finder app entry point, actual ScreenSaverView preview/start/stop/restart, configurations/profile access (including current macOS host sandbox), one display / black secondary and unplug/reselection of surviving view, redundant topology events, occlusion/visibility recovery and Retina changes, actual default frame cadence, Mac CPU/GPU resource use, system input dismissal and normal password/lock behavior. Local ad-hoc signature is not Developer ID notarization. Do not distribute or call the `.saver` ready until actual Mac acceptance. Windows and Linux remain supported; no frozen Legacy runtime files changed.
