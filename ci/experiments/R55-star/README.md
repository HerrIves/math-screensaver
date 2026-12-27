# R55: compact ordinary Star

Owner request: ordinary Star closer to the Comet in apparent size and particle brightness; independent radial sparks retained. Christmas Star and Comet must not change.

## Implementation
- Ordinary Star receives its own uniform effect code (2); existing Christmas Star stays 1 and Comet stays 0. Existing star-family tests use >0.5 exactly as before; no ribbon, cache, camera, ambient, particle emission or timing logic changed.
- Ordinary Star optical head radius is 0.42 of the old quad (88 → 36.96 logical px before screen scaling), radial projected extent/carry 0.65, spark width 0.84 and emitted light 0.55. The star peak coefficient 1.41 × 0.55 ≈ 0.776 is near the Comet's 0.77; actual colors/fades differ by design. No particle removed; world radial velocities/lifetimes/count remain unchanged. The quad area is reduced (~82.4% head, ~29.4% spark width-derived area), not a claim about actual GPU load.
- Christmas Star and Comet retain prior shader parameters and optical behavior. No global shader quality, FPS, resolution or geometry reduction.

## Actual visual evidence
Base `8cf96eea261fd32f6e99601c833870150a7d3144`, exact native executable SHA256 `a49bac0ba67b122539463d692b4556d296d92cb604aef06d38aed0638dca48a8`; candidate release executable `c64029a2f77e73ad0ddf2917f6d9d810e3c342b0364b11f67dda8daa4a6ef916`. Rust 1.101.0 locked release, Mesa llvmpipe Vulkan software adapter. Matched native offscreen captures; same profile speed 0.6, 60Hz simulation, palette, phase, mode and resolution. Full-figure views and 2× labeled crops compared to the same unchanged Comet; native screenshot and synchronized motion evidence retained privately for owner/Claude review.

| Effect | Matched RGB frames | Pixel-identical |
| --- | ---: | ---: |
| Comet | 91 | 91 |
| Christmas Star | 91 | 91 |
| Ordinary Star | 91 | 0 (intentional visible change) |

Coverage: all eight built-ins at Orbit1 and Center64 (640×360); Trefoil/Gold 30-frame sequences at 1280×720 Orbit1 and Center64; Christmas tree/Garland XY/XZ/YZ at Center32; Sin-Cos Map Chase64 seam 12-frame sequence. All relevant captures have identical paired inputs. Max ordinary Star changed-pixel box across 91 matched frames: 171×173 pixels; no changed pixels outside local effect region observed in hero views. The normal and close-up comparison shows a compact bright nucleus with visibly radial, softer independent sparks, distinct from directional Comet. This is native software Vulkan evidence, not physical Windows or Metal acceptance.

## Tests
Actual focused GPU readback: ring append exactly equal (76,800 RGBA pixels), ordinary Star white core [255,255,255], blue halo [7,8,14], diffraction ray [9,11,19]; compact halo boundary checked. Christmas Star preserved smooth endpoint motion ≤1px/frame at 60Hz; packed/indexed ribbon equality. Full locked Rust release suite: **97 passed, 0 failed, 1 ignored explicit performance benchmark**. The first test run correctly caught an old far-ray sample quantization at the authorized smaller radius; adjusted only the sample location to the visible compact ray and reran.

## Resource qualification (targeted; INCONCLUSIVE)

Dedicated scene binaries built with the exact current stable harness/driver and Rust 1.101.0 locked release. Same llvmpipe Vulkan adapter, 2 CPU affinity, same 48 measured frames + 8 warmups, frame/scene resolution, three counterbalanced A/A blocks and five A/B blocks. Tested all five ordinary-Star fixed workloads and two unchanged controls; no first-image whole-app metrics in this targeted run. GNU time was absent on the cloud, so the equivalent POSIX wait4 CPU time and per-process peak RSS were recorded; existing calibration/classifier unchanged. Exclusive cloud slot, other agent compiles/captures finished before measuring.

