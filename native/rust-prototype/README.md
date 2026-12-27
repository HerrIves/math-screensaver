# MathSaver: native Rust version

Rust version 0.2.0 carries over the functions of the existing Legacy screensaver without WebView2, WebKit and .NET. The original HTML version and the first Rust prototype are preserved. The basic interface rules come from the integrated Legacy build `ded29b8921b853fedbbe6d850f0b225b9655737a` (including the Christmas tree and Garland), the monitor rules from PR #7 `70bfadf29ef149167a84e06cbc88d817ab27a6c8`. This is a candidate for testing, not a statement that it is ready for release.

**Direction of development (owner decision, 2026-12-27):** one Rust engine and UI for Windows, macOS and Linux, all three platforms equal, with separate system hosts. Legacy is frozen at `9d0084b81c607d8f8f366fa85e6fa3487bd26c74` and is kept as an archived reference and fallback without new functions. Add new shapes to `native/rust-prototype/collections/`; the original root collection and the Legacy checks stay unchanged.

This file covers running, building and the behavior of the program. How it works inside: [architecture](../../docs/architecture.md). Dated test results: [verification log](../../docs/history/verification-log.md).

## Windows 10/11 x64: try it

1. Unpack the archive. A double click on **math-saver-native.exe** starts the full-screen screensaver. The archive also contains **MathSaver.scr**, the very same bytes, intended for system integration.
2. **Esc** leaves. **F** shows only the figure, or brings the interface back. **G** or the ◎ icon cycles through ordinary camera → maximum scale with the point in the center → camera along the trajectory → ordinary camera. The wheel and +/− change the scale, moving the mouse with the right button held turns the figure, a double click restores the ordinary camera and scale. Click a projection to swap it with the main scene.
3. The collection icon or the formula opens the editor: search, a two-column gallery, editable fields, preview, Save locally and Propose to collection. The last button shows the JSON; only the separate Export JSON button creates a file in the Downloads folder (if that is not available, in the exports folder of the profile). Nothing is sent automatically. The Donate via PayPal and GitHub links are only at the bottom of Settings; the exact approved HTTPS addresses are embedded in Rust, and no external file is needed. The links open only on an explicit click.
4. For a separate window or the settings: PowerShell `Start-Process .\math-saver-native.exe -ArgumentList '--window'` or `Start-Process .\MathSaver.scr -ArgumentList '/c'`. For a full system check use the standard Windows screensaver selection, only in a test session. When the system shell provides a valid HWND, `/p <HWND>` creates a real child window, not a full-screen imitation. Do not pass an invented HWND.

The test binary is not signed. It does not change the lock or password, installs nothing and does not replace the authentication mechanism. Leave the system lock on. When locked, Windows may intercept input. A normally updated Windows 10/11 x64 needs only system DLLs (including UCRT and d3dcompiler_47) and a compatible DX12/Vulkan/OpenGL graphics driver; the user does not need to install .NET, a browser engine, Rust or Python. If the launch fails, try `--window` or `/c`: these modes show an error window. The error is also written to `last-error.txt` in the MathSaver profile (Windows: `%LOCALAPPDATA%\HerrIves\MathSaver\data`; Linux usually `~/.local/share/mathsaver`).

Rust has its own local JSON storage. The choice and the saved formulas are shared by its full-screen and configuration modes. Data of the former WebView2 profile is deliberately not read and not overwritten automatically.

## Linux and macOS

Linux: the binary `math-saver-native --window`, a full-screen launch without arguments, `--configure`, Esc. The native X11 host uses `XSCREENSAVER_WINDOW` from XScreenSaver or `/p <XID>`, and checks and adjusts the size of the child window. Wayland is supported by the ordinary winit viewer; system integration with Wayland is not claimed. Do not replace the standard lock screen. The Linux test build was made on Debian 13 x86-64 with the system glibc/X11/Wayland/graphics drivers; portability to old distributions is not verified.

