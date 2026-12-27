# Native MathSaver for macOS (draft)

MathSaver's active product is the shared **Rust + wgpu** renderer and UI for Windows, Linux and macOS. This directory is separate from the frozen Legacy `native/macos/` host. The original formulas, curve geometry, shader, antialiasing, effects (including Christmas Star), palettes and zoom/speed behavior remain shared with the existing Windows and Linux version.

## Build on the Mac (Apple Silicon M1/M2/M3/... or Intel)

**Build prerequisites only:** macOS 11 or later, official Apple Xcode Command Line Tools (`xcode-select --install`), and official [Rustup](https://rustup.rs/) with `rustup toolchain install 1.101.0 --profile minimal`. The finished app contains a native executable; Rust, Python, Xcode, WebKit and other runtimes are **not** required to run it. Do not fetch a macOS SDK from an unofficial source or disable Gatekeeper. An M2 MacBook Air should use native ARM64 Terminal, not Rosetta.

From the exact source checkout or source ZIP, inside `native/rust-prototype`:

```sh
./Build-Mac.command
```

This selects `aarch64-apple-darwin` on Apple Silicon and `x86_64-apple-darwin` on Intel. The script runs locked native tests, builds the full app, verifies architecture and system-only linked libraries, captures real Metal offscreen images in normal view and at Chase64, creates `MathSaver.app` and a ZIP with licenses, and verifies a local code signature. Results are in a unique folder under `~/Downloads/MathSaver-builds/` (set `MATHSAVER_BUILD_DIR` if desired). Existing bundles and installed software are not overwritten. Use `--smoke-window` to explicitly run the actual bundled native executable in a normal window for three seconds as a further smoke test. Build scratch is removed after success; set `MATHSAVER_KEEP_BUILD=1` to retain it for debugging.

**Run the standalone app:** open the locally built `MathSaver.app` in Finder. Finder/no-argument launch opens configuration (collection/editor; close it to reach Settings). This is intentional because a sandboxed ScreenSaverView host may not forward launch arguments. Explicit `--fullscreen` starts the approved full interactive view with formula display, palette, 3D projections, zoom, Track Point, Fade, diagnostics and three point effects. Windows/Linux defaults are unchanged. Esc closes the application and secondary black windows; F toggles figure-only, G changes camera. The existing CLI remains available from Terminal:

```sh
/path/to/MathSaver.app/Contents/MacOS/MathSaver --fullscreen
/path/to/MathSaver.app/Contents/MacOS/MathSaver --window
/path/to/MathSaver.app/Contents/MacOS/MathSaver --configure
```

Finder launch, mixed Retina / external displays, and complete keyboard/trackpad acceptance require an actual Mac. The native app uses the current macOS graphics backend through wgpu, and the script refuses a smoke image whose adapter is not Metal. Screen selection uses CoreGraphics display UUIDs and physical size when available, falling back to the existing pixel-area rule; an unavailable choice falls back to Auto without changing the saved key. Saved collection, formula, palette, speed, point effect and monitor selection are per-user local profile data, not uploaded (normally `~/Library/Application Support/io.HerrIves.MathSaver/`; startup errors in `last-error.txt`). The app does not change screen lock or authentication settings.

## Build the actual macOS system screen saver, separately

```sh
./Build-Mac.command --saver
```

This **also** builds `MathSaver.saver`, a real ScreenSaver.framework bundle with an Objective-C `MathSaverView` and the optional Rust staticlib. Its host supplies a native `CAMetalLayer`; the selected scene uses the same Rust `SceneGpu` and `Camera`, same shaders, FIFO presentation and precision. No web view, external process for rendering, CPU framebuffer readback, duplicate formula generator, extra frame cap or reduced resolution. Secondary displays stay black without a Metal surface; preview draws its own view. GPU resources are allocated on the host's visible start and released before the layer is destroyed on stop or a changed display selection. Global screen-parameter changes re-evaluate black/selected surviving views, while redundant same-target changes retain the renderer. Hidden/detached/not-visible views, and occluded non-preview windows, skip rendering entirely and suspend frame-rate callbacks; visibility recovery resumes at native refresh. Fatal initialization/frame failures stop the renderer rather than retrying every frame. The host owns keyboard, mouse, activation, dismissal and authentication; **no lock/password/power setting is altered**.

The system saver reads the same saved profile on startup and draws only the animated scene plus cosmic background (the OS controls input). The full interactive settings/editor, donation link, diagnostics and manual camera controls are in the standalone app. The system host's configuration sheet offers to open the installed MathSaver app on explicit click (Finder default is configuration even if the sandbox ignores launch arguments); if launch is unavailable, open the app directly. This split is deliberate: an OS saver is not an interactive window and must not intercept authentication. On current macOS the system host may run with constraints on profile or app-launch access; this must be verified on the target Mac, not assumed.

After an actual Mac build, the `.saver` is a native bundle ready for manual local testing: use Finder/System Settings to select it in Screen Saver. Nothing is installed automatically by the script. Keep the existing system lock/password behavior enabled. Verify preview, start/stop/restart, secondary display is black, screen choice, saved profile, sleep/resume, normal Apple lock and authentication; if the host refuses the experimental saver, do not bypass security, use the standalone app and report the exception.

## Signing and distribution

The default local ad-hoc signature is only for the locally built artifact; **not Developer ID signed/notarized distribution**. It is not proof of acceptance or a Gatekeeper exemption. Supply your own legitimate Developer ID Application certificate via `MATHSAVER_CODESIGN_IDENTITY` to sign for distribution, then use Apple's official notarization procedure and staple/verify the exact signed artifact before sharing. The script never submits code to Apple, acquires certificates, changes security policies or installs either bundle. `BUILD-INFO.json` inside each bundle records the exact source revision and **pre-sign** binary digest; the separate `SHA256SUMS.txt` records the resulting ZIP bytes after signing.

Official references: [Apple ScreenSaver](https://developer.apple.com/documentation/screensaver), [sandboxed NSWorkspace launch arguments](https://developer.apple.com/documentation/appkit/nsworkspace/openconfiguration/arguments), [global screen parameter changes](https://developer.apple.com/documentation/appkit/nsapplication/didchangescreenparametersnotification), [ScreenSaverView lifecycle](https://developer.apple.com/documentation/screensaver/screensaverview), [CAMetalLayer](https://developer.apple.com/documentation/quartzcore/cametallayer), [Bundle structures](https://developer.apple.com/go/?id=bundle-structure), [Apple notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution), [Rust Apple Darwin targets](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html).

## Verification boundaries

The Linux development host has no official Apple SDK or Mac desktop. Source and portable tests do not establish Mach-O linking, actual Apple Metal presentation, Finder launch, Apple ScreenSaverView host behavior, notarization, multi-display or physical lock acceptance. The optional `macos-saver` feature leaves the default Linux/Windows application path unaffected; both platforms remain first-class, with native system integrations separately tested. The Linux native bridge scene test uses actual Vulkan readback to compare its scene pass byte-for-byte against the existing renderer without UI, plus a shared-profile read-only test. `macos/test_packaging.py` verifies portable bundle layout/receipt/signing-input checks using a fake binary, not a forged Mach-O. The portable C lifecycle test covers surviving secondary selection after topology changes, no redundant reinitialization, fatal retry suppression, and the visibility/preview rules. The required same-baseline resource gate and real hardware Mac acceptance remain separate.
