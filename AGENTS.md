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
