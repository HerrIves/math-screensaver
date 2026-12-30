# R125 — Electric Fork and Electric Gap (experimental)

Base: `8c5d974f55dee4f36119f0ed8a814eda137b55c9` (#139).
Both existing Electric Lightning/Corona palettes, stored names, material IDs 16/17
and renderer code remain intact. Electric Fork and Electric Gap append IDs
18/19. Older profile projection is Blue; re-opening in current code restores
the selected extended material.

## Visual concept and development

- Fork: an actual trajectory attachment point, branching irregular leader,
  a tertiary tapered filament and small localized glow. Its geometry is
  independent of camera or frame randomization.
- Gap: a real recent nonadjacent 3D pair, a jagged connection between the
  actual endpoints, a faint secondary branch, two localized contact glows.
  If a valid 3D pair is absent, skip the discharge; do not fabricate one at
  a projected crossing.
- Logical event clock 2.8 s: smooth rise 0–0.35 s, hold through 1 s, smooth
  fall through 1.8 s, idle remainder. Offset 0.65 s exposes the initial
  result without a hard flash. Existing logical pause clock is authoritative.
- V1 was too pale, V2 increased the optically bright channel and fork length,
  V3 brought the two gap contacts onto recent visible history, V4 added a
  finer fork and attachment glow, V5 concentrated the fixed segment
  budget near exact contacts, V6 added bounded optical micro-detail only
  above 8× (zero at segment endpoints, no time variation). Four matching
  1920×1080 orbit captures at phases 165/348 from V5 and V6 are byte-identical.
- Actual native default and high-zoom frames were rendered with pinned
  Rust 1.101.0, Mesa 25.0.7 llvmpipe Vulkan; compared at 1×, Center/Chase
  16×/64×. Native V6 64× crop shows fine irregular channel detail where
  V5 showed a wire. Distal geometry may naturally leave the viewport.
  Four seconds of default Orbit motion were captured at 60 Hz per material
  (240 actual frames each; side-by-side video every other frame, 30 fps).
- Circles are derived from actual native captures and use the exact same
  preview diameter as base colors. The first 18 source circle cells are
  byte-identical; provenance and crop parameters are in MATERIAL-PREVIEW.json.
  No dynamic thumbnail rendering or image upload every frame.

## Resource contract

One opt-in tiny endpoint buffer (1024 bytes), one lazy isolated pipeline;
geometry is generated/uploaded at event birth only, 31 Fork and 26 Gap
edges including contact sprites, hard cap 32. Gap search bounded by 3
anchors × 128 actual world samples, once per event. No extra full-screen
render pass, no additional draw for ordinary materials or inactive
discharges, no new ordinary buffer/uniform fields, no per-frame masks.
The high-zoom detail shifts the channel by less than 1.8 pixels within
the existing ribbon quad, without geometry or extra draw submissions.

Supplemental same-binary overlay-off/on comparison:
`python ci/experiments/r125-electric-discharge.py --out <temporary-receipt> --frames 60`.
GPU timestamp p50/p95, wall, CPU, RSS, A/A calibration and absolute geometry
counts are recorded for Orbit, Center and Chase including 64×. This is a
software rendering proxy, not physical GPU utilization or battery/watts.
The existing required Check collection and paired resource gate are
unchanged and remain mandatory; this draft cannot be treated as qualified.

## Local exact final check

Pinned `cargo +1.101.0 fmt --check` and
`cargo +1.101.0 test --release --locked -- --test-threads=1` passed:
234 tests, 0 failures, 1 intentional ignored. Includes new deterministic
geometry/contact tests, actual GPU lazy-state test, WGSL validation, native
circle previews, UI selection and persistence across all 28 palettes, and
backward-compatible profile projection.

Final native Linux release executable SHA-256:
`7a3ca6bee550da56460c253e08c067b0d939ef76d18d5df83d3f1e5642694fa8`.
Pinned base executable:
`2c242d2634efa40203a98875bcd60e2c841166678a9f7818967202076431e428`.
Native parity method: `python ci/experiments/r125-native-parity.py --base
<base-executable> --candidate <candidate-executable> --out <temporary-receipt>`.
Windows DX12 / physical NVIDIA, Intel and Apple GPU acceptance not performed.
