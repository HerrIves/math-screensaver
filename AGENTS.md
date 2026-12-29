# Development rules

These rules apply to the active native Rust product and the preserved Legacy
reference. Do not silently relax the owner's acceptance criteria, add a
dependency that requires installation at runtime, change security/lock-screen
behavior, or publish private files.

## Product scope and Legacy freeze (owner decision, 2026-12-27)

- The Legacy web renderer and its Windows, macOS and Linux hosts are frozen at
  `9d0084b81c607d8f8f366fa85e6fa3487bd26c74`. Keep their source, reproducible preview, seven
  collection entries, build scripts, tests and history intact as an archived
  read-only development reference and fallback; no new Legacy features or
  porting work. Any exception requires an explicit new owner decision.
- Active development uses one shared native Rust renderer and UI for Windows,
  macOS and Linux, all first-class targets, with each platform's own system
  integration. Build the new macOS version on Rust, not the frozen WebKit host;
  use the existing native Rust Linux viewer/host as the Linux product path.
  An offscreen build/test does not establish physical desktop or lock acceptance.
- Owner-authorized path-only relocation (R66): the archived browser source,
  preview, scripts, checks, installation/verification records and old system
  hosts now live under `legacy/`, including `legacy/native/{windows,macos,linux,windows-tests}/`.
  This is the sole exception to the frozen paths; only necessary path wiring
  may change, not Legacy functionality or validation. The seven canonical
  files in root `collections/` remain frozen and shared by Legacy and Rust.
  New shape contributions belong in `native/rust-prototype/collections/`;
  the Rust build reads both that directory and the frozen root shapes.
- Keep existing Legacy validation and CI gates running; the freeze is not an
  approval to weaken checks, alter authentication/security, or remove fallback
  functionality.

## Resource regression gate (mandatory)

The owner requires **zero confirmed resource regressions on every iteration**.
This supersedes the former R25 +20% allowance in historical receipts. Those
receipts describe past experiments, not today's acceptance threshold.

- Before starting significant work, identify the exact target revision,
  affected scenes, resource measurements, and expected visible behavior.
- Before accepting a Rust-affecting PR, run `Check collection` (Legacy build,
  parser, and browser behavior plus Rust locked tests) and `Rust resource
  regression / Rust paired resource gate`. Set these as required checks in
  repository rules; a draft or an absent/timed-out check is not a pass.
- The paired gate uses the previously tested exact release compiler; the declared
  crate MSRV 1.89 remains a separate compatibility claim, not verified here.
- The paired gate compares the exact PR merge tree with the exact target SHA
  on the same runner, using the same Rust 1.101.0 release build, fixed CPU
  affinity, Mesa lavapipe Vulkan ICD, frame count, 8 warmups, curves/palettes,
  camera/phase trajectory, and 1920×1080/3440×1440 workloads. It uses
  GPU pass timestamps (mandatory), synchronous end-to-end rendering p50/p95
  (scene pass), CPU prepare metrics, process CPU, peak RSS, absolute submitted
  ribbon/vertex counts, and separate whole-application first-image captures.
  The latter include initialization, UI, readback and file IO. No GPU percentage
  or display FPS is inferred from these numbers.
- Scene measurement uses a dedicated ephemeral release binary importing only
  camera, curve and GPU modules with the same fixed harness; no app or libtest
  code layout. Full-app first-image measurements remain separate.
- A renderer that compiles a ribbon program for the current material and camera
  in the background is measured with that program, as the application draws after
  the compilation. The harness waits for it in the frame that needs it, leaves
  only this wait out of the frame time and records it as `GATE_PROGRAM`; the
  compilation stays in the process CPU, wall and RSS metrics. The harness counts
  which program each ribbon draw selects. The gate fails if any frame draws its
  ribbon with the shared program, if it finds signs of such a program behind an
  interface it does not know, or if the target has one and the candidate does not.
