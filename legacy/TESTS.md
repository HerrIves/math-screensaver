# Verification — archived Legacy WebGL preview

These historical verification records apply to the frozen Legacy fallback at `9d0084b81c607d8f8f366fa85e6fa3487bd26c74`. Its existing build, collection and browser checks remain mandatory; no new Legacy features are planned. Active native Rust evidence and the current resource gate are recorded in [Rust technical notes](../native/rust-prototype/README.md) and [development rules](../AGENTS.md).

Chromium 131.0.6778.0, Linux x86_64 headless, software SwiftShader. The browser test checks WebGL initialisation, scrolling, filtering, preview validation, local save and reload, JSON staging, view changes, tracking and Escape. From the repository root run `python legacy/build.py`, then `python legacy/test_build.py` (also requires Node.js) and `python legacy/test_ui.py`. Requires Python Playwright; set CHROME=/path/to/chromium to use another browser. The former `benchmark.py` (removed on 2026-12-27, kept in the [Git history](https://github.com/HerrIves/math-screensaver/tree/8cf96eea261fd32f6e99601c833870150a7d3144)) also needed psutil. It used three-second samples at 1280 × 720, counting submitted frames and aggregate CPU time of Chromium processes (100% per logical core). Summed RSS can double count shared pages.

|Mode|Before fps / CPU / MiB|Software preset fps / CPU / MiB|
|---|---|---|
|Orbit|26.8 / 780% / 400|20.3 / 221% / 393|
|Follow|30 / 788% / 413|19.9 / 207% / 405|
|Paused, after two seconds|Not sampled|0 / 1% / 401|

The software preset trades frame rate, sampling density and the outer glow pass for lower CPU use. This remains expensive on software rendering. No hardware GPU or power measurements. Short samples are diagnostic, not release thresholds.

Compared visually with the supplied reference, the three loops and black background are present, the strands are still narrower and less diffuse and the analytical side plots differ from the sketch. No native OS installation, idle or secure lock tests yet.

## 0.9 native checkpoint
- Windows x64 cross-publish succeeded with .NET SDK 8.0.428, WebView2 SDK 1.0.3405.78, PE32+ GUI. No Windows host available.
- Debian amd64 compiled, package extracted, linked dependencies resolved. Xvfb could not create a local socket in the executor. The GTK window and XScreenSaver embedding did not run.
- macOS build script passed shell syntax checking only. No Apple SDK or desktop available.
- Browser regression passed with native exit messaging added. No automatic idle, authentication or uninstallation result can be inferred from this.

## Current-version visual refresh
The draft includes viewport-sized canvas, transparent overlays, three camera states and a nonlinear trail width/brightness profile. `legacy/test_ui.py` checks full viewport bounds, close follow, chase, orbit restoration and taper endpoints. The native fullscreen entry point uses the ordinary scene; tests open the collection by clicking the formula, edit and save a curve, explicitly export its JSON, and leave via Escape, both with the normal URL and with a historical #saver URL. Native runtime interaction and real GPU performance need target-system verification.

## Stable tracking
The deterministic browser test checks immediate maximum zoom, frozen orientation while centered tracking advances, return of automatic orbit afterwards, and all six curves across the loop seam and open-curve turnaround. The chase camera must remain finite and orthonormal, keep the point in front and limit orientation changes per phase step. Equal-distance sampling is checked on Trefoil. Native desktop motion and physical GPU timing remain unverified.

## Figure-only and camera shortcuts
From the repository root run `python legacy/test_focus.py` against regenerated `legacy/preview.html` (same Playwright setup as above). The browser test checks F hides present and future overlay siblings, keeps the full-screen canvas animating, restores the previous overlay state and keyboard focus, and leaves camera cycling to G and the visible button. It also checks typing in inputs, textarea and editable content, modified/repeated keys, restoration of the open editor/draft, projection clicks, and Escape from figure-only mode. The normal browser test uses G for the camera cycle. Native host keyboard delivery remains a target-system check.

## Windows monitor selection
Run `dotnet run --project legacy/native/windows-tests/DisplaySelectionTests.csproj` for synthetic physical-size-vs-resolution, missing/invalid EDID, primary ties, negative origins, and EDID checksum tests. Target-system acceptance: on Windows with two displays choose a larger physical screen with lower resolution than the primary laptop display, set it left/above primary with different scaling, launch `/s` and verify the external screen is filled and other display is untouched; repeat with EDID absent or virtual monitor (pixel fallback), verify `/c` and `/p`, Esc, and password-protected resume. Cross-build and pure tests do not establish native placement or EDID lookup success.
