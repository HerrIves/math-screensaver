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

## Resource qualification
Dedicated baseline and candidate fixed current gate scene binaries built. Actual calibrated targeted scene results pending exclusive shared-cloud timing. No resource gate pass claimed. Mandatory full hosted gate and physical device acceptance remain separate; no fixed percent growth allowance or reduced quality to pass.