| Workload | GPU p50 before → after (ms) | GPU p50 delta | A/A resolution | Verdict |
| --- | ---: | ---: | ---: | --- |
| map Chase16 | 12.2100 → 11.8883 | −2.63% | 14.57% | unreliable |
| tree Orbit wide | 21.1976 → 20.1882 | −4.76% | 22.49% | unreliable |
| tree Chase3 wide | 44.1923 → 45.6041 | +3.19% | 8.18% | not detectable |
| tree Chase64 | 2.0664 → 2.0490 | −0.84% | 23.53% | unreliable |
| tree Chase64 wide | 4.8087 → 5.2092 | +8.33% | 30.04% | unreliable |
| tree Center16 (Comet) | 22.3668 → 23.0286 | +2.96% | 11.11% | unreliable |
| tree Christmas64 (Christmas Star) | 4.8190 → 4.7686 | −1.05% | 33.30% | unreliable |

| Process metric | Before → after | Delta | A/A resolution | Verdict |
| --- | ---: | ---: | ---: | --- |
| scene CPU seconds | 11.8710 → 11.9499 | +0.66% | 4.65% | not detectable |
| scene wall seconds | 7.2387 → 7.3516 | +1.56% | 4.84% | not detectable |
| peak RSS KiB | 226928 → 242688 | +6.94% | 7.63% | unreliable |

66 metrics: 0 confirmed increases, 25 measurement-unreliable, 6 not-detectable, 21 prepare diagnostics, all 14 deterministic geometry metrics identical. The RSS change is not qualified because A/A variance already exceeds the required 2% resolution; many software GPU measurements similarly exceed 10% uncertainty. No fixed tolerance or rerun fishing. **This is not a resource-gate pass**, not proof of zero growth, and not a physical GPU measurement. Full hosted gate and physical acceptance remain separate.

Raw targeted receipt (all per-frame timestamp samples, A/A and A/B, exact scene binary/harness hashes) retained privately, gzip SHA256 `f06ef755b9d3069682e795160a9d4098582c316a8c9e1d1350cc03bce1069007`. Raw visual RGB-hash manifest retained privately, gzip SHA256 `c73bcbf2fad3bc7068f254a3af2c6ae1e3df49696aced9b08f717d64eb9dabff`. No private access links in repository.

Rustfmt-only test assertion formatting applied after the passing full suite; `cargo fmt --check` passed. Production source and tested binary behavior unchanged.


## Brightness refinement after owner feedback (previous head `166bd7a82a993be967c6de95d82b61a1412fc45d`)

Owner observed the ordinary Star still too bright and requested a nucleus approximately as bright as Comet. The ordinary Star head now uses a once-per-frame smooth optical gain, 0.40 through 1× and 0.68 from 8× onwards, with smoothstep between; shader uses the already reserved uniform field. No additional vertices, particles or dependency; the approved compact radius, radial extent, spark width, spark gain 0.55 and world radial motion remain unchanged. Christmas Star and Comet head gain is 1.0; their complete optical behavior remains unchanged.

### Measured brightness and native captures

Exact previous native binary SHA256 `6d022bca0fc0ae76c616988f04b55fccecaf918e0d5df4eebbb64a4bf1cb206b`; refined binary `cf27f396abdb7f524bece94470fcfbe9ba451bb00b52ac6ced57a39d94c0c5a9`. Rust 1.101.0 locked release; actual Mesa 25.0.7 llvmpipe Vulkan software adapter. Isolated native GPU readback of head-only and head+radial sparks, normalized Rec.709 RGB luminance integrated over the same 1280×720 target, with ribbons and ambient excluded. This measures rendered light, not a physical display photometer. Trefoil/Gold and Christmas tree/Garland, three fixed phases per mode. Previous ordinary head energy was 2.33–2.43× Comet at Orbit1 and 1.40–1.44× at Center/Chase16–64. Refined 48 matched Star/Comet combinations:

| Mode | Median head luminance ratio Star/Comet | Range |
| --- | ---: | ---: |
| Orbit1 | 1.050 | 1.037–1.082 |
| Center2 | 1.040 | 1.024–1.056 |
| Center3 | 1.049 | 1.031–1.068 |
| Center5 | 1.046 | 1.030–1.063 |
| Center8/16/64, Chase64 | 1.021 | 1.006–1.036 |

Relative ordinary head energy reduction approximately 55.5% default and 27.9% high zoom. Radial particle incremental visible-pixel p95 remains softer than Comet (0.324–0.512× Comet median across modes), retaining the unchanged original spark gain. Peak core stays luminous. Mid-zoom native captures and 60Hz synthetic motion verify no abrupt visual gain change in the tested range.

Full native app captures: 114 matched cases, 288 frame pairs, 1280×720, speed 0.6, 60Hz simulation, identical phase/color/camera. Trefoil hero Orbit1 and Center64 30-frame sequences for each effect, plus Trefoil and tree at Orbit1, Center3/5/16/64 and Chase64 at phases165/320/348. **Comet 96/96 and Christmas Star 96/96 pixel-identical; ordinary Star 96/96 intentionally changed.** Native default, intermediate and close comparison images and motion provided privately for review. Full locked Rust release suite **98 passed, 0 failed, 1 ignored explicit performance**; rustfmt check passed. Includes new smooth head gain endpoints and monotonicity test.

Raw visual and isolated luminance receipt gzip SHA256 `e269ae919a36bdd65bffa41574297d0fee491522894286e9099d96b04d902230`.

### Targeted resource check of this refinement (INCONCLUSIVE)

Compared prior PR head with refined candidate on the same fixed dedicated current scene harness, software Vulkan llvmpipe, identical 48+8 frames, CPU affinity, same per-case resolution and render path. Three counterbalanced A/A blocks; five A/B blocks; per-process CPU/RSS via POSIX wait4, jointly exclusive slot. Three ordinary Star scenarios plus unchanged Comet/Christmas controls. Raw measurements retained; not full hosted gate or physical GPU qualification.

| Workload | GPU p50 before → after ms | Delta | A/A resolution | Verdict |
| --- | ---: | ---: | ---: | --- |
| tree Orbit wide | 20.3312 → 21.8428 | +7.43% | 30.63% | unreliable |
| tree Chase3 wide | 44.9230 → 45.9806 | +2.35% | 8.67% | not detectable |
| tree Chase64 | 1.8473 → 1.8753 | +1.51% | 58.57% | unreliable |
| tree Center16 (Comet) | 23.7785 → 25.1945 | +5.95% | 21.65% | unreliable |
| tree Christmas64 (Christmas Star) | 5.1315 → 5.7954 | +12.94% | 29.12% | unreliable |

| Process metric | Before → after | Delta | A/A resolution | Verdict |
| --- | ---: | ---: | ---: | --- |
| Scene CPU seconds | 10.2437 → 10.5243 | +2.74% | 15.67% | unreliable |
| Scene wall seconds | 6.2320 → 6.4022 | +2.73% | 22.63% | unreliable |
| Peak RSS KiB | 238070 → 256694 | +7.82% | 10.25% | unreliable |

48 metrics: 0 confirmed increases, 21 measurement-unreliable, 2 not-detectable, 15 prepare diagnostics, all 10 deterministic geometry metrics identical. Exact A/A runner uncertainty exceeds qualification limits on numerous acceptance metrics; even unchanged controls exhibit large differences. **Not a resource gate pass.** Required full hosted gate and physical GPU acceptance remain separate; no quality, FPS, resolution reduction or tolerance relaxation. No repeat to fish for a pass.

Raw resource receipt includes all per-frame timestamps, calibration, A/B pairs and binary/harness hashes; gzip SHA256 `f03b7a4e9c2f248766d2bc4962fc55774165c77b67937e83b38beeb16dc08604`.