- Before grading A/B, measure the exact same baseline executable against itself
  (A/A), using three fixed alternating ABBA/BAAB blocks for **every** required
  workload and metric, including first-image and process measurements. For each
  metric, the maximum absolute observed paired median log-ratio and pooled
  log-ratio is the empirical two-sided measurement-resolution envelope. This
  is scale-free and symmetric on swapping the labels; no fixed allowed percent
  and no claim of a statistical confidence interval. Raw ratios, percent
  resolution and candidate differences remain in the evidence and log.
- Use alternating ABBA/BAAB; start A/B with two blocks. If any timing rises,
  repeat through five blocks, retaining every raw result. A timing increase is
  confirmed when the pooled median ratio exceeds the same metric's observed
  A/A envelope, at least four of five paired-block medians rise, at least three
  blocks have both candidate measurements above both baseline measurements,
  and at least three paired-block median ratios exceed that envelope.
  One outlier cannot conceal a repeatable increase. One run tests about 100
  metrics, so a single series confirms a random difference in about every
  seventh run. The gate therefore measures five fresh blocks automatically
  whenever a timing or memory metric is confirmed, and the increase counts only
  if this complete second series confirms it by the same rule. A metric that
  grew in only one of the two series is `not_reproduced`, a warning with both
  series in the receipt. Geometry growth needs no second series, and geometry
  that differs between the two series fails the gate. **Only a confirmed increase
  fails the gate** (owner decision, 2026-12-27: runner noise turned PRs without
  any Rust change red). Above-resolution but insufficiently supported positive
  effects are inconclusive: a visible warning, not a failure.
  Increases indistinguishable from measured A/A variation are reported as
  `not_detectable_with_current_runner`, **not** proof of zero change, and the
  actual resolution must be visible. If measured uncertainty exceeds 10% for
  total CPU/GPU/wall time or 2% for RSS, mark that metric
  `measurement_unreliable`, also a warning: these are maximum measurement
  uncertainty targets, **not** authorized increases. An increase that meets the
  confirmation rule above fails even when the metric is that noisy. State every
  warning in the PR; it is neither a pass nor a regression. Internal prepare timings are retained
  as diagnostics rather than separately gated, because preparation may trade
  work for lower total load; total CPU/GPU/wall/RSS and first-image metrics
  remain gated. Physical-machine testing remains necessary.
  If both measured executables (scene and full application) are byte-identical
  in target and candidate, nothing is measured: `identical_programs` with both
  hashes in the receipt.
  Deterministic submitted work counts cannot increase at all. Missing A/A/A/B
  metrics, changed adapter, nondeterministic geometry, unsupported GPU
  timestamps, unavailable baseline, or missing workloads fail closed.
- The gate takes its driver/harness from the target commit when present and
  executes it on both temporary trees. A PR's modification to gate logic does
  not certify itself; gate changes require separate review and explicit evidence.
  Do not tamper with the harness, select favorable phases, reduce resolution/FPS,
  omit effects, or lower image fidelity to get a green result. Keep raw receipts
  in GitHub Actions for three days; the log records the summary even if artifacts
  cannot be downloaded. No secret credentials are needed.
