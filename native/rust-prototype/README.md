# MathSaver — Rust / wgpu, native feature parity candidate

Rust-версия 0.2.0 переносит функции существующей Legacy-заставки без WebView2, WebKit и .NET. Исходная HTML-версия и первый Rust-прототип сохранены. Базовые правила интерфейса взяты из интегрированной Legacy-сборки `ded29b8921b853fedbbe6d850f0b225b9655737a` (включая дерево и Garland), правила мониторов из PR #7 `70bfadf29ef149167a84e06cbc88d817ab27a6c8`. Это кандидат на испытания, а не утверждение о готовности выпуска.

**Направление разработки (решение владельца 27.12.2026):** единый Rust-движок и UI для Windows, macOS и Linux, все три платформы равноправны, системные хосты отдельные. Legacy заморожен на `9d0084b81c607d8f8f366fa85e6fa3487bd26c74` и сохраняется как архивный эталон и fallback без новых функций. Новые фигуры добавлять в `native/rust-prototype/collections/`; исходная корневая коллекция и Legacy-проверки остаются неизменными.

## Windows 10/11 x64: попробовать

1. Распакуйте архив. Двойной щелчок по **math-saver-native.exe** запускает полноэкранную заставку. В архиве также есть **MathSaver.scr** — те же самые байты, предназначенные для системной интеграции.
2. **Esc** — выход. **F** — только фигура/возврат интерфейса. **G** или значок ◎ — обычная камера → максимальный масштаб с точкой в центре → камера вдоль траектории → обычная камера. Колесо и +/− меняют масштаб, правая кнопка и движение мыши поворачивают фигуру, двойной щелчок возвращает обычную камеру и масштаб. Нажмите проекцию, чтобы поменять её с основной сценой.
3. Значок коллекции или формула открывает редактор. Поиск, галерея из двух колонок, редактируемые поля, предварительный просмотр, Save locally и Propose to collection. Последняя кнопка показывает JSON; только отдельная кнопка Export JSON создаёт файл в папке Downloads (если она недоступна — в папке exports профиля). Ничего не отправляется автоматически. Ссылки Donate via PayPal и GitHub находятся только внизу Settings; точные утверждённые HTTPS-адреса встроены в Rust, внешний файл не нужен. Ссылки открываются только при явном нажатии.
4. Для отдельного окна/настроек: PowerShell `Start-Process .\math-saver-native.exe -ArgumentList '--window'` или `Start-Process .\MathSaver.scr -ArgumentList '/c'`. Для полноценной системной проверки используйте штатный выбор заставки Windows только на тестовом сеансе. Когда системная оболочка предоставляет действующий HWND, `/p <HWND>` создаёт настоящее дочернее окно, а не полноэкранную имитацию. Не подставляйте вымышленный HWND.

Тестовый бинарник не подписан. Он не меняет блокировку/пароль, не устанавливает ничего и не заменяет механизм аутентификации. Оставляйте системную блокировку включённой. При блокировке Windows может перехватывать ввод. На нормально обновлённой Windows 10/11 x64 нужны только системные DLL (включая UCRT и d3dcompiler_47) и совместимый графический драйвер DX12/Vulkan/OpenGL; .NET, браузерный движок, Rust и Python пользователю устанавливать не нужно. Если запуск не удался, попробуйте `--window` или `/c`: эти режимы показывают окно ошибки. Ошибка также записывается в `last-error.txt` в профиле MathSaver (Windows: `%LOCALAPPDATA%\HerrIves\MathSaver\data`; Linux обычно `~/.local/share/mathsaver`).

У Rust отдельное локальное хранилище JSON. Выбор и сохранённые формулы общие для его полноэкранного и конфигурационного режимов. Данные прежнего WebView2-профиля намеренно не считываются и не перезаписываются автоматически.

## Linux / macOS

Linux: бинарник `math-saver-native --window`, полноэкранный запуск без аргументов, `--configure`, Esc. Нативный X11 host использует `XSCREENSAVER_WINDOW` из XScreenSaver или `/p <XID>`, проверяет и подстраивает размер дочернего окна. Wayland поддерживается обычным winit viewer; системная интеграция Wayland не заявлена. Не заменяйте штатный lock screen. Тестовая сборка Linux сделана на Debian 13 x86-64 с системными glibc/X11/Wayland/графическими драйверами; переносимость на старые дистрибутивы не проверена.

macOS: общий renderer/UI предназначен также для winit/Metal fullscreen viewer; на Mac с Xcode Command Line Tools сборка должна быть проверена отдельно. Попытка `cargo check --target aarch64-apple-darwin` на Linux остановилась в Objective-C зависимости `objc_exception` (нужен Apple Objective-C compiler/SDK; Linux cc не понимает `-arch` и `-mmacosx-version-min`). Нативный системный `.saver` **ещё не перенесён**: требуется отдельный ScreenSaverView/Metal bridge, который нельзя проверить на этом Linux-стенде. Сохраните Legacy .saver до разработки и проверки нативного хоста на Mac. Это реальный оставшийся функциональный пробел, не просто отсутствующий тест.

## Карта переноса и доказательства