macOS: the shared renderer/UI is also meant for a winit/Metal full-screen viewer; the build on a Mac with Xcode Command Line Tools must be verified separately. An attempt at `cargo check --target aarch64-apple-darwin` on Linux stopped in the Objective-C dependency `objc_exception` (it needs the Apple Objective-C compiler/SDK; Linux cc does not understand `-arch` and `-mmacosx-version-min`). The native system `.saver` **has not been ported yet**: it needs a separate ScreenSaverView/Metal bridge, which cannot be checked on this Linux machine. Keep the Legacy .saver until the native host is developed and checked on a Mac. This is a real remaining gap in function, not just a missing test.

## What was carried over from Legacy, and the evidence

| Legacy function | Rust 0.2.0 | Evidence / limitations |
|---|---|---|
| Thin golden threads, bright head, 14 turns, fading of thickness/light, overlap by depth | GPU generation of the ribbon, depth buffer, three glow layers (one analytic ribbon since R24), the strip fades with the power 1.5; the curve buffer is updated only on a change | WGSL/Naga test; real offscreen captures orbit, follow, chase through Vulkan/lavapipe. Not a pixel copy of Legacy; the egui fonts and the number of GPU segments differ. |
| Full-screen transparent formula, three real projections, swap with the central view | Native egui elements above the scene, transparent background, projections computed from the same curve; a click changes the view | Real offscreen orbit/editor, test of the actual egui pointer input, model of the projection transitions. |
| Palette Gold/Teal/Blue/Violet/Pink/Garland | Native swatches; Garland is a green thread, lamp color cycle 20 s, pulsation 4 s, on any curve | Real capture of Christmas tree/Garland; WGSL validation. |
| Auto orbit, manual rotation and zoom, reset, centered tracking max 8, smooth chase camera | The same modes and rules, even arc length, smoothed turnaround of an open curve, parallel transport for chase | Unit tests for camera/arc length; real offscreen follow/chase; input on the target OS not verified yet. |
| F hides all overlays, G changes the camera, Esc leaves | Native scene without egui shapes in F mode; the state and ID of the previous focus are stored, F/G are guarded while typing in fields, on key repeat and with Ctrl/Alt/Win; Esc is handled separately | Test of actual egui input and of hiding the UI, state model; key delivery by the Windows/Linux/macOS host and OS screen-reader access are not verified yet (full system accessibility is not claimed). |
| Seven shared JSON formulas | build.rs includes the canonical `collections/*.json`, Trefoil first, the exact Christmas tree from the accepted changes | All seven passed the parser/compile test; tree offscreen. |
| Collection: icon and formula, search, 2 columns, scrolling, editable formulas, preview | Native editor, safe Pratt parser with whitelisted t, pi, sin, cos, abs, sqrt and arithmetic; no eval/code; an invalid draft does not damage the previous scene | Tests of the grammar/invalid input and of the real egui gear→search→choice→save→propose, offscreen editor. |
| Local saving/choice after a restart, explicit JSON export/suggestion | Limited JSON profile, atomic saving, choice only of an existing formula, explicit export without overwriting | Round-trip persistence/export unit test; actual egui save/propose. No automatic migration of the WebView2 profile and no publication. |
| Donate via PayPal and GitHub at the bottom of Settings | Embedded exact HTTPS URLs, system browser on an explicit click | Unit test of the exact allowlist/rejection and offscreen UI; the external link was deliberately not opened during testing. |
| Windows /s, largest physical monitor, pixel fallback/primary tie | Winit DPI-aware borderless fullscreen on the chosen monitor handle; active unique interface through EnumDisplayDevices/SetupAPI, EDID read-only, checksum + size, fallback if even one size is invalid | Windows PE x64 compiled, unit tests of the choice/EDID. Physical monitors, the system launch and actual lock/wake are not verified yet. |
| Windows /c, /p | /c opens the native editor; /p checks the HWND and creates a real WS_CHILD through raw-window-handle/winit, checks the size of the parent | Parser/host logic tests, Windows cross-release compile; Windows runtime and shell embedding are not verified yet. |
| Linux XScreenSaver, macOS | Linux X11 raw child with XSCREENSAVER_WINDOW, window fullscreen/configure; macOS shared viewer source | Linux release and offscreen GPU; Xvfb could not create Unix/local sockets in the executor, so X11 idle/embedding are not confirmed. The macOS .saver is not implemented yet; macOS SDK/host acceptance is missing. |

