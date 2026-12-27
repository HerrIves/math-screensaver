# Architecture of the native version

How the Rust program in [`native/rust-prototype/`](../native/rust-prototype/) works. Running, building and visible behavior are described in its [README](../native/rust-prototype/README.md); the measurements behind the choices below are in the [verification log](history/verification-log.md).

## Source files

| File in `native/rust-prototype/` | Task |
|---|---|
| `build.rs` | Embeds every JSON file from the root `collections/` and from `collections/` beside it, Trefoil first |
| `src/main.rs` | Start, event loop, frame pacing, offscreen capture |
| `src/host.rs` | Command line, screen selection, black windows, Windows and X11 preview parents |
| `src/blackout.rs` | Clear-only surfaces for the secondary screens |
| `src/app.rs` | Interface: formula, projections, collection and editor, Settings, diagnostics |
| `src/tour.rs` | First-run tour |
| `src/math_layout.rs` | Draws formulas as mathematics; editor text and values are not changed |
| `src/curve.rs` | Formula parser, sampling of curves, the iterative map |
| `src/camera.rs` | Views, zoom, speed, Center and Chase tracking |
| `src/gpu.rs`, `src/trefoil.wgsl` | Curve buffer, culling, point effects, background stars, shader |
| `src/storage.rs` | Profile, recovery versions, export, the two allowed web links |
| `package.py` | Optional ZIP of a finished build with licenses and checksums |

The interface uses `egui`, windows use `winit`, and graphics use `wgpu`. `Cargo.toml` pins the exact versions.

## From formula to picture

1. **Parse.** `curve.rs` accepts only `t`, `pi`, numbers, arithmetic, brackets, `sin`, `cos`, `abs` and `sqrt`. Nothing is executed as code. An invalid draft leaves the previous curve on screen.
2. **Sample.** A parametric curve is evaluated at 5,760 steps. If the measured chord error is too large, it is evaluated again at 23,040 or 46,080 steps. The points are then spaced evenly along the length of the curve. The complete path is always 720 phase units.
3. **Distribute the mesh.** Where a curve bends tightly, a curvature-weighted grid moves vertices there. Phase, speed and colors do not depend on this grid.
4. **Cache.** Positions are kept in a ring buffer of world-space samples. Normally only new samples are added; a new curve or another level of detail rebuilds it. The exact moving head is a separate last segment.
5. **Draw.** The shader expands each segment into one ribbon with analytic edges that keep the energy of lines thinner than a pixel. Blending is additive. The scene and then the transparent interface are drawn in two render passes. The scene pass has a depth attachment, but the current pipelines neither test nor write depth.

Level of detail grows with zoom, screen size and Chase perspective up to 262,144 segments. The ordinary view keeps its smaller fixed budget.

The iterative map skips steps 2 and 3: its samples are the exact iterates, joined by straight lines. See [Iterative map](../native/rust-prototype/README.md#iterative-map).

## Work that is skipped

Nothing visible is simplified. The renderer leaves out only what cannot appear:

- From 16,384 segments, blocks of 256 segments that lie completely outside one padded view plane are not drawn. The bounds enclose the exact cached points.
- From 65,536 segments, a second level with blocks of 32 segments is used when it removes enough work. Dense visible ranges use an index buffer in the original triangle order.
- The oldest part of the trail is skipped where its brightness is below the threshold at which the shader discards it.
- The laid-out formula and the three small projections of parametric curves are cached until the curve, size, color, fonts or DPI change.

## Camera and point

Center holds the point in the middle of the screen; Chase flies behind it with a smoothly transported orientation, so there is no jump when the vertical axis would flip. Segments that pass behind the Chase camera are clipped in camera space and fade near it. Phase is stored in double precision, and a stalled frame advances it by at most 50 ms in close views and 100 ms in the ordinary view.

Comet, Star and Christmas Star use a bounded number of independent particles with their own speed and limited lifetime. Background stars are deterministic, at most 64, and hidden in the figure-only mode.

## Frame pacing

The ordinary view is redrawn 30 times per second from anchored deadlines; missed deadlines are skipped, not caught up. Close and tracking views follow the display through FIFO presentation. Hidden windows do not draw. Secondary black windows are cleared only when the system asks for it.

## Local data

The profile, its lock file, recovery versions and the rules for several windows are described in the README under [Several windows and one profile](../native/rust-prototype/README.md#several-windows-and-one-profile) and [Profile recovery](../native/rust-prototype/README.md#profile-recovery-and-windows-link-handling). The program sends nothing and opens only the two fixed links, on a click.

## Tried and rejected

Look here before repeating an experiment.

| Idea | Why it was rejected | Record |
|---|---|---|
| Limit the tracking views to 30 frames per second | The frame rate must not be lowered to save load | PR #27, closed; [R45](history/worklist-r01-r45.md) |
| Separate shaders per element, lookup table for Garland | Slower, or no useful gain | [R44](history/verification-log.md#r44-gpu-optimization-without-lower-image-quality) |
| Triangle strips with instancing | Changed some pixels at clipping by up to 65 of 255 | [R44](history/verification-log.md#r44-gpu-optimization-without-lower-image-quality) |
| Scene and interface in one render pass | More memory, or changed pixels | [R48](../ci/experiments/R48-render-pass/README.md) |