| Функция Legacy | Rust 0.2.0 | Доказательство / ограничения |
|---|---|---|
| Золотые тонкие нити, яркая головка, 14 витков, затухание толщины/света, перекрытие по глубине | GPU-генерация ленты, depth buffer, три слоя свечения, полоса затухает по степени 1.5; буфер кривой обновляется только при изменении | WGSL/Naga тест; реальные offscreen снимки orbit, follow, chase через Vulkan/lavapipe. Не пиксельная копия Legacy, шрифты egui и число GPU сегментов отличаются. |
| Полноэкранная прозрачная формула, три реальные проекции, обмен с центральным видом | Нативные egui-элементы поверх сцены, прозрачный фон, проекции считаются из той же кривой; клик меняет вид | Реальный offscreen orbit/editor, тест фактического egui pointer input, модель переходов проекций. |
| Палитра Gold/Teal/Blue/Violet/Pink/Garland/Neon/Silver/Stardust/Neon Tube/Neon Arc/Gold Satin/Gold Mirror/Silver Mercury/Silver Chrome/Stardust Nebula/Stardust Trail | Нативные swatches; Garland — зелёная нить, цвет ламп цикл 20 с, пульсация 4 с, на любой кривой | Реальный снимок Christmas tree/Garland; WGSL validation. |
| Auto orbit, ручной поворот и zoom, reset, центрированное слежение max 8, гладкая chase камера | Те же режимы и правила, равномерная дуговая длина, сглаживание разворота незамкнутой кривой, parallel transport для chase | Unit tests для camera/arc length; реальные offscreen follow/chase; ввод на целевой ОС ещё не проверен. |
| F скрывает все overlays, G меняет камеру, Esc выход | Нативная сцена без egui shapes в режиме F; хранится состояние и ID предыдущего фокуса, F/G защищены при вводе в поля, повторе и Ctrl/Alt/Win; Esc обрабатывается отдельно | Тест фактического egui ввода и скрытия UI, модель состояния; доставка клавиш Windows/Linux/macOS host и OS screen-reader access ещё не проверены (нет заявления о полной системной accessibility). |
| Семь общих JSON формул | build.rs включает канонические `collections/*.json`, в галерее Christmas tree первая, далее остальные фигуры в исходном порядке; канонические индексы формул сохранены | Все семь прошли parser/compile test; tree offscreen. |
| Коллекция: значок и формула, поиск, 2 колонки, прокрутка, редактируемые формулы, preview | Нативный редактор, безопасный Pratt parser с whitelisted t, pi, sin, cos, abs, sqrt и арифметикой; никакого eval/кода; невалидный черновик не портит предыдущую сцену | Тесты грамматики/инвалидности и реального egui gear→search→выбор→save→propose, offscreen editor. |
| Локальное сохранение/выбор после перезапуска, явный JSON export/suggestion | Ограниченный JSON профиль, атомарное сохранение, выбор только существующей формулы, явный экспорт без перезаписи | Round-trip persistence/export unit test; фактический egui save/propose. Никакой автоматической миграции WebView2-профиля или публикации. |
| Donate via PayPal и GitHub внизу Settings | Встроенные точные HTTPS URL, системный браузер при явном клике | Unit test точного allowlist/отклонения и offscreen UI; внешняя ссылка намеренно не открывалась при тестировании. |
| Windows /s, крупнейший физический монитор, pixel fallback/primary tie | Winit DPI-aware borderless fullscreen на выбранном monitor handle; активный уникальный интерфейс через EnumDisplayDevices/SetupAPI, EDID read-only, checksum + размер, fallback если хоть один размер невалиден | Windows PE x64 скомпилирован, unit tests выбора/EDID. Физические мониторы, системный запуск и actual lock/wake ещё не проверены. |
| Windows /c, /p | /c открывает нативный редактор; /p проверяет HWND и создаёт настоящий WS_CHILD через raw-window-handle/winit, проверяет размер родителя | Parser/host logic tests, Windows cross-release compile; Windows runtime и shell embedding ещё не проверены. |
| Linux XScreenSaver, macOS | Linux X11 raw child с XSCREENSAVER_WINDOW, окно fullscreen/configure; macOS общий viewer source | Linux release и offscreen GPU; Xvfb не смог создать Unix/local sockets в executor, поэтому X11 idle/embedding не подтверждены. macOS .saver ещё не реализован; macOS SDK/host acceptance отсутствуют. |

## Build & package

Разработка требует Rust toolchain, а на Windows с MSVC — Visual Studio C++ Build Tools и Windows SDK; пользователю готового пакета эти инструменты не нужны. Зависимости зафиксированы в Cargo.lock. Проверенный компилятор: Rust 1.101.0; Windows cross-release built from Linux using LLVM-MinGW 20261215 UCRT x86_64 (SHA-256 toolchain archive verified).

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

## Validation boundary

- `cargo test --locked --offline`: 19 passed, including actual egui pointer/text interactions and fresh Christmas default/menu order; `cargo fmt --check` passed.
- Native Linux build and Windows x64 cross-release build verified in Debian 13; Windows file is a PE32+ GUI binary, checked imports contain OS DLLs only (no .NET/WebView). Linux dynamic libraries are OS/glibc and display/graphics libraries.
- Five real 1280×720 offscreen captures on Mesa 25.0.7 llvmpipe (Vulkan CPU software adapter), no physical-display/GPU benchmark; Xvfb local socket blocked. Screenshots are evidence of pipeline output and UI layout, not actual Windows runtime.
- No CI triggered manually, no Legacy code overwritten, no merge. Before production: actual Windows /s /c /p, multi-monitor EDID selection with real devices, idle/locked resume/Esc, Linux XScreenSaver and macOS host, and comparable hardware measurements. Pilot benchmark results do not describe this fuller build.


### Visual polish and startup behavior

