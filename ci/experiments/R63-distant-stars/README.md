# R63: subtle distant stars and camera parallax

Owner scope: across the entire cosmos, not just the Christmas tree, distant background stars occasionally twinkle gently and appear to drift slightly when rotating the camera or tracking the Comet. Keep foreground, visual fidelity, frame rate, resolution and resource acceptance rules intact. Base is the frozen owner-accepted tree `792b208f3f693574d1dd2967c60ef772892de827`, original local commit `c3c48945227afdbf71687b8c94d1449ee6757237`, GitHub tree-equivalent anchor `d103538ddd2e8918b1f9d68909c331354902f7b3`. No Legacy changes.

## Brainstorm and choice

1. Procedural full-screen noise/sky shader or a 3D celestial sphere would give arbitrary sky geometry, but adds full-screen fragment work, potentially a draw and additional state. Not chosen.
2. Reuse the already existing small ambient quad layer: stable deterministic distant light sources, a low-level glow plus short eased unsynchronized flare, and bounded depth-scaled screen-space parallax. Chosen to avoid per-frame allocation, extra buffers, shaders, draws and vertices. No new dependency.

Previously each slot was rehashed and repositioned after an 8–17s cycle; location changed while dark. Now compile-time deterministic position, size, tint amplitude, period, phase, flare timing and depth are fixed. The same 75% active duty window remains; a low baseline and eased brief glow make the flare occasional rather than a constant bright sparkle. Each star keeps its place across cycles. The same 12–64 resolution-scaled slots (42 at 1280×720) and existing point footprint, colors, shader, uniforms and draw path remain. Camera orientation and center/chase translation contribute a small bounded offset affected by individual apparent distance; zoom does not magnify the distant field. A per-scene two-component temporal filter eases abrupt mode switches, with no random relocation, no new GPU work or per-frame allocation. Figure-only mode still suppresses the entire ambient pass. No change to curve/point effects/Legacy.

## Tests and actual native images

Locked Rust 1.101.0 release suite: **133 passed, 0 failed, 1 ignored explicit performance benchmark**. Rustfmt check PASS. Deterministic 40s/60Hz unit exercise verifies no star teleport through cycle wrap, bounded temporal luminance change (<0.015 per frame), at most 11 simultaneously bright stars at 720p, and most active slots flare at least once. Mode-switch and camera-turn simulation verifies continuous bounded drift across Orbit, Center and Chase; separate distance offsets, stable light/size, focus exclusion. Existing actual-GPU regression test additionally isolates existing ambient quads at 320×240, renders fixed vs turning cameras at the same time and verifies changed pixels, then verifies complete ambient blackout in focus. Existing actual-GPU geometry/point-effect tests also pass.

Native software Vulkan llvmpipe Mesa 25.0.7, exact base executable SHA256 `f2af5f6baac47296b2774c21f9ead9e14c1b46b28f64f3ba69bf6a58a06d11b4`, exact candidate executable `445bdddaeb9bd922b20d3704c0d65cc359c42a12c73df49c4d402a6c1590bd9c`. Actual full application capture entry point, synthetic profiles, phase 220, speed 0.6, 60Hz simulation. All 8 built-ins at normal Orbit1 and Center64, both normal and focus (640×360); hero Trefoil/Gold default, Center64, Chase3, XY/XZ/YZ at 1280×720; two matched 180-frame 720p sequences with fixed camera and close Chase3 movement.

| Coverage | Frame pairs | Identical |
| --- | ---: | ---: |
| All eight built-ins, focus | 16 | 16 |
| Ambient visible (all fixtures and motion) | 382 | 0, intentional ambient change |
| Total | 398 | 16 |

Native before/after, full-size hero frames and motion are retained privately for owner/independent review. Inspected full-size native Orbit and tracking images: tiny warm/cool glints, subtle flare, no foreground changes in focus. This is native software Vulkan evidence, not physical Iris Xe, Metal, true fullscreen monitor or lock behavior. RGB hash receipt gzip SHA256 `4f7582cbfd1a3987e220914704761306c17bd80e033eb1e41e554fb441d6eced`.

## Resource assessment (supplemental, INCONCLUSIVE)

The required fixed scene harness deliberately uses focus=true (sky hidden); mandatory hosted driver/harness unchanged. To directly measure R63's affected path, the SAME exact fixed harness was used on both temporary trees with only focus=false and one post-sampling diagnostic of ambient draw count; no production benchmark change or selected favorable phases. Supplemental source SHA256 `fe9c9233d2d841ccb16ae1d4e578848438768f9a44246cced6307f98e855d2e4`. 48 measured frames +8 warmups, exact fixed resolutions/curve/effect/camera and actual Vulkan timestamp queries. Separate unchanged full-app first-image scenarios (includes UI/init/readback/file output, not separately isolated per-frame UI CPU). 3 counterbalanced baseline A/A blocks +5 A/B; exclusive cloud timing on cores 4,6, POSIX wait4 CPU/RSS because GNU time absent. All 32 scene process runs confirm same 64 ambient quads, 384 ambient vertices and one existing draw for each FHD/wide scenario. All first-image A/A hashes identical by fixture. Scene binaries SHA256 `7656f8395a0fa970fae52beb5a29bcc512efbb8e9695258450d3628218ec2041` and `9b65d6bb9a918ee9e59c61974fe69ef4a2977f7f75a0ac0b1af1bd758bbea0a4`.