## Build and package

Development needs the Rust toolchain, and on Windows with MSVC the Visual Studio C++ Build Tools and the Windows SDK; the user of a finished package does not need these tools. Dependencies are pinned in Cargo.lock. Verified compiler: Rust 1.101.0; Windows cross-release built from Linux using LLVM-MinGW 20261215 UCRT x86_64 (SHA-256 toolchain archive verified).

```text
cd native/rust-prototype
cargo test --locked
cargo build --locked --release
cargo run --locked --release -- --window --seconds 10
```

Windows build on Windows: `cargo build --locked --release --target x86_64-pc-windows-msvc`. On Linux cross-build used `x86_64-pc-windows-gnullvm` with LLVM-MinGW clang as `CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER` and `CC_x86_64_pc_windows_gnullvm` (Rust target installed). Optional build-time Python packager includes the executable, matching .scr, exact lock file, dependency/font licenses and SHA-256:

```text
python package.py --target x86_64-pc-windows-gnullvm --binary <release/math-saver-native.exe> --output MathSaver-native-win-x64.zip --revision <commit>
python package.py --target x86_64-unknown-linux-gnu --binary <release/math-saver-native> --output MathSaver-native-linux-x64.zip --revision <commit>
```

Use the correct target/binary path. Optional `--evidence-dir <actual-captures>` includes rendered PNGs. For offscreen verification without a display: run the locally built program with `--capture orbit.ppm`, `--configure --capture editor.ppm`, `--curve "Christmas tree" --garland --focus --capture tree.ppm`, `--follow --focus --capture follow.ppm`, and `--chase --focus --capture chase.ppm`. `--profile <directory>` selects an isolated test profile. The capture uses the real wgpu/egui pipeline, not a browser or generated illustration.

### Capture options for testing

Use these options together with `--capture FILE.ppm`, and with `--profile <directory>` for an isolated profile. They render offscreen and do not measure display FPS.

| Option | Effect |
|---|---|
| `--capture-phase N` | Fixed position of the moving point |
| `--capture-frames N` | 1–360 consecutive frames at simulated 60 Hz from one persistent renderer and camera |
| `--capture-size WIDTHxHEIGHT` | 320x240 to 4096x2160, width divisible by 64 |
| `--capture-zoom N` | 0.25–64 |
| `--capture-xy`, `--capture-xz`, `--capture-yz` | A projection as the main view |
| `--capture-settings`, `--capture-palette`, `--capture-diagnostics` | Settings menu, open palette, diagnostics panel |
| `--capture-tour 1-4` | One step of the tour |

## Behavior

### Startup appearance

Fresh profiles start with Christmas tree and Garland. Existing saved formula and palette selections remain authoritative; an older profile with a formula but no valid palette uses Gold. GitHub and Donate via PayPal are the final actions in Settings, not Collection; Donate is last.

### Settings, profile saving and local diagnostics

Movement speed defaults to 0.60× the previous orbit rate. The Settings slider accepts 0.10×–2×, applies during movement (smooth rate adjustment) and saves when the slider is released or changed without dragging. This controls phase progression, not the presentation interval or the path. Old profiles without a valid speed keep formulas and use 0.60×.

Profile replacements write and sync a unique temporary file in the same profile directory first. Windows access/sharing/lock violations retry with short bounded backoff (15/30/60/120 ms); an unrecoverable error preserves the previous profile and reports the failed stage and OS error code. Settings displays the exact local profile path on save errors; diagnostic logs only refer to the profile-relative path. No privilege elevation or security policy change. If access remains denied, check the folder/file permissions and close other MathSaver instances or wait for transient scanning to finish, then reselect the setting.

