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
