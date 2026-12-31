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

## Resource and release gate (mandatory)

Follow the owner-approved [release gate v2 policy](ci/RELEASE-GATE-V2.md).
Historical receipts retain their original thresholds and verdicts; they do not
retroactively become passing checks. The old gate remains authoritative until
the reviewed marker `ci/perf_gate_v2_active.json` exists on the protected target.

- Require `Check collection` (locked Rust tests and frozen Legacy validation)
  and `Rust resource regression / Rust paired resource gate` for Rust-affecting
  changes. Release additionally requires all four native platform builds,
  package smoke tests, approved image/temporal tests and installer checks.
  Missing, cancelled, skipped or failed mandatory checks block acceptance.
- Measure the exact protected target and PR merge tree with the target-owned
  driver and manifest, on hosted CI only. Use Rust 1.101.0, the fixed software
  Vulkan adapter, exact scene trajectories, resolution, workloads and frame
  counts. Physical hardware tests are optional and anonymized; software or
  virtual GPU results do not prove physical energy use or display FPS.
- For unchanged workloads, zero **confirmed** growth in warmed steady CPU,
  GPU p50/p95 and synchronized frame p50/p95. Measure A/A variation with
  three balanced blocks and confirm any regression independently in a second
  series using the specified protocol. Noise is an uncertainty warning, not
  an allowance. Do not waive a confirmed regression on an unchanged material.
- New or intentionally changed materials need their own reviewed, explicit
  target-owned reference and budget. Never approve changes by editing the
  candidate's manifest. Once admitted, compare them ordinarily to the target.
  Unchanged geometry and frame scheduling, correct selected programs, complete
  measurements and deterministic counts are hard requirements.
- Startup: median target 0.500 s, p95 hard ceiling 1.000 s on hosted CI;
  peak RSS 200 MiB at startup; for the fixed ten-case scene process,
  mean peak RSS ≤300 MiB per ten fresh warm-cache processes and a hard
  maximum of 320 MiB for any individual warm-cache process. Apply the fixed sample sizes and prescribed confirmation series
  in the policy. Within-budget growth is a warning; startup and compile CPU,
  total process CPU/wall, and separate expanded-material RSS are reported,
  not independently capped. Cache eviction and sustained memory growth
  use the separate bounded-control leak rule.
