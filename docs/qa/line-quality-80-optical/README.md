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

## Sharper follow-up: visual first, then cost

The preceding metrics describe historical `c2db78fc` and are not overwritten.
That revision failed the required hosted resource gate (run 53195764310).
The owner requested more texture contrast before reducing rendering cost.
The staging-only contrast revision `eba25fa` also failed one separate
Windows CPU-DX12 Garland/clock Auto-flight nonempty-frame assertion; its root
cause was not established and no package was emitted. Neither red result is
waived or relabelled.

### Updated picture test, independent of resource policy

Keep all original phase/studio configurations and fractional offsets, adding
fade .75 (75 configurations, 1,200 real fragment draws). Record the same
linear RGB stripe-energy span. Restore A=.85 for water (the preferred sharp
picture) instead of A=1.35; loosen the band-center constraint from 3.0*fade
at intermediate fade to 4.4..7.2*fade with a smooth transition. The old 12%
fixture limit favored a visibly blurred result and was not a user-approved
resource gate. The revised **picture-only** span caps are 40% for Chrome and
Caustic and 35% for Current. They leave 6.4, 6.4 and 9.1 percentage points above
the measured sharper worst cases, respectively; the exact #184 shader is red
for every material (74.27%, 62.30%, 79.31%). This is a calibrated visual
tradeoff, not a claim that the residual ripple is invisible. All original
resource criteria, workloads, resolutions, and verdicts are unchanged.

For water, measure the coefficient of variation (population std / mean of
encoded luminance) within the same physical ribbon support at each fraction,
then average over all 16 offsets. Do not select support by luminous values.
At each of the five phases at fades .75/.85/1, require >=85% of exact #184's
CV. Keep the existing dark-gap check for Chrome. Add >=90% of #184's linear
stripe energy for all three bright Chrome studio cases at those fades.
Reference values come from the real #184 fixture, frozen in the test. The
initial test-only external shader loader is not in product/CI.

| Material | Worst span #184 / c2db78fc / final | CV mean at fades .75-1 (same order) | Minimum CV ratio vs #184 (final) |
|---|---:|---:|---:|
| Chrome | 74.27 / 8.17 / 33.52% | 2.484 / 1.942 / 2.023 | 77.62% (reported, not water criterion) |
| Caustic | 62.30 / 11.57 / 33.60% | 1.604 / 1.186 / 1.700 | 93.96% |
| Current | 79.31 / 8.58 / 25.90% | 1.221 / 1.088 / 1.579 | 96.22% |

Chrome close-key linear energy at fade 1: #184 5.336672, c2db78fc 3.624230,
final 6.304186. At fade .75: 3.166185, 3.095764, 3.645918. Dark center / weaker
peak at fade 1 remains 0.051..0.125 (five studio samples). The Chrome peak
clamp and its two extra exponentials are removed, with close-key gain reduced
using the existing close-key fade factor. Additive overlap can still saturate.

The local native renderer (Mesa 25.0.7/LLVM 19.1.7 software Vulkan) rendered
matched 1920x1080 Trefoil Orbit, Christmas tree Chase32, dense tree Orbit and
Trefoil Chase64 with the same profiles, trajectory phases and camera. 23
unaffected materials match byte for byte in the orbit capture. Linear RGB sum
of the 12 affected stills, final versus exact #184 source:

| Frame | Chrome | Caustic | Current |
|---|---:|---:|---:|
| Orbit | +24.90% | +17.88% | +9.35% |
| Chase32 tree | -0.10% | +6.09% | +7.20% |
| Dense tree | +31.68% | +7.30% | +0.36% |
| Chase64 | +0.87% | +2.79% | +2.43% |