| Metric | Before → after | Delta | A/A resolution | Verdict |
| --- | ---: | ---: | ---: | --- |
| Scene CPU seconds | 7.8083 → 7.8204 | +0.15% | 4.75% | not detectable |
| Scene wall seconds | 4.7959 → 4.7216 | −1.55% | 4.89% | not detectable |
| Scene RSS KiB | 231608 → 236484 | +2.11% | 3.34% | unreliable |
| Trefoil Orbit FHD GPU p50 ms | 12.2979 → 12.5616 | +2.14% | 17.55% | unreliable |
| Tree Chase3 wide GPU p50 ms | 43.5341 → 42.4203 | −2.56% | 8.92% | not detectable |
| Tree Center16 GPU p50 ms | 23.1895 → 22.4700 | −3.10% | 12.45% | unreliable |
| Tree Center16 wall p95 ms | 29.6216 → 29.0798 | −1.83% | 5.36% | inconclusive, 3/5 individual upward blocks above A/A resolution |
| First Orbit FHD CPU / wall | — | −4.08% / −3.39% | 22.73% / 15.10% | unreliable |
| First Center16 FHD CPU / wall | — | +7.13% / +5.09% | 15.86% / 16.83% | unreliable |
| First Chase16 FHD CPU / wall | — | +4.76% / +3.65% | 16.99% / 34.69% | unreliable |
| First Orbit/Center/Chase RSS | — | +0.05% / −0.15% / −0.08% | 0.18% / 0.21% / 0.16% | not detectable |

39 metrics: **0 confirmed increases**, 13 measurement-unreliable, 1 inconclusive, 10 not detectable, 6 deterministic geometry exact, 9 preparation diagnostics. This is **not a resource gate pass** and no claim of exactly zero resource growth. Actual A/A uncertainty is too high on many metrics; the existing strict classifier blocks measurement uncertainty. No visual/FPS/resolution cuts, no threshold relaxation, no fishing for a better repeat. Required full hosted CI and physical GPU acceptance remain separate. Raw receipt includes all per-frame timestamp samples, paired calibrations, process counters, first-image hashes, exact binary/harness hashes and the ambient count log. Gzip SHA256 `65a19df0e8663e9a49a615c676712318024055e0082cc02b652ca69a12c7082b`.


## P3 refinement after independent Claude review (prior HEAD `ac1801f58b16633697ab7adb9b8180b4d392b426`)

The independent reviewer found no P1/P2 but noted the apparent sky shift, expressed earlier in NDC, grows with viewport width and could feel too large for distant stars; the initial R63 low-light baseline also made the full background dimmer than intended. Owner preference remains "shift only a little" and an occasional subtle flare, not uniformly darkening the sky.

- The same smoothed distant-camera target is now expressed in absolute screen pixels: −14 px from orientation plus −7 px from bounded translation (maximum absolute 21 px on each axis, theoretical Orbit full sweep ≤28 px, combined orientation/translation full sweep ≤42 px; per-star depth attenuates this further). Convert to NDC once per frame, additionally clamp to ±0.055 for small previews. Same smooth interpolation and no camera zoom coupling, no random relocation. FHD, true 3440×1440 and 4K unit tests verify equal absolute displacement for a shared in-range 19 px target; tiny previews clamp intentionally. No new vertex, shader pass, buffer, dynamic allocation or dependency.
- Keep the same star count, seeded anchor/phase/period/depth, active duty, size, shader and maximum old-envelope light. Raise quiet glow from 0.32 to 0.72 of that envelope, plus independently timed smooth flare up to 0.28 instead of 0.68. A pulse never exceeds the old undimmed peak. Existing glow color/footprint/duty are unchanged. The 40-second deterministic test keeps envelope-integrated light at 72–85% of undimmed reference and verifies rare independently timed flares, bounded per-frame change, stable positions and focus suppression. The first cross-resolution fixture used 20px vertical at 720p, legitimately hitting the intentional small-preview cap; changed test fixture only to 19px and full rerun passed. Production remained unchanged.
- Exact locked Rust 1.101.0 release suite: **133 passed, 0 failed, 1 ignored explicit performance benchmark**. Rustfmt PASS. Actual GPU fixed-vs-turning background and focus-black readback remain green.

### Actual matched native evidence