Show diagnostics is off on launch. Enable it in Settings to obtain successful-presentation interval averages (FPS/frame ms), actual graphics adapter/backend, camera, zoom and movement speed, and sanitized save/surface errors. F hides all displayed UI, including diagnostics; disabling the option stops logging. The local profile file `diagnostics.log` contains at most 20 recent samples and 8 KiB, overwritten with the bounded history, approximately once per second while enabled. No formulas, URLs, full paths or other user data are recorded; nothing is sent. Startup errors continue to use local `last-error.txt` and console; no desktop runtime acceptance is implied.

If diagnostics.log cannot be written, live metrics continue and the original
error remains visible. Turning diagnostics off and on retries the same path
explicitly. Do not modify security permissions or bypass antivirus restrictions.

### Several windows and one profile

Before each save the program reads the newest profile again and applies only the changes made in its own window (`merge_curves`), so a window with an old list cannot remove formulas saved by another one. A lock file `.curves.lock` keeps two windows from doing this at the same time; the system releases it after a crash. If a formula is changed in two windows, both versions stay. For other settings the last save wins. If the profile became unreadable in the meantime, for example because a newer version wrote it, the save fails and the file stays as it is. A formula that could not be saved is saved together with the next one.

### Profile recovery and Windows link handling

A final Windows access/sharing denial on canonical profile replacement is reported without deleting or changing the old file. Access-denied (5) is not retried; sharing/lock failures (32/33) have bounded retries. Only an explicit **Details → Save to a new file** click may create a new validated generation in the same allowed profile folder. Do not retry if the security product reports an active threat: stop and inspect the detection details first. No permissions, ACLs, attributes, antivirus policy or protection settings are changed. If the folder/new file is denied, the app reports the error and retains the original data.

The recovery version is published atomically without overwrite (Windows MoveFileExW write-through without REPLACE_EXISTING). A validated version becomes authoritative for later saves; each later version is also immutable. Restart selects the newest valid strictly named `curves-v1-*.json` generation, ignoring malformed, unknown, symlink and temporary files and falling back to the original if no valid generation exists. The original is never removed. Cleanup retains at least the newest eight snapshots and any older generation with different formulas or selection; only validated redundant versions older than the verified latest may be removed. Concurrent publications have unique names; no generation is overwritten.

The published Rust binary uses ShellExecuteW on Windows only for the two fixed owner-approved HTTPS link constants. The pinned `open 5.3.2` implementation of `open::that` previously launched `cmd /c start` with hidden console flags; this Windows handler no longer invokes a command interpreter. This is normal native shell handling, not an antivirus workaround or a claim that the reported Bitdefender detections were false positives. A blocked link is reported, not retried. Actual threat identification requires the detection names/paths from the owner. Non-Windows keeps its normal opener, and no link is opened by tests.

Diagnostics is a bounded scrollable panel at the lower left. While enabled, the Track/Palette areas and menu heights reserve its bottom band; F hides all overlays. Windows runtime and actual security product acceptance remain separate from any cross-build/synthetic evidence.

### Iterative map

**Sin-Cos Map** uses the owner's exact simultaneous recurrence:

```
x[n+1] = sin(x[n]^2 - y[n]^2 + a)
y[n+1] = cos(2*x[n]*y[n] + b)
z[n]   = 0
```

Defaults are exploratory, not supplied by the owner: a=0.7, b=-1.6, x0=0.11, y0=0.13, 384 iterations. These were selected by a numeric parameter grid scan for broad, structured sample coverage with relatively short successive links; actual native visual checks at phases 165 and 720 now verify the resulting Gold and Blue two-lobed map. Each next pair is computed from the same previous pair in f64. The chosen values are editable in the normal collection editor and can be saved locally or exported as JSON. Parameters a,b are finite numbers in [-100,100], x0,y0 in [-10,10], and integer iterations are bounded to 32–2048. No scripts or arbitrary recurrence expressions are executed. This native-only schema is in `native/rust-prototype/collections/` to leave the existing Legacy parametric collection/validation untouched.

