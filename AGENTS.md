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