Exact fresh build executables SHA256: frozen tree `1627995d83a3bae550280b3752851092372f171039a425081791f56c6be2b438`, reviewed R63 `6904ace5e15101524b8d78a1095eed56398f7371b94db58621a4c4eaa5ff5ab7`, refined R63 `0fa274b17527b6cd70984dee8bc5aa3578f7290c0f1648b012f80c617448ba3f`. Same native capture entry point, Mesa llvmpipe Vulkan software adapter, synthetic profiles (Trefoil/Gold/Comet hero, all eight figures focus), speed 0.6, phase 220, 60Hz simulated time. 388 matched old/new frame pairs including 2×180-frame 720p fixed/tracking sequences; **22/22 focus fixtures identical across all three versions** (all eight figures at normal and Center64, plus three resolutions and two hero modes). 366 ambient-visible old/new frames intentionally changed. Actual native ultrawide capture uses 3456×1440 because existing CLI requires width divisible by64; no capture/host rule was changed, unit test covers true 3440×1440.

Six matched hero snapshots compare frozen, first R63 and refined at 1280×720, 1920×1080 and 3456×1440, Orbit1 and Chase3. Measured real rendered Rec709 RGB luminance only where the matching focus frame is black, generously masking formula/control/side-projection zones in all variants. This is native pixel analysis, not a physical display photometer. Mean means nonzero sky luminance; connected components above luma12 count bright visible star regions. Same fixed phase/mode/color and masks for all three variants; statistics are medians of the six ratios to frozen.

| Metric | First R63 / frozen | Refined / frozen | Refined range |
| --- | ---: | ---: | ---: |
| Total sky luminance | 56.0% | 87.9% | 79.9–91.4% |
| Mean nonzero sky luminance | 65.2% | 83.7% | 80.2–87.7% |
| Bright connected star regions (>12/255 luma) | 89.2% | 100.0% | 100–111.1% |
| Visible connected star regions (>4/255 luma) | 105% | 105% | 100–122.2% |

The same sparse field is visibly restored closer to frozen brightness/density, without exceeding each star's original peak or increasing the number of submitted quads. Actual three-way default and tracking images inspected, matched 180-frame motions retained privately. Raw RGB hash and measured sky-luminance receipt gzip SHA256 `67146b48f17c6f193d96416db3fc23af6e3b2dfa59c2f3f91c693d9535dbe36f`; no private access links in repository. Physical Iris Xe/Metal/fullscreen acceptance remains untested.

### Refined supplemental resource assessment (INCONCLUSIVE)

Controlled local comparison versus the immediately prior reviewed R63 executable, same supplemental ambient-on scene harness SHA256 `fe9c9233d2d841ccb16ae1d4e578848438768f9a44246cced6307f98e855d2e4` (not a modification to mandatory hosted gate), exact prior/new binaries, 3 counterbalanced baseline A/A blocks + 5 A/B, 48+8 measured/warmup frames, fixed FHD Orbit and 3440×1440 Chase3 workloads. Actual software Vulkan timestamp queries, exclusive core affinity4,6, POSIX wait4 CPU/RSS. No overlapping builds or captures. Same 64 ambient quads/384 vertices/one ambient draw in every one of 32 process runs. Separate full-app first-image timings not repeated in this shorter subset; prior R63 initial full assessment remains above. Scene binary SHA256 prior `055fe722a1676d3b90f02537b05c7ea07ea1e556c9e810ab6138181428c98be4` / refined `c7a89595f188b71880a4967869acc6c42d763e959f7f3e6ccbec04993b0e45ea`.

| Metric | Prior → refined | Delta | A/A resolution | Verdict |
| --- | ---: | ---: | ---: | --- |
| Scene CPU seconds | 6.0019 → 5.8980 | −1.73% | 5.51% | not detectable |
| Scene wall seconds | 3.6496 → 3.5792 | −1.93% | 7.72% | not detectable |
| Scene RSS KiB | 230846 → 230852 | +0.003% | 2.06% | unreliable |
| Trefoil Orbit FHD GPU p50 ms | 12.4076 → 12.2481 | −1.29% | 5.30% | not detectable |
| Tree Chase3 wide GPU p50 ms | 44.3151 → 44.9741 | +1.49% | 15.00% | unreliable |

21 metrics: **0 confirmed increases**, 5 unreliable, 4 not detectable, 6 not increased (including all 4 exact deterministic geometry counters), 6 prepare diagnostics. The strict current gate blocks unreliable measurement; this is **INCONCLUSIVE**, not a pass and not proof of exactly zero growth. No resolution/FPS/quality or criteria changes, no rerun fishing. Raw receipt gzip SHA256 `45f60a9187e1b44c0b86006027a24774d049aafe9c70b5eea4c1e1858eb9d3d0`. Mandatory hosted full gate and physical GPU acceptance remain separate.