The display normalizes the finite sampled coordinates into the existing scene units, with z=0, and joins only consecutive iterates by straight segments. Interpolation is a display operation, not a new iteration or a fitted continuous curve; it does not apply the parametric-path wobble or spline. The trace travels from the seed to the last computed iterate, then retraces the same finite sample sequence as an animation (not a numerical inverse of the map). The one-traversal history and mesh aligned to iteration boundaries avoid repeated overlay saturation and skipped iterates. XY is the initial view; XZ/YZ naturally collapse to a line because z=0. Existing parametric formulas retain their original semantics.

### Black secondary monitors

Fullscreen uses a single monitor plan from the existing physical-size/pixel fallback selection. The chosen monitor renders the full scene. Other connected usable, non-mirrored outputs receive a borderless fullscreen surface with a single opaque-black clear, no formula, UI, depth texture, shaders, scene animation or continuous redraw. The windows are created inactive and initially hidden where supported, cleared before visibility, and then refreshed only on expose/resize/unocclude. They reuse the scene GPU device where compatible; a different adapter is opened only if required for a secondary output. Exact physical monitor positions and sizes are passed to winit, including negative origins and mixed DPI. Compositor-specific focus/visibility hints may differ on Linux/Wayland; cloned displays cannot be blacked independently.

Esc on either scene or black windows, any window close or secondary rendering failure closes the entire session. A monitor topology/geometry/DPI change while fullscreen safely closes all windows within the normal half-second check; the next launch selects the new topology. No physical display power, OS settings, lock screen or authentication changes. Configuration, embedded preview, explicit window mode and offscreen captures never create auxiliary windows. One usable display means no auxiliary windows. Runtime acceptance still requires an actual dual-monitor Windows session, including different DPI/negative coordinates, unplug/replug, Esc from black window, and return of the original desktop. The headless GPU test checks opaque-black pixel bytes, not actual compositor visibility or focus.

### Diagnostics panel and Fade

Diagnostics now occupies the compact translucent rectangle immediately to the right of Track Point and Palette, aligned to the outer ring edges, with 12.5px text. Fade is the third circle exactly midway; F or a click hides all other UI and leaves only a dim, clickable eye. Palette options open above diagnostics. `--capture-palette` is an offscreen-only diagnostic switch.

### First-run tour

Full-screen and `--window` launches show a four-step card (`src/tour.rs`) that points at the real controls while the scene keeps running. It repeats on each launch until **Don't show again** is ticked; the choice is saved at once, because Esc ends the program. It is an empty `tour-seen` file next to the profile, so builds without the tour still read `curves.json`. Settings → **Show tour** replays it. A tour that started by itself closes after 45 seconds without input. It never appears in the system preview, over the collection editor, with `--focus`, or in captures unless `--capture-tour 1-4` asks for a step.

### Settings menu layout

Settings opens directly below its gear button and, like Collection, replaces the formula while it is open. Top to bottom: save problem (only when there is one), Point effect, Movement speed, Advanced (collapsed: Show on and Show diagnostics), Show tour, GitHub and Donate via PayPal as quiet links with Donate last. A save problem says what failed and that changes will be lost on closing; **Try again** repeats the same save, and the system error, file path and **Save to a new file** are under Details. A new file is still written only on that explicit click.

### Fullscreen screen selection

Settings → Advanced → Show on offers Largest screen (automatic) or a connected screen. The list is ordered primary first, then desktop position and name, with the resolution and the system display name where it is readable (Windows device paths such as `\\.\DISPLAY11` are left out); these labels are not necessarily Windows Display Settings numbers. Selection is remembered by available monitor identity, not list index, and applies on the next fullscreen launch. If the screen is disconnected, Auto chooses the largest available display without discarding the saved preference; reconnect and relaunch to restore it. Mirrored outputs appear once. Configuration, preview and windowed mode are unaffected. Other fullscreen displays remain black. Actual dual-monitor Windows selection and persistence require owner verification.