- The one-time first Rust PR into a `main` that contains no Rust renderer uses
  the owner-approved R44 commit
  `07ab82ee8f86e2d89fc010ad631cec3177177b55` as its explicit bootstrap
  comparison. A second explicit one-time migration is only for the target branch
  `experiment/rust-wgpu` at the exact reviewed pre-module pilot commit
  `0e6ac2956a453f2942a3994f3ec855ec6060e824`: its single-file renderer lacks the
  shared camera and GPU APIs needed by the parity harness. A third, exact,
  one-time integration is only for `feat/rust-full-parity` at commit
  `0e190c334021a21de5a153cfb98664beb99da805`: it precedes the already
  owner-approved R37–R44 optimization history. The old-target hosted gate
  genuinely failed; see [integration receipt](ci/INTEGRATION-BASELINE.md) for
  both timing improvements and confirmed increases. The owner introduced the
  zero-confirmed-growth rule prospectively after accepting R44. Compare this
  integration's **entire workload** with the same exact R44 snapshot, not with
  the superseded renderer. All three explicitly identified migrations require
  the exact original target and R44 to be ancestors of the actual integration
  tree. The parity migration additionally proves its original target is an
  ancestor of the approved R44 snapshot. No other old or incompatible Rust
  target can silently substitute a baseline. Subsequent targets must be
  measured without this exception. For a new
  32×/64×/Christmas Star workload missing on an older target, additionally
  compare that same workload with R44. If no comparable approved baseline
  exists, stop and establish one through review. Subsequent ordinary PRs compare
  to their actual target. The target's exact baseline and bootstrap choice are
  written in the receipt.
- Tests of the parser/decision rule are `python3 ci/test_perf_gate.py`.
  Run the same real gate locally on comparable Linux with official Mesa and
  Rust installed, from the repository root:

  ```sh
  python3 ci/perf_gate.py --base BASE_COMMIT --head CANDIDATE_COMMIT \
    --base-ref feat/rust-full-parity --out /tmp/mathsaver-perf-receipt
  ```

  Replace the refs with exact accepted and candidate commits; CI additionally
  checks that the head is the PR merge result. The driver uses detached
  temporary worktrees, locked release builds, and does not change your checkout.

## Graphics changes: method, evidence, and visual fidelity

1. Measure first. Identify if frame time is dominated by CPU submission, shader
   execution, vertex/fragment overdraw, bandwidth, memory transfers, or presentation.
   Use actual GPU timestamp queries when supported. Measure the same physical
   adapter/backend/driver and modes on Windows for acceptance; the software
   Vulkan gate is a reproducible regression proxy, not the user's Intel Iris Xe.
2. Avoid unnecessary work: proven-conservative padded frustum/near-plane culling
   of invisible chord groups; coalesce draw ranges; use indexed original
   triangle lists when appropriate. Keep partial/head blocks and additive
   triangle order. Compare actual rendered images to an unculled reference.
   Preserve R37/R44 conservative culling and avoid reintroducing instancing that
   regressed ordinary rendering. Use error-bounded adaptive tessellation and
   source-curve refinement; do not reduce mathematical geometry to save time.
3. Preserve continuity: shared endpoint normals, energy-preserving subpixel
   coverage, bounded append-only cache updates, deterministic bounded particle
   motion. Verify true cusps and recurrence edges remain exact. Keep stable
   camera centering, near-plane clipping, screen scaling, F behavior and
   secondary blackouts.
4. Profile shader variants individually; avoid needless computation, unused
   attributes, excessive draw calls and data uploads. Compare real timings
   before accepting any replacement; fewer theoretical vertices or instructions
   alone do not prove improvement. Keep discarded variants and their data.
5. For every graphics iteration, compare actual matched screenshots plus motion
   through turns and seams, all eight built-ins and relevant effects/palettes,
   normal and high zoom (including 32×/64×), and projections. If changing the
   renderer only, require pixel identity where expected; if the visible change
   is intentional, provide before/after and inspect it. Never pass by reducing
   visible quality, frame rate or resolution. Document the modes, dimensions,
   phase, frame count and resource evidence; use real screenshots, not mockups.
6. Windows acceptance: use the same physical GPU, driver/backend, monitor(s),
   resolution, mode, profile/curve/palette, speed and capture period. Use the
   local attach-only `native/rust-prototype/Benchmark-Gpu.ps1` for the process
   GPU engine counters and CPU/RSS; don't substitute Task Manager's system-wide
   percentage for this process. Verify actual monitors, .scr host behavior and
   security software. Do not restore quarantined binaries or bypass security
   controls. No upload or monitor/system setting change without permission.

