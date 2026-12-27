# Hosted integration baseline receipt

**Run:** [52101936882, Rust paired resource gate job 161104704296](https://github.com/HerrIves/math-screensaver/actions/runs/52101936882/job/161104704296), 27 December 2026.

- PR #26 source head: `fd579076ea691b7bf58e82fbb400337f3fc2d23f`.
- Actual PR merge tree under test: `c2ea611463e519c637b257e7fb9e30c3d8f579e8`.
- Target and original comparison on existing modes: `0e190c334021a21de5a153cfb98664beb99da805` (`feat/rust-full-parity`, superseded pre-R37–R44 renderer).
- Approved R44 comparison for new modes: `07ab82ee8f86e2d89fc010ad631cec3177177b55`.
- Ubuntu runner used Mesa Lavapipe software Vulkan, selected manifest `lvp_icd.json`. This does not measure physical Windows GPU utilization.
- **Result: FAILED**, with 22 confirmed increases on the old-target comparison, no confirmed increases on the R44 new-mode comparison. The artifact upload also failed because of account storage quota, but that is a separate, nonblocking upload step; the primary failure was the actual resource gate. Raw timings and summary remain in the job log.

## Old-target existing workload: improvements

| Scene | GPU p50 before → after (ms) | GPU p50 change | GPU p95 change |
|---|---:|---:|---:|
| map-chase16 | 31.1406 → 16.0405 | -48.49% | -51.83% |
| tree-center16 | 95.1903 → 38.3962 | -59.66% | -58.47% |
| tree-chase16 | 62.3445 → 20.2163 | -67.57% | -64.14% |
| tree-chase3-wide | 111.1526 → 63.2140 | -43.13% | -40.66% |
| tree-orbit-wide | 34.2583 → 32.7161 | -4.50% | -4.04% |
| trefoil-orbit-fhd | 21.1575 → 20.1511 | -4.76% | -5.14% |

The scene process CPU was 28.725 → 19.350 s (−32.64%) and wall time was 20.6182 → 11.4315 s (−44.56%). Submitted high-zoom geometry was lower (e.g. tree Chase16 vertices 66,060,576 → 6,382,316, −90.34%). These improvements do **not** make a failed zero-regression gate a pass.

## Old-target existing workload: all confirmed increases

The new exact culling prepass performs additional CPU-side work. First-image and memory differences also remain recorded. Values are pooled medians from the gate; units are included in each metric name. No fixed tolerance was applied.

| Metric | Old target | Candidate | Change | Upward/disjoint blocks |
|---|---:|---:|---:|---:|
| `first/fhd-center16/rss_kib` | 151726.0000 | 159140.0000 | +4.89% | 5/5 |
| `first/fhd-chase16/rss_kib` | 152818.0000 | 160016.0000 | +4.71% | 5/5 |
| `first/fhd-orbit/cpu_seconds` | 0.2950 | 0.3300 | +11.86% | 5/4 |
| `first/fhd-orbit/rss_kib` | 148350.0000 | 153684.0000 | +3.60% | 5/5 |
| `first/fhd-orbit/wall_seconds` | 0.2327 | 0.2629 | +12.98% | 5/4 |
| `map-chase16/cold_prepare_ms` | 3.1068 | 3.8876 | +25.13% | 5/5 |
| `map-chase16/prepare_p50_ms` | 0.0095 | 0.0889 | +831.22% | 5/5 |
| `map-chase16/prepare_p95_ms` | 0.0146 | 0.1234 | +746.42% | 5/5 |
| `scene_process/rss_kib` | 218000.0000 | 225874.0000 | +3.61% | 4/3 |
| `tree-center16/cold_prepare_ms` | 25.9394 | 28.1666 | +8.59% | 5/5 |
| `tree-center16/prepare_p50_ms` | 0.0203 | 0.0708 | +248.08% | 5/5 |
| `tree-center16/prepare_p95_ms` | 0.0312 | 0.0892 | +186.16% | 5/5 |
| `tree-chase16/cold_prepare_ms` | 23.6595 | 24.4436 | +3.31% | 4/3 |
| `tree-chase16/prepare_p50_ms` | 0.0197 | 0.0736 | +273.35% | 5/5 |
| `tree-chase16/prepare_p95_ms` | 0.0233 | 0.0877 | +276.36% | 5/5 |
| `tree-chase3-wide/prepare_p50_ms` | 0.0173 | 0.0518 | +199.66% | 5/5 |
| `tree-chase3-wide/prepare_p95_ms` | 0.0215 | 0.0660 | +207.47% | 5/5 |
| `tree-orbit-wide/cold_prepare_ms` | 1.0922 | 1.2874 | +17.87% | 5/5 |
| `tree-orbit-wide/prepare_p50_ms` | 0.0106 | 0.0142 | +34.75% | 5/5 |
| `tree-orbit-wide/prepare_p95_ms` | 0.0282 | 0.0304 | +7.93% | 4/4 |
| `trefoil-orbit-fhd/prepare_p50_ms` | 0.0121 | 0.0129 | +6.46% | 4/4 |
| `trefoil-orbit-fhd/prepare_p95_ms` | 0.0265 | 0.0279 | +5.19% | 5/3 |

## R44 new-mode comparison in the same run

All 39 reported metrics had no confirmed regression. The four newly introduced high-zoom configurations (Center32 wide, Chase64, Chase64 wide, Christmas Star64) had identical deterministic submitted segment and vertex counts. GPU p50 changes ranged from −2.14% to −0.74%; process CPU was 4.9100 → 4.8700 s (−0.81%), process wall 2.9003 → 2.8754 s (−0.86%), and peak RSS 230622 → 230668 KiB (+0.02%, recorded as unconfirmed noise). This subset is not a pass of the entire integration.

## One-time integration baseline decision

The owner accepted the exact R44 renderer and then set a prospective zero-confirmed-growth rule for future iterations. The historical #26 target predates those accepted changes; it is not the accepted rendering snapshot. Therefore, only the explicit pair `feat/rust-full-parity` + `0e190c334021a21de5a153cfb98664beb99da805` uses pinned R44 for the **entire** actual workload in this one-time integration. The gate checks that both the actual target and R44 are ancestors of the proposed merge tree and that R44 descends from the exact parity target. A changed target SHA cannot use this exception. Existing named pilot/first-main migrations remain narrowly scoped; all future ordinary targets are measured directly. The strict regression/noise decision rule, software GPU timestamp requirement, and missing-metric failure behavior are unchanged.
