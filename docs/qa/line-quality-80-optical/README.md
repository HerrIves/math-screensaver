# #80 — optical band anti-aliasing (Chrome and water)

Independent stacked draft on #184 (`773f549b47cd7b7aa535e60732fcbbe4d70a0553`).
Only Silver Chrome (material 6), Water Caustic (12) and Water Current (13)
are intentionally changed. Silver Mercury (5), ordinary Neon and all other
materials retain their formulas. No geometry, tip, turn, camera, resolution,
frame scheduling, culling thresholds or resource gate changes. #79 remains open.

## Method

- **Chrome:** widen each narrow specular lobe with AA 1.2→1.1 px; expand peak
  separation to 1.6× and attenuate the body weight from .13 to .05. At very
  bright close tracking, add up to .15 px and .2× separation. Gain is 1 below
  fade .10; otherwise `1 + (.55 - .18*close*key)*smoothstep(.1,.7,fade)`.
  The existing tracking lift remains. A midpoint bound on the two Gaussian
  peaks plus the body limits the combined per-stripe gain to .98 (encoded
  channel maximum), avoiding clipping a solitary stripe. Additive overlaps
  and particles can still saturate. Mercury returns the original RGB*gain.
- **Water:** each rim, streak, crest and stream is a pixel-scale Gaussian,
  with source widths .26/.17/.25/.17 of the local water width, convolved with
  A=1.35 px. The ripple moves each nominal band center instead of warping
  the coordinate inside a band; that prevents local compression/folding.
  The higher-frequency ripple has its own existing-longitudinal-footprint
  filter `1-smoothstep(.25,.9,aa*4.5)`. A bounded center fits bright bands
  inside the existing visibility envelope, with displacement attenuation
  `exp(-.65*moved^2/variance)`, so clipping is not replaced by a bright
  edge. Body weights halve; Caustic glint and Current foam retain stronger
  contrast. Bead rings use a radial Gaussian with source width .48 and
  AA=.85 px. Water gain follows the proposed smooth fade envelope, amplitude
  .9 Caustic and .75 Current. The slightly stronger Caustic gain compensates
  for the close64 dimming observed in a discarded variant.
- **Coverage:** the water `visibility < .002` discard and soft visibility
  edge are retained before extra gain. A .85 px taper to zero at the actual
  quad edge for these three materials keeps new lobes from hard clipping,
  without enlarging the ribbon. The old 16 px frustum margin is unchanged.
  At freshness <= .07, fade <= .01853: water amplification is unit, its
  unchanged common discard bound < .002 still applies; Chrome amplification
  and tracking lift are unit, AA is 1.2 and the body decreases, so the existing
  conservative silver bound still applies. The narrow beveled turns and
  head/endpoint geometry are not repaired. Their available pixels are still
  limited by the existing quad, so some overlapping bands can merge.
- The transition-source replacement for `close` follows the moved expression;
  it uses the exact existing tracking blend, not a new camera rule. All 19
  transition anchors match exactly once. An initial local full run caught
  the stale anchor; corrected before publishing. The images use the steady
  shared shader, unchanged by the anchor-only fix.

## Actual fragment test

`optical_materials_resist_subpixel_aliasing` renders actual `fs` on a test-only
straight native-width ribbon; 16 fractional-pixel offsets, four fade levels,
15 material/phase/studio/close tracking configurations (960 images). Includes
bright/dark/half Chrome and 32× bright/dark Chrome, distinct water phases and
a bead phase for each water material. Decode 8-bit RGB to sRGB-linear channel
sums; measure peak-to-peak divided by mean. A fixed <=12% variation limit and
nonempty stripe are required. The unit test with #184 shader fails for all
three materials. The final candidate passes all 60 configurations. Extra
holdout phases and close tracking uncovered bead alias and the bright Chrome
clamp in intermediate variants; neither was silently omitted.

| Material | #184 worst span | Candidate worst span | #184 mean span | Candidate mean span |
|---|---:|---:|---:|---:|
| Silver Chrome | 74.27% | 8.17% | 43.01% | 5.22% |
| Water Caustic | 62.30% | 11.57% | 26.74% | 3.21% |
| Water Current | 79.31% | 8.58% | 29.94% | 3.15% |

Chrome encoded center/weak-peak contrast at fade 1: key .312→.333;
dark .426→.439; close key .314→.301; close dark .432→.436. The test requires
ratio <=.50. Individual close bright peaks cost some isolated-stripe energy
with the new no-clipping gain cap, but whole matched scenes brighten. These
synthetic fixtures do not establish perceptual acceptance of every crossing,
bevel, or display. See [per-configuration results](stripe-metrics.csv).

## Actual matched native frames

Mesa 25.0.7 with llvmpipe LLVM 19.1.7 (CPU software Vulkan), Rust 1.101.0.
All images use 1920×1080 native capture, same fixed camera/mode, phase,
Comet point, speed .6, local time 2026-12-29 21:45:00. No resampling for the
1:1 crops. 26 materials in Orbit Trefoil; nine additional stills for affected
materials and 30 neighboring motion frames per affected material at 30 Hz
simulation (125 comparisons total). All 23 unaffected materials match byte
for byte at the Orbit capture; not a claim for every untested scene/backend.
See [native data](native-metrics.csv) and [crop coordinates](crop-coordinates.json).

| Frame | Silver Chrome | Water Caustic | Water Current |
|---|---:|---:|---:|
| Trefoil Orbit 1× phase 165 | +27.92% | +12.21% | +9.10% |
| Tree Chase 32× phase 360 | +12.60% | +13.32% | +5.77% |
| Tree Orbit 1× phase 320 dense | +40.59% | +22.50% | +12.36% |
| Trefoil Chase 64× phase 165 | +9.32% | +2.82% | +3.98% |
| Trefoil Chase 32× 30 motion frames, min…max | +7.69…10.04% | +2.02…4.80% | +3.77…6.52% |

The values are sums of sRGB-decoded RGB values from matched 8-bit rendered
frames, not optical photometry or actual power. Reduced steps/dashes are
visible in the 32×/64× captures; distinct main glints and dark intervals
remain. Some very close strands in the dense tree merge and saturated
pixel counts increase (e.g. Caustic 28,161→34,331). This is a tradeoff,
not proof that all old fine detail is untouched. Isolated Chrome clipping
is capped; additive overlap can still be bright. Owner visual acceptance
is pending.

![Native 1:1 close tracking comparison](chase-comparison.png)

Discarded experiments: exact initial .85 px band plus gains reduced some
aliasing but still failed (Caustic 35.2%, Current 52.7% worst); moving ripple
to the band centers alone also failed (50.1%, 60.4%). Simply increasing
AA did not solve the old mask compression. Confining centers with attenuation
was selected to reduce edge truncation, using native brightness checks rather
than an unrestricted blur. The independent holdout run caught Chrome at
25.6% close-key and 14.7% Caustic bead before the final peak bound/ring fix.

CI results are checked separately; no inference from the local images or
analytic bounds about physical GPU performance/energy. The mandatory
resource policy is untouched. No physical Windows, Mac, NVIDIA, AMD, host
presentation, installer validation or battery measurement in these captures.