Reference: Intel's official
[Xe-LP API Developer and Optimization Guide](https://www.intel.com/content/www/us/en/developer/articles/guide/lp-api-developer-optimization-guide.html)
and [Graphics Performance Analyzers shader profiling](https://www.intel.com/content/www/us/en/docs/gpa/user-guide/2025-1/optimize-shaders.html).
These inform measurement and optimization; actual application evidence is authoritative.

## Event-driven paused playback and static UI assets

- Freeze the logical scene clock, point phase, particles, camera and Auto dwell
  together when Space pauses playback; resume the exact state without a time
  jump. Keep the existing editor/preview and keyboard input exceptions. Freeze
  animation with on-demand redraws, not an ordinary full-rate render loop.
- Never call request_redraw in response to winit RedrawRequested even when
  egui-winit reports repaint: that creates a feedback loop. Wake on real input,
  topology/surface maintenance, pending Fade animation or visible UI needs;
  visible diagnostics refresh at 1 Hz, hidden or disabled diagnostics do not
  add paused frame work. Keep controls usable and the normal active render
  cadence unchanged.
- Compare equal 8-second windows of active and paused playback with the same
  scene, actual Space press/release, diagnostics off/on, present counts and
  process CPU; also exercise Auto dwell freeze/resume and input/Fade/topology.
  Record synthetic software results honestly; they do not prove physical watts
  or battery savings.
- Material preview thumbnails are a static atlas, decoded and uploaded lazily
  on first Settings open, retained for that application session. No per-frame
  texture writes, preview scene rendering or extra passes when closed/hidden.
  Verify real menu and tab clicks, first-open texture lifetime, compact scroll,
  and active/hidden rendered parity; preserve existing resource acceptance.
  Compact material swatches use a precomputed circular RGBA atlas from the
  recorded native strips; keep the exact generated asset reproducible,
  the preview diameter aligned with base-color swatches, and full accessible
  labels. Do not mask, generate or upload previews each frame.

- When a native shader compiler demonstrably fails on an oversized material
  branch, prefer moving exact per-palette constants to already-unused uniform
  components in the specific effect, retaining real shader interpolation. Do
  not hide a native crash by increasing stack reserves, relaxing physical
  adapter validation, reducing quality, or silently changing default behavior.
  Verify the default native executable on the actual failing backend, every
  affected ON/OFF mode, complete Auto transitions and unchanged uniform size.

## Bundled UI fonts

- Keep the two original licensed UI fonts (Ubuntu Light and Hack Regular)
  embedded from the verified locked source in the native executable. Disable
  upstream default fonts across the whole Cargo feature graph: no unused
  bundled emoji face, OS-font lookup, extra runtime dependency or downloading.
  Initialize the same two-family configuration before the first frame in
  live UI, native capture and UI tests. Preserve mathematical glyph coverage,
  Cyrillic, text layout and user-entered Unicode data; retain original font
  licenses in distributable packages. Verify actual binary font bytes and
  matched native screenshots, not only configured fallback names.

## Fractal context rendering

- Preserve exact existing formula identifiers, selected depths, serialized
  definitions, mathematical points, point phase, chase steering and camera
  transitions. For canonical Spatial Koch, Spatial Dragon and Recursive
  Nebula, the visible context may show their true ancestor geometry in
  addition to an exact animated trace. Do not invent branches or silently
  reinterpret a user's planar or imported formula. Finite cached recursion
  is not infinite geometry.
- Draw the context with a dedicated lazy lightweight pipeline in the same
  render pass; share the reserved unused tail of the existing GPU storage
  when active, prove live-ring and context intervals do not overlap. Upload
  context once per curve revision, not per frame. Use a short continuous
  fading trace at exact source-edge intervals instead of unnecessary
  subdivisions. Reveal real parent knots/actual nested helix levels at
  bounded detail; retain the selected curve and head trajectory.
- Count every added context segment and submitted vertex in the supplemental
  actual GPU comparison, including the low-zoom case. Use conservative
  padded common-plane culling of exact context endpoint bounds, and verify
  the resulting pixels against unculled rendering. Keep ordinary renderer
  appearance, frame pacing, palette/effect settings, UI, and both required
  resource gates unchanged. Compare matched camera modes, default and close
  zooms on the same baseline with A/A resolution; measure both GPU timestamps
  and whole process CPU. Physical energy acceptance remains separate.

## Ordered spatial trajectory presets

- Use actual finite recursively transformed line samples only; no extra shells,
  attached models, decorative branches, or raster-image approximations. Carry
  each source segment's local frame and normalize the entire connected path
  once. Retain every exact corner of the bounded approved recursion; the dot
  traverses those same ordered vertices at a constant edge interval and
  reverses at its finite endpoints. Do not promise infinite detail.
- Preserve old profile readability by using an exact canonical ordinary
  root-motif formula as the preset identifier, not a new unrecognized JSON
  enum. Older readers can parse the root; builds lacking the preset may use
  their ordinary fallback when it is selected. Never reinterpret an altered
  formula with only the same name. Keep the saved user's text/data intact.
- Static context is the same full mathematical route, not a second model:
  indexed existing line quads, lazy pipeline, exact point buffer upload once
  per revision in bounded reserved idle storage. Retain the existing moving
  point effects and exact discrete history; cull only conservative complete
  blocks and compare cull/uncull pixels. No quality/FPS/resolution reduction.
- In Chase, use oblique local ancestor orientation of these presets rather
  than following the tangent edge-on. Reuse existing bounded position and
  angular damping; verify the true point remains visible and old curves are
  pixel-exact. Record actual new-scene GPU/CPU/work counts separately from the
  unchanged mandatory paired gate; physical energy requires actual hardware.
- Reuse the already computed frustum view rows in the trajectory context
  vertex shader instead of repeating yaw/pitch trig per vertex; existing core
  and old context shaders are untouched. Verify matched native pixels (all
  nine trajectory modes/zooms/axes for each approved preset) and measure the
  actual new-scene cost rather than assuming a physical GPU power saving.

## Discrete changing-attractor presentation (R128 C)

- Discrete simultaneous recurrences are point clouds, never interpolated
  ribbons. The canonical Changing Attractor uses the actual previous x
  coordinate as depth; do not connect unrelated iterates, import a texture or
  attach a surrogate surface. Preserve existing Sin-Cos Map, Dragon, Nebula
  and all other scene definitions and rendering.
- Keep a bounded 48,000 actual-sample ring and integrate the parameter clock
  from logical elapsed time, not frame count. Upload only newly generated
  consecutive ring ranges (at most two writes); reuse existing curve storage
  exclusively while the point-cloud renderer is active. Invalidate ordinary
  path/context caches on deselection; optional pipeline/state must be absent
  for ordinary figures. Freeze sample history and camera together on pause.
- Center/Chase follow a smoothed distribution centroid with an independently
  smoothed orientation/zoom, not instantaneous chaotic jumps; the marker
  remains a real discrete sample and has no fabricated comet or chord trail.
  Small projections show actual sampled points, refreshed at a bounded cadence.
- Prefer one point-list vertex/pixel per actual sample. Fold palette and
  viewport invariants into per-frame CPU constants. Four-pixel weighted
  coverage of every sample was rejected after actual GPU-pass/CPU regression;
  preserve that experiment separately. Do not mask a resource increase by
  dropping sample density, resolution or animation fidelity.
- A canonical definition must be identified by the complete existing
  backward-readable formula. Older profile projections must select a known
  old built-in and the extension must retain the exact newer selection across
  older edits. Renaming or editing the definition remains the ordinary
  mathematical map. Run the normal locked tests and mandatory resource gate,
  plus actual native point samples, projections, motion and paired timing.

## Local electric discharge material (R125; Fork retired by owner)

- Append material IDs; never repurpose existing Lightning or Corona. Fork ID 18
  is retired; preserve Gap ID 19. Old Fork name or ID selects Gap on load,
  preserving the profile and all formula data. Do not retain Fork geometry. New
  electrical geometry is a strictly opt-in material, separate from the
  continuous mathematical ribbon. Create the small pipeline and 1 KiB
  endpoint buffer only when selected, release it on deselection; keep the
  existing ribbon shader, buffers, uniform ABI, and ordinary draw path intact.
- Use deterministic, bounded world-space geometry built once per logical
  event, not per frame. A Gap arc may connect only two actual, nonadjacent
  3D samples from recent visible
  history, never a screen-space crossing. Search at most three anchors ×
  128 candidates per event; skip the gap when no valid pair exists.
- Keep the 32-edge hard cap (26 Gap including contact sprites),
  one additive draw in the existing scene pass, smooth local 2.8-second
  fade cycle, and zero discharge draws during the idle portion. Do not
  add a bloom pass, full-screen flashes, re-sample on camera motion, or
  alter mathematical points. Spend the same geometry budget on detail near
  contacts; any high-zoom optical micro-detail must remain bounded and
  independent of frame time. Paused playback freezes the same logical
  clock and discharge.
- Measure supplemental overlay-off/on using the same palette and same
  executable with actual Vulkan GPU timestamps and paired A/A resolution,
  including high zoom, absolute additional geometry and process CPU.
  Do not equate this software proxy to physical GPU utilization or watts.
  The mandatory repository gates and physical-device acceptance remain.

## Background star visibility (R124)

- Background-star visibility is an intentional visual change. Increase only
  the existing deterministic star radii and brightness constants; maintain
  identical anchor positions/counts, parallax, independent smooth twinkle
  timing and palette-matched colors. Ordinary Garland bursts are slightly
  larger and brighter, still rare (at most four simultaneously), and use the
  same sky slots. Figure-only frames remain exact. No annual clock or event
  rendering is included in this test integration.

## Optional Tree clock and independent New Year deadlines (owner decision: refined B)

- Only the canonical Christmas tree can show the local clock. Each material's
  default is off except Garland, which is on. The Show clock checkbox follows
  Auto camera interval before Advanced on Tree. Persist explicit per-material
  choices atomically in the bounded separate tree-clock-preferences.json;
  leave the strict compatible curves.json schema and prior profile extensions
  unchanged. No clock or reserved clock viewport on other figures or when off.
  Read native civil time once per second only while the clock is visible or
  Garland is watching the independent New Year boundary. With the clock off,
  do not generate digit geometry or request paused redraws for digit changes.
- Refined B uses three thin geometric trajectories with sharp asymmetric
  triangular sweeps along explicit polygon strokes; no glyph font, textures,
  new GPU buffers, or permanent per-frame path resampling. Cache digit geometry
  and update only changed cells each second; cache the greeting per material
  and size, release clock/greeting geometry independently when hidden/expired.
  Auto Fade controls remain distinct from scene content; figure-only hides it;
  paused motion freezes while civil-time event expiry remains independent.
- Garland on Tree automatically celebrates local Jan 1 even with clock off.
  Fireworks expire at 00:01, independently timed greeting at Jan 2 00:00. With
  clock off and greeting present reserve only its upper space; outside the
  event a clock-off Tree uses its ordinary viewport. Annual bursts reuse
  existing sky slots and preserve ordinary mini-burst pixels; no new particle
  simulation. Advanced Preview simulates a two-second countdown then one minute
  of the event on the current Tree material, including temporary clock display
  when disabled; cancellation/expiry restores preference, never writes system
  time or profile. Deterministic capture injection verifies Jan 2 expiry.
- Verify native before/after screenshots, actual UI checkbox/preview click,
  palette switches, pause, restart, old-profile preservation, geometry budget
  and resource measurements separately; do not weaken gates.
