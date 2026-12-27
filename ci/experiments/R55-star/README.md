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