One Chrome close frame is effectively unchanged but slightly negative; all
other stills brighten. Compared with the initial sharp reference, the final
Current is 3..11% dimmer by total light; reflections remain sharper. In the
controlled synthetic stripe set Current's summed energy is 1.97x #184 due
some much brighter previously very thin phases; native whole frames above
are the relevant appearance check. This is not a photometric or energy claim.
See sharp-stripes.csv, sharp-native.csv, sharp-controls.csv. Actual native
comparison uses a temporary test-only shader loader on otherwise identical
render code; compare exact shader text, not an installed binary. No other
material, geometry, projection, turn or endpoint changes.

### Cost alternatives (local diagnostic, not CI acceptance)

- Sharp reference: per-band filtered ripple and Gaussian, no Chrome cap.
- Conservative approximation: shared variance for rim/crest, compact fourth
  power approximation to Gaussian, exact zero-contribution skips, keep
  per-band ripple. This preserved contrast but was consistently more costly
  on Current in local exploratory runs.
- Selected: Chrome and water compact kernels with finite support (A=.85 for
  water), one independently filtered ripple and glint, complementary Caustic
  keys, nearest rim and shared inverse variance, skip zero streaks and beads
  outside their finite support, very faint body uses the already computed
  middle, and reuse fade envelope. This deliberately changes the three
  affected materials, not their geometry or resolution. The nearest rim
  omits overlapping far tails to preserve contrast; output is not claimed to
  be pixel-identical to the individually warped reference. The existing
  pre-gain visibility discard and quad taper are untouched. For silver both
  kernels <=width/aa and gain is unit below fade .10; old conservative
  culling proof still holds. Water has no expanded geometry or cull change;
  the clamped centers and soft taper bound existing draw support.

Three A/A blocks and three balanced A/B blocks of the target-owned scene
harness on cloud AMD EPYC 9V45, 2 pinned CPUs, LP_NUM_THREADS=2, software
Vulkan Mesa 25.0.7/LLVM 19.1.7, 48 measured frames after fixed prewarm. All
cases use 56/56 specialized frames and equal geometry. One binary with local
shader injection is for diagnostic comparison only; the hosted gate must
independently build exact application and scene executables. Earlier
exploratory timings made during concurrent captures are excluded.

| Material | GPU p50 delta in three blocks | warmed CPU delta in three blocks | A/A GPU p50 spread (max abs) | A/A CPU spread (max abs) |
|---|---:|---:|---:|---:|
| Chrome | -7.6 / +0.3 / +5.7% | -3.2 / -2.8 / +2.5% | 21.1% | 12.5% |
| Caustic | +1.9 / -1.5 / -7.4% | +5.1 / +0.2 / -2.8% | 7.8% | 3.2% |
| Current | +1.3 / +2.7 / -0.6% | +0.5 / +3.8 / -0.8% | 3.3% | 4.7% |

The instability (especially p95) means we cannot establish zero regression;
GPU p50 medians are within A/A, and Caustic CPU has one block above A/A but
no consistent growth. All exact per-block measurements including the nearest
rim and bead-skip alternatives are in sharp-local-timing.csv. This is not a
new gate verdict and not physical GPU timing/energy. Required hosted CI,
Windows packaging and owner motion acceptance are still independent checks.

Validation: exact revised picture assertion with the temporary external shader
loader is RED on #184 (span violations in all three materials), RED on
c2db78fc (water contrast and bright Chrome constraints), GREEN on the final
shader. Removed the loader and local measurement harness. `cargo fmt --check`
passed; clean isolated TMPDIR `cargo test --release --locked -- --test-threads=1`
307 passed, 0 failed, 3 ignored (63.24 s), including the exact Garland Auto-flight
case that previously failed in Windows. Across the 662 ordinary intra-revision
picture fixtures all 1,986 pairs are identical or within rounding (one Mercury
channel differs by 1/255). This is not a cross-revision identity claim or a
Windows result. The production shader differs from the measured
`final-simple` text only by comments and removal of an unused local variable.

![Sharper final material comparison at native crop size](sharp-comparison.png)