- **Neon Tube:** warm near-white core, orange-red discharge and a deeper red optical sheath. Pure neon's characteristic orange/red comes from multiple visible lines documented by [NIST](https://physics.nist.gov/PhysRefData/Handbook/Tables/neontable2.htm).
- **Neon Arc:** blue-white electric filament, violet luminous sheath and a softly travelling cyan/violet envelope. [NASA auroral emission](https://science.nasa.gov/sun/auroras/) informed the artistic palette; this is stylized plasma, not a pure neon spectrum.

Both variants reuse the unchanged path, antialias radii, visibility cutoff, geometry, point particles and additive pass. The original nine presets retain their labels and RGB; the new material discriminator occupies the reserved geometry uniform component, not the Garland flag. No texture, pipeline, cache or particle allocation is added. Resource qualification requires paired testing of the actual new materials, not merely the original presets.


- **Gold Satin / Gold Mirror:** warm conductor studies with broad satin reflection and a concentrated champagne-white polished key. Both use a signed screen-normal projection only for their own material IDs.
- **Silver Mercury / Silver Chrome:** neutral conductor studies with smooth or tighter studio reflections. Their own analytic lobe cutoff and close-tracking lift preserve the oldest-tail cull bound.

Fresh profiles start with Christmas tree and Garland. Existing saved formula and palette selections remain authoritative; an older profile with a formula but no valid palette uses Gold. The original Gold retains its warm amber metallic thread and bright champagne highlights. Neon adds electric lime with the existing dark restrained halo; Silver adds a cool platinum-blue metallic thread; Stardust adds muted lilac-pearl light and existing fine particles. Those nine remain colour presets using the same fixed RGB uniform, shader, geometry, point effects, particle count and frame rate. Stardust Nebula and Stardust Trail are separate opt-in optical materials: Nebula has a fine violet thread and softly drifting blue/rose wisps with pearl glints; Trail has a slim silver-blue path and sparse warm/cool pearl highlights. Both use the existing ribbon footprint, Gaussian light bands, bounded emitted sparks and dust, and unchanged geometry, draw counts, frame rate and original culling mask. The local microglints are smoothly animated along and across the ribbon, separate from the existing independently advected 3-D wake particles. Trail uses gentler optical compression of those actual positions and a longer visible fading envelope without increasing particle lifetime, spawn count or storage. No added texture or dependency. New swatches follow the existing keyboard accessible Settings list; no duplicate Gold or change to Garland/default. GitHub and Donate via PayPal are the final actions in Settings, not Collection; Donate is last.

The Legacy WebGL canvas blends shader RGB in display space. The native renderer originally applied those same RGB values to an sRGB render target as though they were linear light, lifting the dark gold halos and washing out the fine colored strands. Both the scene and egui use a non-sRGB view of the presentation texture (including surfaces whose base format is sRGB); the far glow is slightly narrowed and dimmed to retain the separate luminous tracks. Garland phase uses the same scene clock as Legacy.

Actual captures compare Legacy WebGL on headless Chromium and native wgpu/Vulkan on Mesa llvmpipe at 1280×720, initial scene phase 165, yaw and pitch zero, Trefoil/Gold and Christmas tree/Garland. The main curve retains its scale and geometry, with restored dark negative space and saturated thread highlights. Browser and native rasterization and UI typography differ; these are real renderer captures, not a physical GPU performance or desktop acceptance test.

### Tracking geometry and motion polish

The original 720-point linear arc and 4,096-quad trail covered 10,080 phase units even at 8× tracking zoom. This made long polygonal chords and subpixel gaps visible; fixed 30 Hz presentation and the unscaled orbit speed also made tightly framed movement abrupt. The curve now evaluates 5,761 points and resamples its dense arc in the same 720-unit phase domain; shared CPU/WGSL cubic interpolation handles closed seams and open reflections. The exact CPU head is supplied to the shader and center target, so floating-point evaluation differences cannot shift the centered marker. GPU mesh density rises with magnification (4,096, 8,192, 16,384, 32,768 segments), with standard-view geometry budget unchanged. Analytic subpixel edge coverage preserves fine line energy without a large multisample framebuffer. Tight tracking targets 60 Hz with slower motion proportional to inverse square root of the zoom, smoothly adjusted during manual zoom; the orbit retains 30 Hz. Actual platform refresh/loading still determines delivered FPS.

Deterministic capture diagnostic: `--capture-phase 719.79 --capture frame.ppm` selects a fixed phase without affecting saved settings or ordinary runs. Used for five consecutive actual wgpu frames around the Christmas tree's open-path turnaround (719.58, 719.79, 720.0, 720.21, 720.42), plus matched before/after Trefoil/Gold and Christmas/Garland shots at phase 165, 1280×720 and 8× focus. The same marker remained centered in the five captures, and line gaps and coarse chords were visibly reduced. The normal-view Trefoil was checked separately. `cargo test --locked --offline`: 22 passed, including dense arc continuity at knots and seams, tighter chord-error bound, 3,000 simulated 60 Hz tracking updates per built-in formula, adaptive density, and WGSL parse/validation. Linux x64 and Windows x64 cross-release builds passed. These are native offscreen Mesa software Vulkan captures and automated checks, not a Windows hardware presentation/FPS test.

### Chase endpoint and temporal stability correction

The chase near plane previously relied on hardware clip after ribbon expansion using a tangent divided by separately clamped camera depths. A strand passing behind the camera could end abruptly within the view, as reproduced in cyan Trefoil Chase at phases 0, 360 and 720. The renderer now clips a segment in camera space before projected ribbon expansion, falls back to the clipped segment tangent near the eye, and attenuates only the close portion over camera z=0.20..0.85; distant portions are untouched. The projected head remains at its fixed chase/center location.

All trajectory positions now use one CPU-evaluated phase-anchored world-space cache, refreshed only on curve/mesh changes or every 1,024 new grid points. The exact moving head and zero-energy tail are fractional endpoints; stationary samples do not move each frame. This removes resampling shimmer and avoids repeatedly evaluating the cubic curve and trigonometry per GPU vertex. Double precision phase preserves subframe timing at long uptime; tight-view elapsed steps are capped at 35 ms after a display stall instead of a large catch-up jump. The 60 Hz tracking target is not a guaranteed hardware FPS.

Actual before/after 1280×720 software Vulkan captures at eight matched cyan Trefoil chase phases (0,90,165,260,360,480,600,720) and centered phase 165 show the abrupt internal tips fading rather than cutting, while the central curve and head remain. The same three offscreen 8× centered Trefoil capture commands (including process startup and four frames/readback) had median elapsed 0.382s before and 0.203s after on this cloud llvmpipe computer; this diagnostic is **not** Windows frame pacing or GPU utilization. Automated tests cover stable cache offsets, long-uptime subframe precision, open and closed seams, actual fixed chase head camera coordinates through a stalled frame, and shader validation. Native desktop testing is still needed.


### Point appearance
The separate settings menu restores the last selected point effect. Comet originally had a compact six-sprite pattern sampled from the path; the current version replaces it with timestamped independent world-space particles with fixed velocities and finite lifetimes; Star is a fixed, screen-aligned four-ray glint with no rotating/time-varying rays. Formula collection stays separate from Settings; project and donation links live at the bottom of Settings. The combined build integrates PR #10 with the phase-anchored chase repair, with spark projection respecting the camera near attenuation. Use `--capture-settings --capture menu.ppm` to see the settings menu and `--capture-frames 12 --capture sequence.ppm` to save a real offscreen sequence at 60 Hz simulation timestamps using one persistent renderer and camera, rather than resetting orientation between captures. These captures are not a measured native display FPS.

Final combined release verification: 26 tests passed and formatting check passed without compiler warnings, Windows x64 cross-release and Linux x64 release compiled. Actual settings, Comet and Star (antialiased fixed rays) captures succeeded. Twelve consecutive native Chase/Star frames at fixed simulation 1/60s use one persistent camera/renderer, starting at cyan Trefoil phase 260. The bright white core retained peak 255, projected weighted centroid in a 21×21 neighborhood varied only 0.131px horizontally and 0.679px vertically, including underlying strand overlap. Six actual Christmas/Comet centered frames also crossed the open endpoint. This does not measure real Windows frame presentation timing, so the owner still needs a hardware retest.


### Settings, profile saving and local diagnostics

Movement speed defaults to 0.60× the previous orbit rate. The Settings slider accepts 0.10×–2×, applies during movement (smooth rate adjustment) and saves when the slider is released or changed without dragging. This controls phase progression, not the presentation interval or the path. Old profiles without a valid speed keep formulas and use 0.60×.

Profile replacements write and sync a unique temporary file in the same profile directory first. Windows access/sharing/lock violations retry with short bounded backoff (15/30/60/120 ms); an unrecoverable error preserves the previous profile and reports the failed stage and OS error code. Settings displays the exact local profile path on save errors; diagnostic logs only refer to the profile-relative path. No privilege elevation or security policy change. If access remains denied, check the folder/file permissions and close other MathSaver instances or wait for transient scanning to finish, then reselect the setting.

Show diagnostics is off on launch. Enable it in Settings to obtain successful-presentation interval averages (FPS/frame ms), actual graphics adapter/backend, camera, zoom and movement speed, and sanitized save/surface errors. F hides all displayed UI, including diagnostics; disabling the option stops the measurement and logging. The local profile file `diagnostics.log` contains at most 20 recent samples and 8 KiB, overwritten with the bounded history, approximately once per second while enabled. No formulas, URLs, full paths or other user data are recorded; nothing is sent. Startup errors continue to use local `last-error.txt` and console; no desktop runtime acceptance is implied.

The panel shows graphs with the present value at the right end. At rest it is narrow, has no background and shows the last 20 seconds. Under the pointer it opens to the full width, with a background and the last minute:

![Diagnostics panel at rest](../../docs/images/diagnostics-rest.png)
![Diagnostics panel with the pointer on the GPU row](../../docs/images/diagnostics.png)

| Row | Meaning | Green / yellow / red |
| --- | --- | --- |
| GPU | Load of the busiest engine of the graphics card that the screensaver uses, all programs together. The filled part is the screensaver's own share. `n/a` until that card is known. | below 25% / 25–50% / above 50% |
| GPU power | Power of the graphics part of an Intel chip, in watts. The row is absent for a separate graphics card. | not rated |
| CPU | Share of all processor cores that the screensaver uses | below 5% / 5–15% / above 15% |
| FPS | Successful presentations per second, compared with the target: 30 in the ordinary orbit, otherwise the refresh rate of the display | from 95% / from 80% / below 80% of the target |

A mark changes only after three equal readings in a row; its shape (circle, diamond, triangle) says the same as its color. Point at a row to see its scale and details: the shares of the screensaver, of the Windows compositor and of other programs, the peak and average of the last minute, memory, and frame times. Save, surface and log errors are text lines at the bottom of the panel; the narrow panel may shorten them. Below about 520 points of height the same readings are shown as text.

The load is read once per second by one background thread that exists only while diagnostics is on. Windows uses its ordinary performance counters; no administrator rights are needed. Linux provides processor and memory only. A reading that the system does not provide is shown as `n/a`, and the GPU power row is then absent; it is never shown as zero.


### R01–R11 combined render and interface verification

The current renderer uses full-surface geometry with overlay menus, independent fading comet particles, and 64× centered tracking. High zoom, physical resolution and chase projection increase phase-anchored mesh detail within the fixed 262,144 segment cap; ordinary view retains its measured baseline geometry budget and R37 conservative culling. Luminous additive core and glow prevent self-occlusion stippling, with analytic subpixel coverage and near-plane clipping retained. New mathematical formula display uses native layout, and Christmas tree XY is upright without affecting the other projections or curves. Use `--capture-xy` together with `--capture` to capture actual selected XY.

Combined native tests: 34 passed (including WGSL, particle lifetime, menu geometry, math layout, orientation, speed and diagnostics, and synthetic Windows replacement retry). Both Linux x64 and Windows x64 release binaries were built. Actual Mesa Vulkan captures at matching phases show smooth blue Christmas Chase and Gold Trefoil Orbit; persistent 60Hz simulation screenshots show comet detachment and fading, and actual Settings/Collection capture at 16× shows geometry beneath panels. Native formula and selected XY screenshots were checked. No Windows hardware presentation/FPS measured; owner's access-denied profile error needs a live retest.


### Several windows and one profile

Before each save the program reads the newest profile again and applies only the changes made in its own window (`merge_curves`), so a window with an old list cannot remove formulas saved by another one. A lock file `.curves.lock` keeps two windows from doing this at the same time; the system releases it after a crash. If a formula is changed in two windows, both versions stay. For other settings the last save wins. If the profile became unreadable in the meantime, for example because a newer version wrote it, the save fails and the file stays as it is. A formula that could not be saved is saved together with the next one.

### Profile recovery and Windows link handling

A final Windows access/sharing denial on canonical profile replacement is reported without deleting or changing the old file. Access-denied (5) is not retried; sharing/lock failures (32/33) have bounded retries. Only an explicit **Details → Save to a new file** click may create a new validated generation in the same allowed profile folder. Do not retry if the security product reports an active threat: stop and inspect the detection details first. No permissions, ACLs, attributes, antivirus policy or protection settings are changed. If the folder/new file is denied, the app reports the error and retains the original data.

The recovery version is published atomically without overwrite (Windows MoveFileExW write-through without REPLACE_EXISTING). A validated version becomes authoritative for later saves; each later version is also immutable. Restart selects the newest valid strictly named `curves-v1-*.json` generation, ignoring malformed, unknown, symlink and temporary files and falling back to the original if no valid generation exists. The original is never removed. Cleanup retains at least the newest eight snapshots and any older generation with different formulas or selection; only validated redundant versions older than the verified latest may be removed. Concurrent publications have unique names; no generation is overwritten.

The published Rust binary uses ShellExecuteW on Windows only for the two fixed owner-approved HTTPS link constants. The pinned `open 5.3.2` implementation of `open::that` previously launched `cmd /c start` with hidden console flags; this Windows handler no longer invokes a command interpreter. This is normal native shell handling, not an antivirus workaround or a claim that the reported Bitdefender detections were false positives. A blocked link is reported, not retried. Actual threat identification requires the detection names/paths from the owner. Non-Windows keeps its normal opener, and no link is opened by tests.

Diagnostics is a bounded graph panel at the lower left, with a scrollable text fallback on small windows. While enabled, the lower controls and menu heights reserve its bottom band; F hides all overlays except the dim Fade control. Windows runtime and actual security product acceptance remain separate from any cross-build/synthetic evidence.

### R12–R16 follow-up verification

Chase follows exactly behind the mathematical point with its existing smoothly transported orientation; removing the old fixed vertical eye offset centers the luminous head even at 16×. Comet uses a stronger warm-white 3–5-pixel core, a curved short tapered glow and sixteen independent fading world-space sparks, rather than a fixed trail of dots. Formula rendering separates aligned equation groups and indents continued rows. Diagnostic overlay now reserves a lower-left band; menu and controls remain separate at small resolutions, F hides all UI. Capture-only flags include `--capture-zoom N`, `--capture-diagnostics`, `--capture-size WIDTHxHEIGHT` (width divisible by 64); these do not fabricate real display FPS.

Windows opens only the fixed approved HTTPS Donate/GitHub links through ShellExecuteW, not the command interpreter. The pinned open dependency is non-Windows only. Profile access denied never triggers a silent new-profile action; the user may explicitly choose the safe no-overwrite recovery, preserving the original and validating a newly published version. Actual Windows acceptance for R10 and Bitdefender detection R16 remains open; this build is not antivirus clearance. 41 combined release tests, formatting and native Linux/Windows cross-compilation succeeded; actual software Vulkan captures verified R12–R15.

## Native iterative map (R17)

**Sin-Cos Map** uses the owner's exact simultaneous recurrence:

```
x[n+1] = sin(x[n]^2 - y[n]^2 + a)
y[n+1] = cos(2*x[n]*y[n] + b)
z[n]   = 0
```

Defaults are exploratory, not supplied by the owner: a=0.7, b=-1.6, x0=0.11, y0=0.13, 384 iterations. These were selected by a numeric parameter grid scan for broad, structured sample coverage with relatively short successive links; actual native visual checks at phases 165 and 720 now verify the resulting Gold and Blue two-lobed map. Each next pair is computed from the same previous pair in f64. The chosen values are editable in the normal collection editor and can be saved locally or exported as JSON. Parameters a,b are finite numbers in [-100,100], x0,y0 in [-10,10], and integer iterations are bounded to 32–2048. No scripts or arbitrary recurrence expressions are executed. This native-only schema is in `native/rust-prototype/collections/` to leave the existing Legacy parametric collection/validation untouched.

The display normalizes the finite sampled coordinates into the existing scene units, with z=0, and joins only consecutive iterates by straight segments. Interpolation is a display operation, not a new iteration or a fitted continuous curve; it does not apply the parametric-path wobble or spline. The trace travels from the seed to the last computed iterate, then retraces the same finite sample sequence as an animation (not a numerical inverse of the map). The one-traversal history and mesh aligned to iteration boundaries avoid repeated overlay saturation and skipped iterates. XY is the initial view; XZ/YZ naturally collapse to a line because z=0. Existing parametric formulas retain their original semantics.

### R17 integrated evidence

The actual native `--curve "Sin-Cos Map" --capture` yields a planar two-lobed map; identical parameters/phase produce a pixel-identical repeat capture. Gold/Blue normal views, recurrence editor, Settings and a persistent 12-frame Chase 16× sequence through the finite traversal turnaround were captured. The inner bright center varied ~1.32 pixels horizontally and 0.38 vertically in software Vulkan captures; angular corners remain true discrete-iterate edges. 45 native release tests, including typed no-overwrite export round-trip, numerical first updates, grid alignment, settings/profile, WGSL and previous regressions, passed. Current Linux release and Windows cross-release builds succeeded; actual Windows execution/antivirus clearance are not claimed.

### Secondary monitor blackout (R21)

Fullscreen uses a single monitor plan from the existing physical-size/pixel fallback selection. The chosen monitor renders the full scene. Other connected usable, non-mirrored outputs receive a borderless fullscreen surface with a single opaque-black clear, no formula, UI, depth texture, shaders, scene animation or continuous redraw. The windows are created inactive and initially hidden where supported, cleared before visibility, and then refreshed only on expose/resize/unocclude. They reuse the scene GPU device where compatible; a different adapter is opened only if required for a secondary output. Exact physical monitor positions and sizes are passed to winit, including negative origins and mixed DPI. Compositor-specific focus/visibility hints may differ on Linux/Wayland; cloned displays cannot be blacked independently.

Esc on either scene or black windows, any window close or secondary rendering failure closes the entire session. A monitor topology/geometry/DPI change while fullscreen safely closes all windows within the normal half-second check; the next launch selects the new topology. No physical display power, OS settings, lock screen or authentication changes. Configuration, embedded preview, explicit window mode and offscreen captures never create auxiliary windows. One usable display means no auxiliary windows. Runtime acceptance still requires an actual dual-monitor Windows session, including different DPI/negative coordinates, unplug/replug, Esc from black window, and return of the original desktop. The headless GPU test checks opaque-black pixel bytes, not actual compositor visibility or focus.

### R18–R22 UI and frame pacing

Diagnostics occupies the rectangle immediately to the right of Track Point and Fade; the graphs grow upwards into at most the lower half of the window, with scrollable 12.5px text in small windows. The lower anchor keeps control and graph alignment. Fade starts in Auto: after 3 seconds idle all overlay UI fades completely out over 250 ms, including the Fade control; pointer/keyboard activity restores it immediately. Auto idle submits no overlay widgets or hit targets, and does not change the scene. Click Fade to cycle Auto → Hide → Always → Auto; the small hollow/filled indicator distinguishes Auto/Always. F independently toggles figure-only, restoring the previous visible mode. Hide leaves the dim clickable eye available. Settings, editor and tour stay readable. The mode is session-local (a new launch starts Auto). `--capture-idle-seconds N` is bounded offscreen evidence only. Palette options are in Settings directly below Point effect. The selected swatch is marked by a circle, while keyboard focus or hover has a separate rounded-square outline. `--capture-palette` opens the Settings palette in offscreen capture.

Comet and Star use compact natural pixel-space lighting: graduated warm core/halo, soft tapered comet glow and variable independent particles, or subtle stable Star diffraction. At tight zoom/track modes the renderer no longer layers a fixed 60Hz wake timer over FIFO presentation; actual display cadence paces acquisition. Ordinary orbit retains anchored 30Hz deadlines, skipped missed periods rather than catch-up bursts. Successful presentation-call interval diagnostics include p95, max and relative gaps, not measured display-refresh FPS. 360 real software-Vulkan frames at simulated 60Hz through seams/turnarounds confirmed a continuously bright central point; real Windows strobe acceptance remains open.

R21 clear-only secondaries also verified 512 opaque RGBA pixels in actual GPU readback. 52 native release tests passed; Linux release and Windows cross-release built. No physical Windows multi-monitor execution or antivirus clearance is claimed.

### First-run tour

Full-screen and `--window` launches show a four-step card (`src/tour.rs`) that points at the real controls while the scene keeps running. It repeats on each launch until **Don't show again** is ticked; the choice is saved at once, because Esc ends the program. It is an empty `tour-seen` file next to the profile, so builds without the tour still read `curves.json`. Settings → **Show tour** replays it. A tour that started by itself closes after 45 seconds without input. It never appears in the system preview, over the collection editor, with `--focus`, or in captures unless `--capture-tour 1-4` asks for a step.

### Settings menu layout

Settings opens directly below its gear button and, like Collection, replaces the formula while it is open. Top to bottom: save problem (only when there is one), Point effect, Movement speed, Advanced (collapsed: Show on and Show diagnostics), Show tour, GitHub and Donate via PayPal as quiet links with Donate last. A save problem says what failed and that changes will be lost on closing; **Try again** repeats the same save, and the system error, file path and **Save to a new file** are under Details. A new file is still written only on that explicit click.

### Fullscreen screen selection (R27)

Settings → Advanced → Show on offers Largest screen (automatic) or a connected screen. The list is ordered primary first, then desktop position and name, with the resolution and the system display name where it is readable (Windows device paths such as `\\.\DISPLAY11` are left out); these labels are not necessarily Windows Display Settings numbers. Selection is remembered by available monitor identity, not list index, and applies on the next fullscreen launch. If the screen is disconnected, Auto chooses the largest available display without discarding the saved preference; reconnect and relaunch to restore it. Mirrored outputs appear once. Configuration, preview and windowed mode are unaffected. Other fullscreen displays remain black. Actual dual-monitor Windows selection and persistence require owner verification.

### Performance budget and optional paired capture benchmark

Every rendering iteration must compare the old and new binaries on identical
workloads. Maximum acceptable increase is 20% each in p50/p95 frame intervals,
CPU consumption, peak memory and GPU metrics where actually measurable.
Retain runs that exceed the budget; repeat noisy cases with longer paired
measurements and revise or reject if confirmed. See WORKLIST R25 and
PERFORMANCE-R23-R28.json for actual software-Vulkan results and limitations.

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

If diagnostics.log cannot be written, live metrics continue and the original
error remains visible. Turning diagnostics off and on retries the same path
explicitly. Do not modify security permissions or bypass antivirus restrictions.

### Dust wake and line stability (R31–R33)

Comet uses a bounded world-space dust history with independent emission inertia, soft age-dependent falloff and a compact nucleus; Star remains separate. It is an artistic motion trail, not a physical solar-wind simulation. Older line coverage is energy-preserving at subpixel offsets and the history cache advances in a bounded ring. Diagnostics has up to 1.5× its previous width and displays cache update metrics. `PERFORMANCE-R31-R33.json` contains paired raw results and actual native motion-reprojected brightness analysis. The +20% resource budget is enforced in these measured software-rendering workloads; physical Windows display pacing, GPU usage and antivirus acceptance remain unverified.

R34–R35: Comet appearance is now smoothly adapted to projected local folds and zoom; ordinary-scale core and dust are more compact around tight star tips without formula-specific exceptions. Independent sparks persist longer with narrower transverse velocity and age-dependent projected extent. Star rendering is unchanged. Actual matched screenshots and 120-frame native apex/Chase sequences verify the smaller ordinary glow and retained close-up white nucleus; physical Windows display acceptance is separate. Paired resource receipts are in `PERFORMANCE-R34-R35.json`.

R36: measured curvature redistribution spends more of the existing vertex budget at actual tight mathematical turns; the source atlas automatically increases only for high source-chord deviation. Real phase and curve geometry remain separate from mesh coordinates, the periodic ring remains bounded, and discrete recurrence vertices remain exact. Dense reference projection tests enforce the chord-error regression for all seven continuous built-ins at ordinary, Center and Chase views. `PERFORMANCE-R36.json` retains the rejected slower iteration, optimized paired cold/steady gate against the previously delivered build, actual motion metrics and limitations. The exact owner screenshot phase is unknown; this is not physical Windows display qualification.

PR #20 integration: Settings opens compactly under the gear, formula hidden while open, with Advanced and final GitHub/Donate links. Explicit new-file recovery keeps its retry target after later setting changes or failed validation; the protected original stays byte-for-byte unchanged. Actual 320×240 scroll test reaches both bottom links. The older separate unsaved-formula issue #21 remains open. On the R36 base, 76 release tests, actual GPU readbacks, fmt and Linux/Windows x64 builds passed. `PERFORMANCE-PR20.json` retains the matched software-rendering gate (four workloads, maximum +8.3%; Settings p95 −18.3% at 1280×720 and −10.3% at 320×240); physical Windows/AV acceptance was not performed.

### Render work reduction

The renderer keeps all exact cached curve samples, phase history, antialias widths, compositor blend and animation cadence. Complete 256-chord blocks have conservative world bounds including both shared endpoints; only blocks entirely outside one padded view plane are skipped, partial blocks and exact moving head are retained. The original shader, six-vertex triangle list, depth target, interface pass and pixel geometry are retained. The isolated change is CPU conservative draw-range culling at high detail; ordinary view avoids even bounds aggregation. Additional shader/instancing/depth changes were trialed and discarded after ordinary Orbit timing concerns. No resolution, FPS, curve detail or visual quality reduction. Actual Iris Xe utilization needs local process-level GPU measurement. Tests compare culled vs unculled GPU frames and conservative bounds; matched baseline/candidate measurements are below.

Optional owner-side measurements: `Benchmark-Native.ps1 -Baseline <trusted-path> -Candidate <trusted-path> -Frames 24 -FullHd` includes 1920×1080 normal and 16× Chase with visible UI alongside existing workload captures. This readback benchmark includes disk I/O, not display FPS or GPU utilization. For actual per-process GPU engine usage, start only a trusted build manually in the selected scene, with UI visible, and find its PID in Task Manager. Run `Benchmark-Gpu.ps1 -TargetPid <PID> -Variant baseline -Scene Center -Zoom 16 -Resolution 1920x1080 -Seconds 30` from PowerShell; repeat with the trusted candidate, identical monitor, resolution, palette, speed, curve and camera mode. Repeat normal (`Orbit`) and max Chase (`Chase`, zoom to 16× manually) if desired. The observer never launches or stops an executable, changes settings, accesses external services, or restores quarantined files. It queries local locale-neutral CIM GPU Engine instances, records individual engine metrics and the highest observed engine (not adapter-wide utilization), normalized process CPU and working set. Missing CIM readings remain unknown; scene/resolution labels are owner-reported, so record the actual diagnostic FPS separately. Output remains local JSON; inspect before sharing. Neither script overrides Windows antivirus/security. The ignored Rust test `paired_render_work_benchmark` measures serialized native scene pass time without frame readback, optional GPU timestamps and submitted segment ratio at 1920×1080 and 3440×1440; it is not an Iris Xe measurement.

### R37 final verification

The final culling-only build was tested against runtime 704d2671 (latest feature docs base 0e190c33, same runtime). Both native Linux and Windows x64 cross-release built; 77 tests passed, zero failed, one ignored explicit benchmark was run separately. In software Vulkan (Mesa llvmpipe CPU adapter, not Intel Iris Xe), 60-frame ABBA scene benchmarks measured GPU-pass p50/p95 at 640×360 Chase 66.35/99.65 → 38.21/44.82 ms and 1920×1080 Chase 65.08/94.59 → 38.10/43.37 ms. Only 17.55%/16.57% of exact high-zoom segments are submitted. Ordinary render path stays identical: normal GPU p50/p95 5.85/10.70 → 5.73/7.40 ms (640) and 6.25/8.70 →5.67/9.02 ms (1920); worst serialized p95 change +15.75%. Total process CPU 16.59→12.69 s; peak RSS 193348→196356 KiB. Isolated cold-prepare micro-time at 1920 normal 0.52→0.76ms and high steady CPU prep +~0.06ms, not whole-app cold start. Earlier instancing/depth/shader experiments discarded; raw trials and limitations in PERFORMANCE-R37.json.

Actual 1920×1080 visible-UI Trefoil Garland Comet normal and 16× Chase captured 24 frames each in ABBA: all 192 file hashes matched (48 unique matched frames). Whole-process to first offscreen image includes adapter init, four warmup frames and file I/O: normal base 336.50/134.66 ms vs candidate 140.23/143.69 ms (first base outlier; reverse +6.7%), Chase base 427.53/423.73 vs 361.28/318.17 ms (-20.2% mean). Additional 18 actual pixel-identical high-zoom cases at 1280×720 covered every built-in figure in Center and Chase and Christmas/Sin-Cos seam/turnaround. No actual Windows launch, physical monitor or Iris Xe utilization assertion, no antivirus clearance. The optional local observer must only attach to an already-running trusted build.

### R38–R41 (next draft after R37)

Movement speed now has a shared 0.10× minimum, 0.60× default and 2.00× maximum including profile persistence. Maximum zoom is 64×; Center still selects maximum, Chase starts 3×, and exact capture-only XY/XZ/YZ are available. The GPU ring cap and R37 conservative culling have not been increased; only high-source-curvature geometry receives extra formula atlas samples, with mathematical reference verification at 64×. Star now uses independent radial world-space sparkler emission with smooth fade, separate from the unchanged Comet. The subtle deterministic screen-space star field is distributed across all curves, behind overlays, and disabled in F clean mode. Physical Windows monitor, GPU engine and antivirus acceptance are separate. See `PERFORMANCE-R38-R41.json` for measured iterations, cold/stress data and actual motion/reference receipts.


### R42. Radiant Star

The main Star is now a luminous optical star rather than a tiny point with separate sparks: white-hot core, graduated cobalt/cool-blue halo subtly tinted by the curve, long fine vertical/horizontal diffraction and four weaker diagonal rays. The original independent radial particles, Comet and cosmic background are unchanged. The effect occupies one bounded head quad (88 logical-pixel half-extent, viewport-scaled 0.68–1.45); no extra particles, texture or scene pass, and no time-based brightness oscillation.

Two actual native iterations inspected: V1 brighter nucleus/long rays; V2 stronger blue atmospheric halo and refined diagonal spikes. Actual 1280×720 Gold ordinary, Garland Chase16/64, Blue Center64 before/after; actual 24/24 pixel-identical Comet captures across all eight built-ins at 1×/16×/64×, all eight Star64 cores peak 255. Two actual 120-frame matched-motion sequences (Gold ordinary and Garland Chase64), white min-channel peak 255 on every candidate frame; new halo bright-pixel median 986 and 2590. Isolated GPU test measures white core, blue halo, fine ray and dark outer boundary.

81 locked release tests passed (one ignored measuring test); native Linux x64 and Windows x64 cross-builds passed. R25 actual matched software-Vulkan ABBA (4 CPU affinity, same fixed profiles, 48-frame then retained/repeated noisy cases with 120 frames): final six workloads accepted max +11.34% p50, +10.27% p95, +6.09% CPU, +3.54% peak process RSS, +4.05% first-frame. Initial V1 p95 +34.46% retained (long rerun +7.79%); final short normal Star +53.64% p95 and Comet first frame +44.16% retained (long repeat −5.70%, −10.85%). Full raw measurements, exact binary hashes in `PERFORMANCE-R42.json`. These are offscreen software-renderer results, not physical GPU utilization or display cadence. Real Windows acceptance remains open.

### R43. Christmas Star preset

Settings → Point effect now offers Comet, Star (the approved static R42 optical star), and Christmas Star. The festive preset keeps the exact R42 white-hot core, graduated blue halo, radial sparkler and cosmic background; independent, continuously varying four diffraction-axis lengths make the fine rays extend and retract slowly, not flash. No effect or camera defaults changed. The four smoothly varying uniforms are evaluated once per frame (periods 3.6–7.6 seconds), not in each pixel; the same bounded head quad, particles and render passes are reused. The existing profile field stores the label `Christmas Star`; old `Star` remains recognized and unknown labels still fall back to Comet. The third radio row remains visible and keyboard-selectable in the compact 320×240 Settings overlay.

Actual isolated GPU head readback, 241 frames at simulated 60 Hz: horizontal measured ray endpoint 28–48 px, vertical 35–51 px, each adjacent change ≤1 px, white core 255. Two actual native 240-frame sequences Gold ordinary/center and Garland Chase64, white core peak 255 throughout. 48/48 exact matched frames of existing Star/Comet on all eight built-ins at 1×, 16×, 64×; background-only region identical. 82 release tests passed (one optional benchmark ignored), Linux x64 and Windows x64 cross-build. The capture-only CLI frame bound was extended to 360 for longer motion evidence; runtime remains unchanged.

R25 measured on software Vulkan llvmpipe with four-core affinity and matched ABBA readback runs, 120 frames each, against exact R42 base `62e4a613`. Accepted maxima: p50 +12.80%, p95 +4.84%, process CPU +8.85%, process RSS +0.43%, first-frame +8.99%. Retained V1 64× initial p95 +32.03%/cold +24.70% (repeat −12.47%/−23.51%) and final 16× p95 +25.69% (independent repeat −11.67%). Full raw runs in `PERFORMANCE-R43.json`. These measurements are not physical GPU utilization or Windows display cadence; Windows and antivirus acceptance remain open.

### R44. GPU optimization without lower image quality

This draft keeps the original R43 appearance, paths, source sampling, camera, scale, presentation pacing/FIFO, and all particle effects. It does not cap FPS, reduce output resolution, or decimate any visible geometry.

The direct triangle path is retained for sparse views. Dense views reuse the four distinct corner indices in each exact quad via a 192 KiB local uint16 triangle-list index template, with original triangle vertex order preserved (including clipping). At highly zoomed sparse views a secondary conservative 32-chord AABB tier narrows the existing 256-chord R37 culling; packed visible mini-block IDs preserve original sample and phase indices, skip only completely outside bounds, retain sorted draw order and always draw the moving head precisely. For direct/indexed draws, a binary search skips the oldest part whose fragment strength is mathematically below the existing discard threshold. At freshness .07, upper-bound strength × value < .0014 < shader .002; actual cutoff .065 leaves numerical margin. The source curve and visible widths, phase, colors, glow, cusps and recurrence grid are unchanged.

The independent shader split, CPU Garland lookup, and triangle strip trial were not retained: split regressed software timing, LUT gave no compelling benefit, and strip's clipping order changed some sparse pixels up to 65/255 even though it was fast. V6 indexed triangle-list variant restored the original triangle order, but extra pipeline compilation increased whole-app first-image times by 39–40% in normal view. Final V7 shares the exact two compact modes in one triangle-list pipeline and reuses the direct pipeline for effects; there are no additional pipeline compilations vs baseline. Actual GPU readback compared with full direct geometry and live zoom/follow changes, actual 288/288 native matched frames (byte-identical across all eight built-ins and all three effects including dense Chase3, Garland/Gold, recurrence/period seam; exact 1920×1080 and 3456×1440 capture alignment), and 83 release tests passed (one optional benchmark ignored). See `PERFORMANCE-R44.json` for final paired raw metrics and `PERFORMANCE-R44-EXPERIMENTS.json.gz` for all prior raw trials, including discarded startup/visual regressions.

Measured actual render-pass timestamps, CPU preparation and serial wall time in matched ABBA software-Vulkan llvmpipe tests (4-core affinity; real 1920×1080 and 3440×1440 targets; Garland Christmas tree / Christmas Star, Orbit1 and Center/Chase3/16/32/64; 60 frames each, 120-frame independent repeats of noisy cases). Final accepted scene GPU p50 improved in every case: −45.14% to −2.22%; p95 −50.82% to +2.73%. FullHD Chase16 27.01→17.91ms GPU p50, ultrawide Center3 42.91→23.54ms, Center16 21.92→14.51ms, Chase3 48.54→28.33ms, Chase16 29.56→16.27ms. Serial wall p50 and p95 improved in all accepted cases. Process CPU −18.40%, peak RSS +1.78%; repeat CPU −17.64%, RSS +2.18%. Distinct vertex indices / submitted direct vertices reduced 6.21–88.03% (not a hardware shader invocation counter). Original FullHD Orbit1 p95 +35.43% and cold micro-prepare outliers remain recorded; repeat Orbit1 p95 −5.50%, all accepted cold micro-prepare deltas within +20%. Actual native whole-app first-image ABBA ordinary 198.41→209.85ms (+5.77%), Chase3 314.77→244.89ms (−22.20%), Center64 199.31→209.23ms (+4.98%), maximum startup CPU +6.93% and RSS +2.98%. No physical Iris Xe utilization, Windows display timing or AV acceptance claim.

Reference methods: [Intel Xe-LP optimization guide](https://www.intel.com/content/www/us/en/developer/articles/guide/lp-api-developer-optimization-guide.html) (geometry culling and redundant work), [Khronos Vulkan timestamp queries](https://docs.vulkan.org/samples/latest/samples/api/timestamp_queries/README.html) (top-to-bottom pass timing; not separate overlapping stage estimates).

#### Physical Windows A/B

Run only a trusted build permitted by your security software. Use the same monitor, resolution, refresh rate, Christmas tree/Garland/Christmas Star, 0.60× speed, same camera mode and zoom in both binaries. Allow the renderer to settle. In Task Manager Details identify the running MathSaver PID; check Settings diagnostic FPS and frame interval (don't alter monitor refresh or FPS). Optional included local observer reads process-only counters; it never starts/stops/exempts a program. From the extracted archive's folder, in a PowerShell command window where scripts are permitted:

```powershell
.\Benchmark-Gpu.ps1 -TargetPid 1234 -Variant baseline -Scene Chase -Zoom 16 -Resolution 3440x1440 -Seconds 30
.\Benchmark-Gpu.ps1 -TargetPid 5678 -Variant candidate -Scene Chase -Zoom 16 -Resolution 3440x1440 -Seconds 30
```

Replace the example PIDs and scene/resolution labels with observed values. Run baseline/candidate/candidate/baseline; use the observer included in this archive even when observing the prior binary. Return the four generated JSON reports and note diagnostic FPS. Reported scene values are operator-supplied; missing GPU counters mean unknown, not zero. The highest process engine utilization is not total adapter load. Do not change execution policy or antivirus settings to run the optional observer.

### R45. Combined integration and mandatory resource regression checks

R44's optimized GPU source and WGSL stay byte-identical; #24's settings icons, first-run tour, and #26's collection/security/validation work are integrated. Profile save now refuses to write without an acquired lock, keeps explicit new-file recovery intent through later Save locally, and preserves distinct collection slots during concurrent edits. No FPS cap from the rejected #27. The Legacy viewer remains an offline fallback.

The repository-wide development rules now require **zero confirmed resource regression**, replacing the historical +20% R25 ceiling. See root AGENTS.md, CONTRIBUTING.md, and the paired CI harness under `ci/`; a deterministic resource increase, confirmed/inconclusive timing regression, missing timestamp/workload or failed test is not a pass. The software-Vulkan runner is useful for exact matched geometry and paired timing, not a physical Iris Xe utilization/FPS/antivirus qualification. Raw local integration measurements (including rejected/noisy experiments), adapter/hardware limitations, exact executable hashes and visual comparisons are in `PERFORMANCE-R45-INTEGRATION.json` and `PERFORMANCE-R45-EXPERIMENTS.json.gz`. The 97 release tests and actual 132/132 matched figure-only native readback frames passed. A single formula layout cache avoids parsing/fitting every frame; its key includes exact formula, bounds, color and live font-atlas identity, invalidating on font/DPI changes. All 162 matched full-UI readback frames across eight figures, Settings and tour remained byte-identical to the uncached integrated build. Three bounded static projection meshes now reuse the exact egui tessellation, strokes, clipping and antialiasing, invalidating on the curve revision/view/viewport/color/DPI/options, with the original path for recurrence/hidden/debug cases. All 186 matched full-UI readback frames across eight figures, planar views, Settings, tour and F were byte-identical to V2. V1/V2 were rejected for confirmed full-capture workload regressions; V3 full-app strict local five-block ABBA (120 frames) had no confirmed or inconclusive regressions (Center16 CPU −3.19%, p95 −7.88%; Normal CPU −2.27%, p95 −6.65%; other positive deltas overlapped observed baseline/candidate variability). All raw attempts retained. Linux x64 release build and Windows x64 cross-build passed. Actual Windows dual-monitor/display/AV and physical GPU acceptance remain open.