## Benchmark scripts for Windows (optional)

The resource rule that every change must meet is in the [development rules](../../AGENTS.md). The two scripts below help the owner to compare two builds on a real computer.

On Windows, optional `Benchmark-Native.ps1` accepts explicit paths to two
security-approved native executables. It uses standard PowerShell/.NET, no
installation or network. Run only binaries your security software permits;
do not restore quarantined executables or change security settings.

```powershell
.\Benchmark-Native.ps1 -Baseline 'C:\path\old\math-saver-native.exe' -Candidate 'C:\path\new\math-saver-native.exe' -Output 'MathSaver-native-paired.json'
```

The script uses isolated temporary profiles, paired ABBA order, fixed phase,
viewport and frame count, and removes only its own temporary capture data.
Intervals include native capture/readback/PPM output, not display-refresh FPS.
CPU times and peak working-set bytes may be unavailable on some systems; it
does not measure physical GPU utilization or power. This Windows script is
provided for owner qualification and was not executed in the Linux lab.

Optional owner-side measurements: `Benchmark-Native.ps1 -Baseline <trusted-path> -Candidate <trusted-path> -Frames 24 -FullHd` includes 1920×1080 normal and 16× Chase with visible UI alongside existing workload captures. This readback benchmark includes disk I/O, not display FPS or GPU utilization. For actual per-process GPU engine usage, start only a trusted build manually in the selected scene, with UI visible, and find its PID in Task Manager. Run `Benchmark-Gpu.ps1 -TargetPid <PID> -Variant baseline -Scene Center -Zoom 16 -Resolution 1920x1080 -Seconds 30` from PowerShell; repeat with the trusted candidate, identical monitor, resolution, palette, speed, curve and camera mode. Repeat normal (`Orbit`) and max Chase (`Chase`, zoom to 16× manually) if desired. The observer never launches or stops an executable, changes settings, accesses external services, or restores quarantined files. It queries local locale-neutral CIM GPU Engine instances, records individual engine metrics and the highest observed engine (not adapter-wide utilization), normalized process CPU and working set. Missing CIM readings remain unknown; scene/resolution labels are owner-reported, so record the actual diagnostic FPS separately. Output remains local JSON; inspect before sharing. Neither script overrides Windows antivirus/security. The ignored Rust test `paired_render_work_benchmark` measures serialized native scene pass time without frame readback, optional GPU timestamps and submitted segment ratio at 1920×1080 and 3440×1440; it is not an Iris Xe measurement.

### Compare two builds on the same computer

Run only a trusted build permitted by your security software. Use the same monitor, resolution, refresh rate, Christmas tree/Garland/Christmas Star, 0.60× speed, same camera mode and zoom in both binaries. Allow the renderer to settle. In Task Manager Details identify the running MathSaver PID; check Settings diagnostic FPS and frame interval (don't alter monitor refresh or FPS). Optional included local observer reads process-only counters; it never starts/stops/exempts a program. From the extracted archive's folder, in a PowerShell command window where scripts are permitted:

```powershell
.\Benchmark-Gpu.ps1 -TargetPid 1234 -Variant baseline -Scene Chase -Zoom 16 -Resolution 3440x1440 -Seconds 30
.\Benchmark-Gpu.ps1 -TargetPid 5678 -Variant candidate -Scene Chase -Zoom 16 -Resolution 3440x1440 -Seconds 30
```

Replace the example PIDs and scene/resolution labels with observed values. Run baseline/candidate/candidate/baseline; use the observer included in this archive even when observing the prior binary. Return the four generated JSON reports and note diagnostic FPS. Reported scene values are operator-supplied; missing GPU counters mean unknown, not zero. The highest process engine utilization is not total adapter load. Do not change execution policy or antivirus settings to run the optional observer.
