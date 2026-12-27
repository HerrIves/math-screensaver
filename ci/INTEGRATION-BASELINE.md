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


## Owner-approved R44 vs integration, hosted repeat

Exact source head `034cc295e6e939022ec16a3dbae75c142b57d49d`. Both attempts compared the whole workload to R44 as authorized above. Neither passed; the second reported different significant metrics from the first. Exact GPU, shader and camera code and deterministic geometry matched; the previous harness linked a full optimized libtest binary (including differing app/tour/storage tests). This presents a methodological risk independent of the actual renderer; it does not disprove the recorded failures. Compare future measured results using a dedicated scene release binary, counterbalanced ABBA/BAAB, and a same-executable A/A calibration with both label directions before A/B. Full-app first-image metrics remain separate and no threshold is relaxed.

### Attempt 1: 3 confirmed, 4 inconclusive, **FAILED**

[Hosted run 52104418569, attempt 1 job 161112675258](https://github.com/HerrIves/math-screensaver/actions/runs/52104418569/job/161112675258)

```text
first/fhd-chase16/rss_kib: 159818.0000 -> 159986.0000 (+0.11%) inconclusive_regression; delta=168, robust MAD=114, upward=3, disjoint=2
map-chase16/gpu_p95_ms: 35.9485 -> 37.3666 (+3.94%) confirmed_regression; delta=1.41809, robust MAD=1.1935, upward=4, disjoint=3
map-chase16/wall_p95_ms: 36.2713 -> 37.6759 (+3.87%) confirmed_regression; delta=1.4046, robust MAD=1.21697, upward=4, disjoint=3
tree-center16/prepare_p95_ms: 0.1056 -> 0.1091 (+3.35%) inconclusive_regression; delta=0.0035355, robust MAD=0.0022485, upward=5, disjoint=2
tree-center32-wide/prepare_p50_ms: 0.0854 -> 0.0869 (+1.80%) confirmed_regression; delta=0.001537, robust MAD=0.0010765, upward=4, disjoint=3
tree-orbit-wide/prepare_p95_ms: 0.0401 -> 0.0421 (+5.15%) inconclusive_regression; delta=0.002063, robust MAD=0.001292, upward=4, disjoint=2
tree-orbit-wide/wall_p95_ms: 37.4818 -> 37.8092 (+0.87%) inconclusive_regression; delta=0.327403, robust MAD=0.313727, upward=3, disjoint=0
```

### Attempt 2: 18 confirmed, 14 inconclusive, **FAILED**

[Hosted run 52104418569, attempt 2 job 161118139261](https://github.com/HerrIves/math-screensaver/actions/runs/52104418569/job/161118139261)

```text
first/fhd-center16/rss_kib: 158874.0000 -> 158990.0000 (+0.07%) inconclusive_regression; delta=116, robust MAD=72, upward=3, disjoint=2
first/fhd-chase16/cpu_seconds: 0.4600 -> 0.4700 (+2.17%) inconclusive_regression; delta=0.01, robust MAD=0.005, upward=4, disjoint=0
map-chase16/cold_prepare_ms: 4.3940 -> 4.4506 (+1.29%) confirmed_regression; delta=0.056599, robust MAD=0.0222195, upward=5, disjoint=5
map-chase16/prepare_p50_ms: 0.1242 -> 0.1307 (+5.25%) confirmed_regression; delta=0.006517, robust MAD=0.0049445, upward=5, disjoint=3
scene_process/cpu_seconds: 33.6350 -> 34.0950 (+1.37%) inconclusive_regression; delta=0.46, robust MAD=0.315, upward=3, disjoint=3
scene_process/rss_kib: 225456.0000 -> 226318.0000 (+0.38%) inconclusive_regression; delta=862, robust MAD=804, upward=4, disjoint=2
scene_process/wall_seconds: 18.9230 -> 19.1913 (+1.42%) inconclusive_regression; delta=0.268223, robust MAD=0.217605, upward=3, disjoint=2
tree-center16/gpu_p50_ms: 49.4246 -> 50.2775 (+1.73%) confirmed_regression; delta=0.852824, robust MAD=0.466411, upward=5, disjoint=4
tree-center16/gpu_p95_ms: 53.5440 -> 54.3215 (+1.45%) inconclusive_regression; delta=0.777529, robust MAD=0.700529, upward=5, disjoint=2
tree-center16/prepare_p50_ms: 0.0774 -> 0.0813 (+5.04%) confirmed_regression; delta=0.0039025, robust MAD=0.0007215, upward=5, disjoint=4
tree-center16/prepare_p95_ms: 0.0988 -> 0.1052 (+6.41%) confirmed_regression; delta=0.0063325, robust MAD=0.001653, upward=5, disjoint=4
tree-center16/wall_p50_ms: 49.7340 -> 50.6120 (+1.77%) confirmed_regression; delta=0.878006, robust MAD=0.481647, upward=5, disjoint=4
tree-center16/wall_p95_ms: 53.8511 -> 54.6509 (+1.49%) inconclusive_regression; delta=0.799848, robust MAD=0.67835, upward=5, disjoint=2
tree-center32-wide/prepare_p50_ms: 0.0808 -> 0.0828 (+2.38%) confirmed_regression; delta=0.0019245, robust MAD=0.001508, upward=5, disjoint=3
tree-center32-wide/prepare_p95_ms: 0.1017 -> 0.1074 (+5.61%) confirmed_regression; delta=0.005701, robust MAD=0.0028655, upward=4, disjoint=4
tree-chase16/prepare_p50_ms: 0.0871 -> 0.0889 (+2.02%) confirmed_regression; delta=0.0017635, robust MAD=0.0008865, upward=5, disjoint=4
tree-chase16/prepare_p95_ms: 0.1083 -> 0.1126 (+4.01%) confirmed_regression; delta=0.004338, robust MAD=0.001603, upward=5, disjoint=3
tree-chase3-wide/prepare_p50_ms: 0.0539 -> 0.0557 (+3.45%) confirmed_regression; delta=0.001858, robust MAD=0.0008465, upward=4, disjoint=4
tree-chase64-wide/prepare_p95_ms: 0.1836 -> 0.1925 (+4.81%) inconclusive_regression; delta=0.008827, robust MAD=0.0075945, upward=5, disjoint=2
tree-chase64/prepare_p50_ms: 0.1465 -> 0.1578 (+7.73%) inconclusive_regression; delta=0.011322, robust MAD=0.011056, upward=4, disjoint=2
tree-chase64/prepare_p95_ms: 0.1707 -> 0.1826 (+6.98%) inconclusive_regression; delta=0.011917, robust MAD=0.0087765, upward=4, disjoint=2
tree-christmas64/gpu_p50_ms: 10.3529 -> 10.6858 (+3.22%) inconclusive_regression; delta=0.332939, robust MAD=0.306827, upward=4, disjoint=0
tree-christmas64/prepare_p50_ms: 0.1570 -> 0.1662 (+5.87%) inconclusive_regression; delta=0.0092225, robust MAD=0.0080555, upward=4, disjoint=2
tree-christmas64/prepare_p95_ms: 0.1824 -> 0.1925 (+5.54%) confirmed_regression; delta=0.010099, robust MAD=0.007614, upward=5, disjoint=4
tree-christmas64/wall_p50_ms: 10.7100 -> 11.1010 (+3.65%) inconclusive_regression; delta=0.39098, robust MAD=0.330735, upward=4, disjoint=0
tree-orbit-wide/cold_prepare_ms: 1.4198 -> 1.4685 (+3.43%) inconclusive_regression; delta=0.0486865, robust MAD=0.0400685, upward=3, disjoint=2
tree-orbit-wide/gpu_p50_ms: 43.3613 -> 43.7813 (+0.97%) confirmed_regression; delta=0.419931, robust MAD=0.267671, upward=4, disjoint=3
tree-orbit-wide/prepare_p50_ms: 0.0184 -> 0.0197 (+7.25%) confirmed_regression; delta=0.001332, robust MAD=0.000426, upward=5, disjoint=4
tree-orbit-wide/wall_p50_ms: 43.6232 -> 44.0285 (+0.93%) confirmed_regression; delta=0.405293, robust MAD=0.266893, upward=4, disjoint=3
trefoil-orbit-fhd/gpu_p50_ms: 26.0661 -> 26.7273 (+2.54%) confirmed_regression; delta=0.661196, robust MAD=0.214852, upward=5, disjoint=3
trefoil-orbit-fhd/prepare_p50_ms: 0.0202 -> 0.0218 (+7.87%) confirmed_regression; delta=0.0015885, robust MAD=0.000495, upward=5, disjoint=3
trefoil-orbit-fhd/wall_p50_ms: 26.3156 -> 26.9714 (+2.49%) confirmed_regression; delta=0.655782, robust MAD=0.20375, upward=5, disjoint=3
```



## Local identical-executable calibration diagnostic

The dedicated harness at unpublished code snapshot `903dc1a2718853c8e9c4b8d6066a5ab882771eb9` built under Rust 1.101.0, Mesa 25.0.7 software Vulkan; R44 and the integration produced exactly equal submitted geometry on Trefoil Orbit and Christmas Center16. A/A with identical baseline executable paths and input yielded apparent reverse increases under the uncalibrated classifier: Center16 first-image CPU +8.09%, wall +11.36%, Chase16 first-image RSS +0.14%, Trefoil cold prepare +32.33% (each 4 upward/3 disjoint blocks); apparent normal first-image wall +5.51% and scene RSS +0.09% were inconclusive. First-image hashes were identical for each fixture. This directly demonstrates the local runner's measurement uncertainty, not a candidate regression.

The subsequent dedicated A/B was diagnostic only: Center16 GPU p95 +19.27% and wall p95 +19.24% crossed the uncalibrated confirmation rule, despite exact deterministic counts. Regrading the first three matching A/A blocks with the empirical log-ratio envelope gave measured resolution 20.57% for GPU p95 (increase not detectable) and 18.40% for wall p95 (inconclusive: only two blocks outside that resolution). Some microtimings had resolution above 100%; the local runner is insufficiently sensitive there. No full resource acceptance is claimed. These data motivated the calibrated gate: compare exact same workload and metric, preserve raw A/A and A/B results, never assume a fixed tolerance or assert zero growth when measurement cannot distinguish it. Future hosted measurements must earn their own calibration; local values are not reused as a budget.

The final policy also declares measurements unreliable above 10% observed resolution for total CPU/GPU/wall time or 2% for RSS. These are maximum measurement-uncertainty bounds, not permitted resource increases. Internal preparation timings remain visible as diagnostics; total time/load and deterministic submitted work stay mandatory. The local example would therefore be blocked as unreliable, regardless of the noisy measured direction.
