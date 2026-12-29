# R121 — Original spatial fractal presentation

Owner feedback: the existing screen had mostly dark space with a single
short moving piece of the fractal, and close tracking showed isolated edges.
Three real 1280×720 orbit/center/chase captures at default and close zooms
of the exact R120 baseline reproduced the findings.

## Scope

- Keep all original formula names, enum variants, profiles, selected depth,
  compiled points, exact track phase, camera behavior, and unrelated views.
- For the canonical Koch snowflake (spatial), Heighway dragon (spatial), and
  Recursive Nebula only: show the mathematical context and a continuously
  fading recent trace without extra frame buffers or post-processing.
- Koch/dragon context contains their existing exact leaves and two levels
  of recursion-parent chords. Nebula contains the actual first two ancestor
  helix levels from its unchanged numerical algorithm, transformed by the
  same normalization as the final path. Coarse and fine meshes are cached
  at selection; selected LOD is bounded. These are geometric visual context,
  not a modified user formula or new trajectory. Infinite fractals remain
  mathematical concepts, this is a finite numerical view.
- A specialized thin additive context pipeline is created only on first
  relevant selection. Static context endpoints occupy a proven separate
  reserve in the current GPU storage buffer; no extra buffer, no repeated
  uploads, no additional render pass. Conservative spatial bounds cull
  invisible blocks. The recent 360-phase trace has the same exact edge step
  as the original 720-phase trace and fades continuously instead of merely
  cutting off established light. The head and camera math are unchanged.
- Separate prototypes of a genuine recursive Sierpiński tetrahedral walk
  and five-root organic coral explored a more voluminous appearance.
  They are not included here; new stored enum variants would require an
  explicit old-profile compatibility design. Existing math is not relabeled.

## Visual and performance references

The actual Menger film by [Richard Rosenman](https://richardrosenman.me/work/menger/)
demonstrates multiscale cavities and rich negative space; the [real-time
Mandelbulb study by Adam Celarek](https://celarek.at/2014/05/real-time-3d-mandelbulb/)
documents the cost of distance-estimation raymarching. We intentionally
retain the lightweight exact line engine instead of introducing per-pixel
raymarching, extra passes, texture downloads, or changed resolution/FPS.

Native captures: same 1280×720, phase 1370, Stardust Nebula / Comet, Orbit,
Track, Chase, and explicit close zooms. The default camera settings are
preserved. The actual close view is an approximation of the selected
finite recursive depth, not a claim of infinite detail.

Additional GPU timestamp test: native software Vulkan llvmpipe, pinned Rust
1.101.0 release, exact R120 source vs candidate, fixed scenes and phases,
same resolution, frames, CPU affinity, and adapter. Each count includes both
the animated trace and static context. Original mandatory gate remains
unchanged. No physical GPU power claim.

For reproducibility, copy exact baseline and candidate trees to disposable
directories. Generate the supplemental harness with
`python ci/experiments/r121-fractal-context-harness.py /path/to/disposable-base baseline`
and the same invocation using `candidate` for the candidate tree; this adds
an ephemeral `fractal-bench` binary to each **copy**. Build with locked Rust
1.101.0 release and preserve each executable separately. On a comparable
Linux lavapipe adapter, run
`python ci/experiments/r121-fractal-context-paired.py --out /tmp/r121 --baseline /path/to/base-binary --candidate /path/to/candidate-binary --affinity 0-5`.
It runs the fixed 15 workloads at 1280×720, 30 measured + 8 warmup frames per
case, three A/A and five A/B alternating blocks. Every static context
segment and live ribbon is counted. The standard paired-gate calibration
and classifier are reused; the supplemental harness never changes the
mandatory gate or makes physical power claims. Use disposable copies: the
harness generator intentionally edits their source to add the test binary.
