# #80 — constant soft ribbon core

Base: main `e1e00b4cfb8f186aeeaf67f8ade8cf046fb6bf67`, compared independently with #181 `29903b33531c443a26609fa709fae917fb618b88`. #181 and #182 are not used as the new base.

## Method and limits

The ordinary fragment core has constant AA 1.4 pixels. A bounded gain
`1 + max(0, .075 - .72 * (fade - .75)^2)` after the unchanged 0.002
visibility threshold is the half-strength brightness compensation selected
after inspecting actual native captures. This is not a switch to linear
blending, and is not an energy-use or physical-GPU claim.

A straight-quad interval bound across fade [0,1] places unamplified strength
times its conservative value at the quad edge below 0.001425 (<0.002).
The oldest-tail bound at freshness .07 is <0.001281, and compensation is zero
there. The 16px frustum padding, all geometry, bevels, camera, coverage cutoff,
and all dedicated Silver Mercury/Chrome, Fire, Wind and Electric formulas
are retained. The bound is **not** a proof for tight beveled turns, where the
existing geometry narrows the quad. #79 is out of scope. The cross-section
visibility contour changes with AA; it is not the former exact mask.

## Actual native captures

Mesa 25.0.7, llvmpipe LLVM 19.1.7 (software Vulkan, CPU), Rust 1.101.0.
All captures are 1920x1080, focus mode, deterministic phase/camera/material,
local time 2026-12-29 21:45, 30 fps simulation. The public image shows equal
1:1 crops; no interpolation. The actual CLI capture uses the shared program.
Original/shared/specialized parity is tested separately.

| Scene | #181 vs main | No compensation vs main | Full gain vs main | Selected half gain vs main |
|---|---:|---:|---:|---:|
| Trefoil Gold Orbit 1x, phase 165 | -4.05% | -12.84% | +5.44% | -3.92% |
| Christmas tree Neon Arc Chase 32x, phase 360 | +1.57% | +4.23% | +14.13% | +9.30% |
| Christmas tree Violet Orbit 1x, phase 320 | -0.08% | -1.28% | +14.29% | +6.53% |

Values are sums of sRGB-decoded RGB channel values from the actual displayed
8-bit captures, not photometric measurements. The half gain limits the
observed brightness compromise: no gain visibly dims Gold, full gain
brightens dense scenes. It does not preserve exact brightness in every scene.
The wider core visibly softens steps and increases overlap of close lines.
For example at dense frame x=995, y=840..843 the original 3px-separated peaks
have an encoded max-channel valley/weak-peak ratio of 0.58, versus 0.96 at the
same coordinates in the candidate. Some nearby strands therefore nearly merge.
Residual sharp-turn/head protrusions remain. Owner visual acceptance is pending.

![Matched native 1:1 crops](native-crops.png)

## Tests

`moving_thin_ribbon_preserves_linear_light` renders the actual ordinary
fragment shader on a test-only straight ribbon at 16 subpixel displacements,
decodes the 8-bit result to linear light, and limits peak-to-peak variation to
8% of the mean. The unchanged main shader fails at fade .5 (8.38%). The selected
candidate yields 2.26%, 2.63%, 2.09%, 1.23% at fade .5, .7, .85, 1 respectively.
A synthetic stripe is not an actual screen or display measurement. Very dim
stripes, crossing geometry and saturated pixels have different quantization.
The new straight-quad bound and existing tail-cull tests check the changed AA.
The required target-owned resource gate remains unchanged.

## Material comparison (same native Trefoil Orbit capture, phase 165)

| Material | Linear RGB sum delta | Changed pixels |
|---|---:|---:|
| Blue | -4.17% | 130875 |
| Electric Corona | +0.00% | 0 |
| Electric Lightning | +0.00% | 0 |
| Fire Ember | +0.00% | 0 |
| Fire Molten | +0.00% | 0 |
| Garland | +1.00% | 110703 |
| Gold | -3.92% | 126579 |
| Gold Mirror | -7.80% | 101182 |
| Gold Satin | -8.01% | 112637 |
| Neon | -3.86% | 124053 |
| Neon Arc | +7.98% | 140918 |
| Neon Tube | +6.24% | 141544 |
| Pink | -3.99% | 127972 |
| Silver | -4.49% | 136322 |
| Silver Chrome | +0.00% | 0 |
| Silver Mercury | +0.00% | 0 |
| Stardust | -4.78% | 129482 |
| Stardust Nebula | +3.46% | 143199 |
| Stardust Trail | -5.98% | 122677 |
| Teal | -4.43% | 129442 |
| Violet | -4.12% | 131027 |
| Water Caustic | +8.46% | 92316 |
| Water Current | +8.12% | 121713 |
| Wind Sirocco | +0.00% | 0 |
| Wind Zephyr | +0.00% | 0 |
| Yellow Arrow | +10.98% | 114480 |

The eight dedicated optical materials (Silver Mercury/Chrome, Fire Ember/Molten, Wind Zephyr/Sirocco, Electric Lightning/Corona) are byte-identical in this matched capture. The plain Silver palette uses the ordinary core, and is affected. Unchanged picture is not proof of unchanged driver code or resource cost.

Final selected half-gain shader: `cargo fmt --check` passes; locked release
Rust test run on software Vulkan: 306 passed, 0 failed, 3 ignored (69.15 s).
662 picture fixtures / 1,986 intra-revision pair comparisons within rounding.
These are not cross-revision identity tests. Native stills of 14 built-in
figures, the 26 materials, 32x/64x and three projections completed (46 capture
invocations including one 30-frame motion sequence). Native 30-frame matched
sequence inspected at full crop scale; no physical GPU or OS screensaver
presentation tested. No timing or physical-energy conclusion from these
renders. Mandatory CI result is separate and must not be inferred from local
tests.
