# MathSaver — native GPU pilot (Rust)

This experiment is independent of the existing HTML/WebGL and native hosts. It is an interactive standalone viewer, **not an installable Windows .scr or replacement for any screen lock**.

## Try on Windows 10/11 x64

Extract the Windows ZIP into a folder, then double-click `math-saver-native.exe` (unsigned test binary). The viewer opens fullscreen; Esc exits, F follows the point at higher zoom, +/- zooms. Do not select it as a system screensaver. For timing and a smaller window, in PowerShell:

    .\math-saver-native.exe --window --seconds 30
    .\math-saver-native.exe --window --follow --seconds 30

The program prints the graphics adapter and actual presented frame count. GPU support and a working OS graphics driver are still needed. It has no .NET or browser runtime dependency. It uses standard Windows system DLLs, including d3dcompiler_47, OpenGL/Win32 and the Universal CRT. There is no separate runtime install planned on a normally updated Windows 10/11 machine.

## Build from this directory

Install stable Rust on the **development** machine, not on the end-user machine. On Windows with the standard MSVC Cargo toolchain, first install the Visual Studio C++ Build Tools and Windows SDK. On Linux/macOS, install the normal build toolchain and, if necessary, Linux graphics/display development libraries.

    cargo test --locked
    cargo build --locked --release
    cargo run --locked --release -- --window --seconds 10

For Linux, winit and wgpu themselves are compiled into the binary but system X11/Wayland, GPU drivers and standard libraries are still required. On macOS, Metal and system window libraries are expected; real OS testing is pending. A platform-specific screen-saver embed/lock lifecycle is explicitly out of scope.

The scene uses the existing trefoil formula. Three glowing revolutions taper smoothly, gold glow and the head are generated procedurally on the GPU; only a small uniform block is updated per frame, one draw call; no geometry uploads or browser. Rendering is capped at 30 fps and suspended when occlusion is reported or the surface is zero-size. The pilot has automatic orbit, follow, zoom and Escape. It does not have depth occlusion, the side projections/formula overlay, editor, collection, palette, multi-monitor support or OS screen saver integration. It is not a full replacement for the existing viewer.

## Evidence (2026-12-26)

- Rust 1.101.0, Debian 13 x86-64: `cargo test --locked --offline` **1 passed** (WGSL parsing and Naga validation); compile successful. An initial test found a reserved keyword, fixed.
- `cargo build --locked --offline` successful, native entry point `--help` successful. Xvfb could not establish local sockets in the executor, so no successful on-screen run.
- Windows x64 release cross-compiled with Rust target `x86_64-pc-windows-gnullvm` and checksum-verified LLVM-MinGW 20261215. File reports PE32+ x86-64 (console), ~6.1 MiB. Imported DLL names checked; no .NET or WebView imports. It is unsigned and has not run on a Windows machine. No CI triggered.
- SHA-256 Windows binary: `c086a7ee2092b80d44180e5b2cb0891eef8d8844bfed6072041caada6f5e2598`.
- No GPU FPS, CPU, RAM or power comparison is claimed. Compare both versions at the same resolution, actual GPU, camera mode, 30 fps cap, brightness and equivalent visuals; browser software-render evidence in ../../TESTS.md is not comparable against this binary.

Before considering production use, check system screensaver activation/preview/lock and return, multi-monitor exit/wake, hardware GPU performance and visual parity separately on every target OS.