- Keep required structural transition tests and all raw transition timing.
  The trial absolute first-use hitch predicate is diagnostic only pending
  [#175](https://github.com/HerrIves/math-screensaver/issues/175); its failed
  controls remain visible. This does not alter image, shader-selection,
  fixed-workload or confirmed steady-regression requirements.
- A complete measured warning is not evidence of zero change. An
  inapplicable resource comparison requires the verified identity reason
  and hashes of both exact app and scene binaries. A missing workload,
  incorrect adapter/program, invalid evidence or unsupported interface
  must fail closed. Keep raw receipts and exact versions in CI.
- Keep changes to gate policy/driver/workflows separate from product
  changes. Require recorded independent review of `ci/**` and
  `.github/**` changes; candidate-controlled workflow definitions are
  not an immutable security boundary. Do not tamper with measurements or
  reduce fidelity, geometry, resolution, effects or frame rate to pass.
  Do not repeat runs for a favorable result; repeat only as prescribed or
  when a runner was not allocated. No local machine or credentials may be
  required for the mandatory public gate.
- Run gate unit tests with
  `python3 -m unittest discover -s ci -p 'test_*.py'`.
  The approved policy and exact qualification receipts describe historical
  bootstrap comparisons; never silently substitute a different baseline.

## Graphics changes: method, evidence, and visual fidelity

1. Measure first. Identify if frame time is dominated by CPU submission, shader
   execution, vertex/fragment overdraw, bandwidth, memory transfers, or presentation.
   Use actual GPU timestamp queries when supported. Optional physical comparison
   uses the same adapter/backend/driver and modes; hosted software Vulkan is
   a reproducible comparative proxy, not a physical GPU measurement.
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
6. Optional physical Windows comparison: use the same GPU, driver/backend, monitor(s),
   resolution, mode, profile/curve/palette, speed and capture period. Use the
   optional attach-only `native/rust-prototype/Benchmark-Gpu.ps1` for the process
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

## Performance design patterns and review checklist

Apply these requirements before implementing a feature, not only after a
regression. Existing acceptance criteria and the mandatory resource gate above
still take precedence. These patterns are based on the measured MathSaver
experiments; the cited PRs are evidence, not an assertion that they have all
merged or passed physical-device qualification.

### Avoid work rather than lowering quality

- Share immutable geometry and its derived caches between the catalog, active
  view and projections (e.g. `Arc<Curve>`); do not deep-clone dense curves on
  selection, every frame or save. Give an edited preview independent mutable
  state until adoption. Test pointer identity, preview isolation and release.
  [R52 / #43](https://github.com/HerrIves/math-screensaver/pull/43): sharing the
  46,081-sample Christmas Tree geometry removed a 552,972-byte duplicate arc;
  in the local first-image comparison, Center16 peak RSS fell 770 KiB and
  matched native images were identical.
- Separate immutable shape/mesh construction from dynamic camera, phase,
  palette and opacity updates. Cache static projection meshes; invalidate
  only when their shape, view, physical size or DPI changes. Sample the phase
  once and reuse the phase mapping across views. A miniature moving point
  must follow the actual displayed miniature path, including exact discrete
  vertices; do not rebuild the trail or add particle effects to projections.
  See [#43](https://github.com/HerrIves/math-screensaver/pull/43).
- Construct expensive new geometry lazily for the selected or visible
  gallery entries. Bound recursive detail at validated input limits. Preserve
  exact source vertices, corners, recurrence edges and endpoints. For small
  static previews only, use a cached, screen-space error-bounded representation
  (R64 tested 0.25 physical px at two sizes/DPIs); retain resolvable corners and
  verify the error for every supported view. Never decimate the main mathematical
  curve to pass a gate. Do not iterate the entire dense source for every
  thumbnail/projection every frame. [R64 / #50](https://github.com/HerrIves/math-screensaver/pull/50):
  targeted local egui build+tessellation median fell from 149.62 to 33.98 us
  for the max-depth gallery and from 898.49 to 18.91 us for depth-6 projections;
  allocation per frame fell about 77.7% and 95.4%, respectively. These are UI
  measurements, not whole-process GPU savings.
- Do not build, allocate, tessellate or submit fully invisible UI. For Auto
  Fade, preserve a readable transition, then skip the hidden normal overlay
  and its hit targets; input restores the visible overlay promptly. Manual
  Hide retains the intended dim control; Always, editor, settings and tour
  keep their approved visibility. Preserve central scene pixels and diagnostic
  history when appropriate. [R53 / #44](https://github.com/HerrIves/math-screensaver/pull/44):
  fully idle UI+tessellation median 29.759 to 1.192 us (-96.0%), submitted
  egui primitives 8 to 0; unchanged awake behavior tested separately.
- Diagnostics must be opt-in, bounded in memory and sampled at a suitable
  cadence, not once per rendered pixel/frame. No sampler when disabled.
  Avoid rendering hidden charts, tooltips and labels; preserve bounded history
  while diagnostics remain enabled. Attribute measurements to the actual adapter
  and process; unsupported load/power is N/A, not another GPU's or an inferred
  value. [#34](https://github.com/HerrIves/math-screensaver/pull/34),
  [#49](https://github.com/HerrIves/math-screensaver/pull/49).

### Cheap effects and portable GPU work

- Reuse existing buffers, uniforms and draw passes for cosmetic changes.
  Prefer palette data to new shaders/passes/geometry when the requested
  appearance can be achieved that way. [R65 / #51](https://github.com/HerrIves/math-screensaver/pull/51):
  new color presets use the existing RGB uniform; shader and submitted
  geometry unchanged, 36 old-palette captures byte-identical.
- For ambient motion use deterministic stable locations, smooth independent
  time envelopes and bounded screen-space offsets; do not regenerate random
  stars each frame or add a fullscreen pass for a few distant stars. Respect
  focus/Hide visibility and avoid strobe, camera jumps and abrupt zoom-dependent
  scale changes. [R63 / #52](https://github.com/HerrIves/math-screensaver/pull/52):
  same 64 quads/384 vertices/one ambient draw, no per-frame allocations;
  refined drift bounded to 21 actual screen pixels per axis at tested sizes,
  22 focus fixtures pixel-identical. Verify visible ambient motion separately
  because the standard focus-scene harness hides it.
- Reuse bounded particle/history storage; update only changed ranges, preserve
  additive ordering and smooth temporal interpolation. For stars, comets and
  glow, check near/far zoom, turns, seams, pulse continuity and energy; avoid
  oversized translucent quads and overdraw when equivalent visible coverage
  can be demonstrated. Aesthetic changes require matched motion evidence.
- On integrated GPUs (Intel Iris Xe, Apple Silicon), CPU and GPU share memory
  and often power/bandwidth budgets. Moving work to the CPU is not automatically
  an optimization. Profile total CPU/GPU work, allocations, copies, peak RSS
  and physical-device power when available. Reuse resources and minimize
  CPU-GPU synchronization and transfers. Keep one shared Rust renderer;
  use platform-specific Metal/Vulkan/DX backends only as required. Measure on
  real Apple Silicon/Metal and real Windows/Linux devices before claiming a
  platform-specific improvement. Do not infer native GPU performance or power
  from software Vulkan or cross-compilation.

### Required record for each optimization

- Each performance-affecting PR must name the bottleneck, exact baseline and
  candidate, tested workload(s), method, expected visual behavior, quantitative
  results and limitations. Record accepted reusable patterns in this section
  or a linked design rule in the same PR; record rejected methods and why in
  the experiment receipt. Keep the rules up to date at each iteration rather
  than leaving discoveries only in chat or PR comments.
- Test the changed path explicitly as well as mandatory unchanged workloads:
  normal/track/chase/high-zoom, visible and hidden UI, diagnostics on/off,
  large gallery and maximum detail, ambient visible/hidden, affected palettes
  and all existing figures where applicable. Profile CPU preparation, UI
  build/tessellation and allocations separately from GPU timestamps and
  whole-process first-image/steady-state measurements. Do not report a
  microbenchmark as a total-load improvement.
- Require matched screenshots and animation evidence for intended visual
  changes; byte-identical unaffected output where expected. State actual
  dimensions, DPI, phase, speed, adapter/backend, warm-up and samples. Compare
  exact target/candidate with the calibrated A/A and paired A/B procedure;
  retain all observations including inconclusive or failed measurements.
- For a documentation/path-only change, compare runtime input tree/blob
  identity and, when needed, reproducible release binary/image hashes before
  diagnosing a measured difference as a code regression. Identical artifacts
  are strong evidence of unchanged runtime, but do not override a red gate.
  Never relax required checks or claim a full PASS from an inconclusive
  local subset. Record a separate physical-device qualification when needed.


### Visual design before optimization

For a new visual effect or material, start with the intended visual character
and credible visual/physical references, before selecting an implementation
or reducing the effect to a color constant. Compare independent visual
concepts, including substantially different alternatives when the owner asks.
Distinguish artistic concept boards from actual native captures and never use
a mockup to claim an implementation or performance result. For approved
concepts, prototype the effect in the native renderer with the existing
geometry, frame pacing, safety and profile semantics. Then profile and iterate
toward the least expensive implementation that preserves the approved visual
character and motion; measure before accepting optimizations. Keep all
previous approved styles available when experimenting with new ones.


### New materials must preserve the fast path and interaction latency

When extending an optical shader, qualify the existing materials as well as
new ones; identical rendered pixels and geometry do not prove that the GPU
compiler emitted equally cheap code. Compare the old default path, high-zoom
tracking, first image, and whole-process CPU/RSS against the exact former
renderer. If a candidate changes shader dispatch or pipeline creation, also
measure persisted nondefault startup and actual palette selection from input
through render submission and completion. Do not shift compilation cost into
an interactive path to make the steady-state benchmark look faster. Avoid
additional retained pipelines unless their memory, startup, switching latency
and physical-adapter behavior are measured. Even an unchanged pipeline count
can increase compilation and retained memory when the pipelines use separate
shader modules. [Material-family experiment #73](https://github.com/HerrIves/math-screensaver/pull/73)
reused two existing slots, retained exact native frames and tested all 144
cross-family switches, yet cold creation increased 74.5%, first-image wall
time 25.7–27.5% and peak RSS 3.7–4.2% on calibrated software Vulkan. It was
rejected before steady-state timing; do not infer a steady GPU win. Reject a
design that causes repeatable visible stalls or increased resource use even
when shader source or raster output matches. Keep rejected alternatives and raw observations in
the experiment record; this rule does not relax the mandatory resource gate.

When steady shared pipelines duplicate the same fragment program solely for
triangle addressing, test consolidation into a draw-uniform instance-index
choice before accepting duplicate eager compilation. Preserve direct,
indexed, packed, nonzero base-vertex/base-instance, particle/background and
transition paths; keep genuine specialization separate. Compare cross-revision
native frames in addition to the current shared/specialized test, first-frame
latency/RSS and steady GPU timings on each relevant backend. The R130
[one-pipeline startup experiment](native/rust-prototype/R130-RELEASE-CANDIDATE.md)
is a candidate with reported Iris Xe improvements and outstanding Metal and
resource qualification, not permission to change gate thresholds or policy.

For ordered caches, profile real incremental update and eviction paths, not
only cold construction or short runs that never consume the prefetched tail.
If expiration is monotonic in the sorted key order, consider limiting work to
the expired prefix instead of scanning all retained entries. Validate exact
boundary predicates, negative keys, incomplete blocks, ring wrap, large jumps,
ordered upload spans and rendered output with differential tests. Measure the
actual long-running update path separately from first-image and whole-process
metrics. [R72 prefix-eviction experiment #63](https://github.com/HerrIves/math-screensaver/pull/63) reduced targeted small append time
by 63–75% on x86_64; an independent ARM64 CPU-only harness later showed
68–84% less time in the same append stage and about 6% less whole-harness CPU
time. The initial first-image RSS increase did not reproduce in the independent
same-path build or hosted run; keep the original receipt and remaining gate
uncertainty. A local stage win alone is not permission to accept the change.

Validate the actual runtime state of each varied benchmark or visual fixture
before accepting its comparison (selected curve, palette, effect, projection,
zoom, visibility, profile generation and driver). Merely writing an input
file or naming a case is not evidence that the program loaded that input.
Check the accepted persistence path and parsed state; require visibly or
numerically distinct control cases where meaningful. If a fixture used an
ignored path or default value, correct the recorded coverage and rerun only
the affected test with the corrected fixture.

Test both sides of any uniform or coherent shader branch, not merely the
material that avoids expensive work. A branch can improve one palette while
changing compiler register allocation, control flow, or JIT behavior for
another; compare first-image RSS as well as steady GPU timestamps. In [R72 Garland experiment #62](https://github.com/HerrIves/math-screensaver/pull/62),
explicit Garland lighting dispatch improved Gold Orbit GPU time by about 12%
in both local and hosted software Vulkan, but hosted Garland high-zoom frame
time increased 1.3–1.8%, so the standalone change was rejected. Preserve
those separate workload results; no general GPU or Apple speed claim follows.


### Portability, exact arithmetic and qualified resource gains

- Prefer proven conservative early rejection to approximate math, reduced
  detail or changed draw coverage. For an optical fragment, derive a bound
  over all supported widths, AA, opacity, depth and material coefficients
  that stays below an existing discard threshold with margin. Apply it only
  to the relevant material and pass. Keep the CPU proof synchronized with the
  actual shader constants and test boundary inputs, near clipping, phase seams,
  native images and animated zoom transitions. [Silver A #66](https://github.com/HerrIves/math-screensaver/pull/66)
  and [combined #75](https://github.com/HerrIves/math-screensaver/pull/75)
  demonstrate this method in targeted software-Vulkan cases; eight native
  combined captures matched exactly and selected Silver GPU times fell
  2–3.3%, but the full gate remains inconclusive and physical GPU performance
  is not established. A tiny arithmetic change that alters expected pixels is
  not exact preservation.
- An allocator counter, draw count or eliminated arithmetic operation is a
  diagnostic, not a performance result. Measure latency and memory on the
  actual path as well as overall workload. [Inline history #70](https://github.com/HerrIves/math-screensaver/pull/70)
  reduced ARM64 allocation calls by 72.5% and allocated bytes by 86.8%, yet
  some append/startup stages slowed; reject that standalone implementation.
  [Hidden submission #72](https://github.com/HerrIves/math-screensaver/pull/72)
  preserved actual awake/idle/wake pixels and texture lifetime but did not
  measurably improve the already-empty rendering path. Do not retain needless
  complexity on the basis of potential savings.
- Validate indexed, packed and direct render paths on every supported backend,
  including nonzero base-vertex/base-instance, group boundaries, partial
  ranges, high zoom and actual materials. Compare the same prepared ranges,
  group-split direct draws and full direct output on that backend before
  blaming culling or floating-point math. Preserve exact original checks when
  diagnosing a problem; separately instrument enough states to isolate it.
  [Native backend experiment #73](https://github.com/HerrIves/math-screensaver/pull/73)
  showed that an Apple Paravirtual Metal adapter ignored a nonzero base vertex;
  a test-only instance-origin alternative restored exact indexed addressing,
  but exposed a separate material-specific raster mismatch. A software-Vulkan
  PASS does not establish Metal correctness. Do not silently relax image
  equality or disable a fast path; fix and requalify it. This VM also lacked
  GPU timestamp queries: record unsupported measurements as unavailable,
  not zero. A virtual Apple/ARM result is not physical Apple Silicon power,
  GPU performance or release qualification.
- For Metal ribbon indexing, absolute 32-bit direct-corner indices with zero
  base vertex and zero first instance can avoid the observed grouped-index
  backend failure without changing the culled ranges, triangle order,
  fragment specialization or shader source. The Metal-only static buffer
  costs 6.00 MiB; retain the ordinary grouped 16-bit path on other backends.
  Always compare actual indexed output against the same prepared culled direct
  reference, including visible ribbon coverage and a temporal sequence. Keep
  strict diagnostic parity results even when the unchanged owner-approved
  perceptual static and temporal checks pass; do not treat either outcome as
  physical energy evidence. See [R130 Metal correction evidence](native/rust-prototype/R130-RELEASE-CANDIDATE.md#metal-absolute-index-correction-2026-12-31).
  Other independent indexed pipelines (including the trajectory-context
  second group) need their own coverage; do not infer a defect or fix from
  ribbon-only evidence.


### Energy-first acceptance (owner direction, 28 Dec 2026)

The screensaver's primary efficiency objective is lower real energy use and
battery drain at unchanged visual quality and frame pacing. Reduce CPU/GPU
work and synchronization, but treat CPU/GPU time or utilization as diagnostic
proxies, not joules or device-level power. A small, bounded increase in RAM can
be an acceptable explicit tradeoff when measured device energy falls and there
is no memory pressure, paging, thermal, startup, responsiveness or quality
regression. Do not infer this tradeoff from software Vulkan or an ARM VM. Record
absolute KiB/percentage and validate representative hardware. The existing
mandatory resource gate still applies: an RSS-only red result is not an automatic
waiver. Any revised gate policy must be explicit, independently reviewed and
approved before implementation or merge; do not silently loosen thresholds.

Qualify battery discharge or external power at identical native rendering
settings, screen brightness/refresh, power mode, temperature and workloads;
observe raw device energy and CPU/GPU counters separately, preserve calibration
and all samples. Report joules, Wh and mean watts only from supported physical
sensors, not inferred from utilization or battery percentage. Compare exact
native before/after frames and motion for every variant. The R73 candidate
[combined #77](https://github.com/HerrIves/math-screensaver/pull/77) shows exact
images and targeted software-Vulkan timing gains with a small confirmed RAM
increase; it is a candidate for physical validation, not an accepted energy
result. Adaptive scene scaling is a separate experiment, not part of this
full-resolution qualification. See the [experiment record](https://github.com/HerrIves/math-screensaver/pull/47)
for the measurement protocol and receipts.
