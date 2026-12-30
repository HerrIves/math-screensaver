# Isolated release blocker lab (not for merging)

Exact d9ed2ec base, unchanged gate (main 8a0c76c). Product-only experiment 4e2273c8952c1d7b3d70d3af8fcf5983ba9826d1: reuse one already-projected neighbor for shared interior ribbon endpoints; special-case trimmed head/tail and keep the original near-clipping condition. No color/geometry changes. The test-only lab compares old/new shared and specialized and Auto-transition images, and the targeted benchmark feeds the unchanged trusted gate's functions both first-image paths and the currently failing wide Tree Chase workload, plus orbit. No official verdict is inferred from this subset. Never merge this branch; only the product-only patch may be considered after real evidence and review.

## Result: reject as release-blocker fix

Run [52823668123](https://github.com/HerrIves/math-screensaver/actions/runs/52823668123), Intel Xeon 6975P-C, software Vulkan llvmpipe Mesa 25.2.8, exact pinned driver only for targeted workloads. The workflow completed, but this is **not** release-gate PASS. Main and d9 remain untouched. Candidate product-only commit 4e2273c8952c1d7b3d70d3af8fcf5983ba9826d1.

| Targeted measure | d9 | Experiment | Difference / observed A/A | Outcome |
|---|---:|---:|---|---|
| Tree Chase 3 wide GPU p95 ms | 50.1075 | 50.6516 | +1.09% / 7.19% | No proven improvement |
| Tree Chase 3 wide wall p95 ms | 50.3388 | 50.8755 | +1.07% / 7.09% | No proven improvement |
| Trefoil Orbit GPU p50 ms | 9.5740 | 9.3964 | -1.86% / 1.83% | All 5 paired block medians lower |
| Trefoil Orbit wall p50 ms | 9.7458 | 9.5391 | -2.12% / 1.75% | All 5 paired block medians lower |
| Trefoil Orbit GPU p95 ms | 11.8419 | 11.2239 | -5.22% / 5.88% | Within resolution |
| First Orbit wall s | .2047 | .2028 | -.97% / 1.79% | Within resolution |
| First Center16 wall s | .2579 | .2575 | -.17% / 3.27% | Within resolution |
| First Chase16 wall s | .2475 | .2499 | +.95% / 1.96% | Within resolution |

All first CPU values unchanged relative to d9; no confirmed regressions vs d9, two unreliable scene process metrics. Versus main six confirmed first-image regressions remain after second series: Orbit CPU +8.70% and wall +4.68%; Center16 RSS +1.32% and wall +2.62%; Chase16 RSS +1.16% and wall +3.73%. Chase16 CPU +3.57% not reproduced. Tree vs main p95 -1.23% within 6.50% resolution; does not negate the actual full red gate.

Picture job 15 passed, 0 failed, 2 physical GPU timing ignored. 662 prepared triplets in existing picture tests; strict old/new shared whole-picture and specialized ribbon (same current particle core) cross-revision byte equality checks passed. Sampled Auto flight transition before/after equality passed. Existing one RGB value difference of 1 in shared-to-specialized Silver Mercury is not a new deviation. All 3 actual first-image PPM pairs byte identical. Candidate/d9 56/56 specialized frames on both retained workloads, main 0/56.

Complete targeted receipts and real matched before/after images: [artifact 18271279889](https://github.com/HerrIves/math-screensaver/actions/runs/52823668123/artifacts/18271279889). Picture logs: [artifact 18270852787](https://github.com/HerrIves/math-screensaver/actions/runs/52823668123/artifacts/18270852787). No physical GPU/power conclusions, no full-gate rerun, no new release build, no change to criteria.

The initial material-only shader alternative is not a safe replacement: current common pipeline is needed for ambient/head and packed trailing segment as well as fallback on exact palette/camera changes and compilation failure. A second initial specialized compile adds work on the critical path; delaying the common pipeline moves the cost into the interaction path. Neither is supported by a measured no-compromise result. Keep the candidate draft unchanged; this lab is evidence, not a proposal for integration.
