# Contrast follow-up to c2db78fc

This delta addresses the requested stronger contrast in Silver Chrome, Water
Caustic and Water Current. No new shader operations, AA radius reductions,
geometry, cull/discard thresholds, camera, tips, turns, gate policy or other
materials are changed. All three are still draft visual experiments; the
original resource comparison is already failing and is not waived.

Chrome body .05 -> .018, separation .60 -> .78, target-only reflection and rim
weights change to .26+1.71*key and .60+.27*key. Their maxima stay 1.97 and .87;
the old conservative cull test still bounds the smaller body. The analytic
peak bound uses the same updated weights. Compensation is .78 rather than .55
with the previous close/key reduction and remains unity for fade <= .10.
Mercury preserves all its original constants. The Gaussian AA and peak clamp
stay intact.

Water retains the same Gaussian convolution, bandwidth and positions. Dark
body/rim/core weights decrease. Caustic glint increases from .12+1.75*glint to
.10+1.98*glint. Current foam rises from .05+1.75*foam to .05+1.85*foam, while
bright stream/rim contributions increase relative to their dark states. Current
compensation changes .75 -> .79. This only rebalances existing terms; no new
per-fragment function calls. No claim of resource parity from that fact.

## Isolated real fragment shader, Mesa 25.0.7 llvmpipe/LLVM 19.1.7

60 configurations, 960 images per revision, exactly the existing fixture.
A local test-only loader compared the exact two shader texts; no loader enters
production or CI. The 12% span cap is unchanged. Intermediate stronger foam
and global gain versions exceeded that cap and were rejected. Final results:

| Material | c2db78fc worst | New worst |
|---|---:|---:|
| Chrome | 8.17% | 9.29% |
| Caustic | 11.57% | 10.83% |
| Current | 8.58% | 11.43% |

Chrome center to weaker peak (encoded red) at fade 1: five fixtures had
ratios 0.283-0.439 before, 0.128-0.211 now. The main and weaker peaks remain
separate. Water bright phase / dark phase linear stripe energy at fade 1
(Caustic-key / Caustic-holdout2, Current-key / Current-holdout2) increases
13.76 -> 23.51 and 13.59 -> 18.75. This quantifies contrast between those
specific phases, not all perceived texture detail. See contrast-stripes.csv.

## Matched native 1920x1080 captures

Same CLI parameters and fresh synthetic profiles for exact #184 source,
original #185 and candidate: Trefoil Orbit phase 165, Christmas tree Chase32
phase 360, tree Orbit phase 320, Trefoil Chase64 phase 165, Comet, speed .6,
local time 2026-12-29 21:45:00; 30 Hz capture. Software Vulkan only. These are
new matched captures; do not combine sums from mismatched earlier receipts.
The 23 unaffected materials in the matched orbit capture are pixel-identical.
The ratio p90/p30 of encoded luminance on common union support (>12) rises in
all twelve affected stills; it is a simple contrast diagnostic, not a
perceptual acceptance criterion. Linear RGB sum, compared to #184:

| Frame | Chrome | Caustic | Current |
|---|---:|---:|---:|
| Orbit | +20.08% | +7.07% | +7.66% |
| Chase32 tree | -0.05% | +4.99% | -1.15% |
| Dense tree | +31.10% | +14.92% | +8.42% |
| Chase64 | +0.74% | +0.50% | +5.93% |

Two close cases do not meet the preferred nonnegative light delta, though the
Chrome difference is almost zero; further global amplification reintroduced
subpixel variation. The remaining small loss is disclosed instead of changing
the test threshold. The images use the actual native renderer; the table uses
sRGB-decoded RGB sums, not photometry. See contrast-native.csv.

The original c2db78fc resource run 53195764310 has confirmed slowdowns in the
software Vulkan cohort: Chrome GPU p50 +22.91%/+23.02%; Caustic +28.65%/+28.70%;
Current +35.99%/+36.03%. Its final verdict and the new revision's independent
CI will be recorded separately. No physical GPU/energy, OS screensaver host,
installation or owner visual acceptance is claimed.
