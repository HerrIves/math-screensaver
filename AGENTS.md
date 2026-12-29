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
- Leave root `collections/`, `scene.html`, `preview.html`, `curves.js`,
  `editor.js`, `engine.js`, `build.py`, `donation-url.txt` and the old
  `native/windows/`, `native/macos/`, `native/linux/` runtime paths frozen.
  New shape contributions belong in `native/rust-prototype/collections/`;
  the Rust build already reads both that directory and the frozen root shapes.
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
  One outlier cannot conceal a repeatable increase. Above-resolution but
  insufficiently supported positive effects are inconclusive and block.
  Increases indistinguishable from measured A/A variation are reported as
  `not_detectable_with_current_runner`, **not** proof of zero change, and the
  actual resolution must be visible. If measured uncertainty exceeds 10% for
  total CPU/GPU/wall time or 2% for RSS, mark that metric
  `measurement_unreliable` and block: these are maximum measurement uncertainty
  targets, **not** authorized increases. Internal prepare timings are retained
  as diagnostics rather than separately gated, because preparation may trade
  work for lower total load; total CPU/GPU/wall/RSS and first-image metrics
  remain gated. Physical-machine testing remains necessary.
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

## Bounded recursive solid-surface presets

- A native-only canonical preset may provide a documented recursive spatial
  surface and continuous traversal, with a backward-readable root parametric
  formula. Match the exact complete canonical formula, not just its name;
  renamed/edited custom formulas retain ordinary formula behavior. Do not
  reinterpret existing persisted shapes or change their order, camera, or
  shader. Label the actual expanded route in the formula overlay.
- Cache the exact affine geometry at selection; use a single indexed depth
  surface in the existing scene pass, immutable vertex/index buffers, lazy
  pipeline creation and release on leaving the preset. Allocate detail only
  to the actually traversed child and grandchild; use bounded low-resolution
  context geometry and conservative padded common-plane culling of contiguous
  index strips. Preserve exact visible triangles; verify actual cull/uncull
  readback equality. No per-frame mesh regeneration, texture upload, raymarch,
  or reduced display resolution/FPS. Use derivative-filtered procedural
  filigree to avoid distant-pixel shimmer.
- Local-scale magnification follows the same finite mathematical route
  continuously, blended with existing Auto transitions; do not overwrite the
  user's zoom multiplier. Preserve head tracking, camera continuity, manual
  and automatic controls, and all prior figures' pixels. Ease finite route
  endpoints; label finite recursion honestly. Measure actual new scene load
  including surface indices, and keep the mandatory existing-scene paired gate
  unchanged. No physical energy claim from software rendering.
## Local electric discharge materials (R125)

- Append material IDs; never repurpose existing Lightning or Corona. New
  electrical geometry is a strictly opt-in material, separate from the
  continuous mathematical ribbon. Create the small pipeline and 1 KiB
  endpoint buffer only when selected, release it on deselection; keep the
  existing ribbon shader, buffers, uniform ABI, and ordinary draw path intact.
- Use deterministic, bounded world-space geometry built once per logical
  event, not per frame. Actual fork anchors are trajectory points; an arc
  may connect only two actual, nonadjacent 3D samples from recent visible
  history, never a screen-space crossing. Search at most three anchors ×
  128 candidates per event; skip the gap when no valid pair exists.
- Keep the 32-edge hard cap (31 Fork / 26 Gap including contact sprites),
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

## Seasonal scene and native clock

- Limit the Christmas clock and New Year celebration to the canonical
  Christmas tree with Garland. Use the existing canonical curve marker, not a
  name comparison. Keep the sky full-sized and reserve a proportional region
  underneath the tree for the clock without changing its mathematical
  trajectory, camera, inputs, profiles or the rendering of other scenes.
- Read local civil time from the native operating system, once per second only
  while eligible; do not query the network, change system time or save the
  preview state. The first minute of local January 1 is the real event. The
  Advanced preview is an independent, cancellable 60-second session trigger.
  The clock remains visible during ordinary Auto Fade as seasonal scene
  content, and manual figure-only mode hides it; the clock may wake a paused
  holiday scene at 1 Hz but movement and firework animation remain paused.
- Reuse the fixed 64 existing sky quads for staggered, smoothly expanding
  colored bursts, not a new particle simulation or buffer. Keep render
  passes and geometry counts of other scenes unchanged. Verify true native
  captures before, during and after midnight with deterministic capture
  local-time injection, actual settings-button interaction, Auto Fade,
  figure-only, pause and ordinary scene pixel parity. Check both the fixed
  resource gate and targeted full-app measurements; the scene-only gate
  cannot establish the overlay or one-minute celebration cost.


- Background-star visibility is an intentional visual change. Increase
  only the existing deterministic star radii and brightness constants;
  maintain identical anchor positions/counts, parallax, independent
  smooth twinkle timing and palette-matched colors. Ordinary Garland
  bursts are slightly larger and brighter, still rare (at most four
  simultaneously), use the same sky slots, and remain distinct from the
  separately timed annual celebration. Figure-only frames remain exact.
## Coupled-body trajectory presentation

- Preserve the original Newtonian integrator, masses, source step, p0
  normalization, numerical sample timing, finite endpoint easing, phase and
  tracked camera. For the canonical Three-body orbit, retain p1/p2 samples from
  the same integration step and normalize all bodies in the p0 coordinate
  system; never independently center or scale companion paths. Use identical
  endpoint time easings, and show companion positions at exactly the same
  phase as p0. Renamed or imported variants remain the old single-body
  renderer; the persisted formula/enum is unchanged.
- Cache the real orbital context as an ordered chord-error-bounded polyline
  of actual integrated samples, splitting at the largest world-space source
  deviation; no arbitrary polygonal fixed-stride loops. Keep one bounded
  static context in existing reserved storage, reuse the existing indexed quad
  template with exactly the same triangle order, cull whole conservative
  padded frustum blocks, and keep companion marker uploads to two vec4s per
  frame in the pre-existing unused tail. Do not add a render pass or ordinary
  scene shader/pipeline cost. Verify direct/indexed and culled/unculled pixels;
  use the existing lazy selection pathway.
- All three true paths also appear in cached side projections. Dim static
  context to preserve legible independent moving points. Draw only the new
  two simple markers each frame; do not rebuild projection meshes per frame.
  Compare measured new-feature work (including all context and markers) with
  the old p0-only scene, recording extra visual geometry honestly rather than
  claiming physical power or identical-scene resource certification. Keep
  mandatory existing-scene resource gates unchanged.
- Reuse the precomputed camera projection/culling rows within the coupled-body
  context pass rather than recomputing them for each block. Validate exact
  pixels before accepting such work elimination. Do not trade curved orbit
  fidelity for a coarser overview LOD: a 0.008 world-space chord tolerance
  produced visibly faceted curves; the 0.004 tolerance is retained at all zooms.
