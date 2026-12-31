# Resource and release gate v2 — owner-approved direction, design for review

Decision date: 2026-12-31. This is a proposed implementation specification, not an active gate or a waiver. The existing protected-main checks and historical results remain in force until the reviewed replacement is implemented, qualified, and merged by the ordinary protected path. Do not mark the release candidate ready or merge it while its required gate is red. The release target is 1.0.0.

## Acceptance criteria

| ID | Required predicate | Status if not met |
| --- | --- | --- |
| G1 | Collection (Rust locked tests and frozen Legacy validation), existing approved image and temporal checks, native package build and smoke on Windows x64, Linux x64, macOS x64 and arm64; release installer checks | Fail for an actual failure or missing required result. Record physical versus software/virtual coverage accurately. |
| G2 | Warm steady-render process CPU time per fixed equivalent workload: zero confirmed increase for an unchanged material, after initialization, warm-up and compilation | Confirmed increase fails. Separately approved new or deliberately changed material/scenario may have an explicit budget. |
| G3 | GPU pass duration and complete measured frame duration, p50 and p95, for the same unchanged workload: zero confirmed increase | Same as G2. |
| G4 | Full-app first-image latency: target median at most 0.500 s; hard ceiling p95 at most 1.000 s on comparable hosted CI. Report absolute latency, change, and startup CPU time separately. | Warn above the target; fail reproducible hard-ceiling violations. Missing startup data fails. |
| G5 | Peak process RSS: 200 MiB at startup, 300 MiB in the fixed scene workload. Report all observations and absolute/relative change; an increase within the approved budget does not itself fail. Bounded caches and no sustained memory growth over repeated identical post-warmup cycles. | Fail reproducible cap violations or demonstrated unbounded growth. Keep leak-detection evidence separate from peak RSS. |
| G6 | Integrity and equal work: validated adapter, exact target and candidate merge tree, fixed compiler and workloads, complete records, correct shader selection, deterministic draw geometry. Unchanged scenes must not increase submitted vertices/segments. | Missing/invalid data, wrong program, changing adapter, omitted workload, nondeterministic geometry or confirmed unapproved work increase fail closed. |

These are six gates in three product groups: correctness (G1), sustained workload (G2/G3/G6), and bounded one-time/resource costs (G4/G5). CPU/GPU measurements on lavapipe are a reproducible comparative proxy, not physical GPU utilization, physical energy, or guaranteed FPS. No mandatory check may require a local or personal machine, self-hosted runner, or its credentials. Hosted GitHub Actions (or reviewed equivalent hosted CI) only. If available, optional physical hardware comparison uses anonymized device class, settings, CPU/GPU counters and supported energy sensors, never personal device identifiers, paths or names; inability to obtain it does not block the public gate.

### Scenario manifest and budgets

Use a versioned, schema-validated manifest trusted from the target branch. Identify every scenario by stable ID, material/effect ID, shape, camera, fixed phase trajectory, resolution, zoom, frame count and workload kind. Existing common/extreme/Christmas scenarios must not disappear or change meaning. Add selected stable representative workloads for every supported material and validate the actual uniform/material identity used by both runs. Compare unchanged cases on the same material, not different artwork. Do not allow arbitrary candidate-side configuration overrides, exclusions or default budgets.

For a new material or deliberate visual/geometry change, explicitly document the intended change, unchanged control cases, reference material/scenario, approved numerical CPU/GPU/geometry budget, and independent approval before measurement. A new material without an approved case/budget cannot be accepted, and its addition does not excuse regression in existing materials. An accepted new workload is added to the protected manifest for subsequent paired comparisons. Review and land manifest/budget changes separately; no blanket exception or carry-forward percentage increase. Establish a compatible baseline with explicit review if an older revision cannot execute a case; do not silently replace the target or report PASS from a missing case.

### Measurement method

Retain current locked release toolchain (Rust 1.101.0), target-controlled driver, validated paired software Vulkan harness, identical CPU affinity, same runner/backend, A/A calibration, ABBA/BAAB and repeat-series confirmation of relative timings. Hold frame count, phases, geometry, material, resolution, FPS conventions, warmup and shader identity constant. Do not relax visual thresholds, drop work, reduce quality or hide compilation. Preserve every raw observation and rule result; do not treat a noisy result as zero.

* G2: instrument per-scenario process CPU before/after a fixed batch of measured frames, with all necessary initial pipeline work and warmup completed. CPU time includes the software graphics implementation. Keep pre-warmup/compilation cost and full-process CPU/wall/RSS in the separate startup/total diagnostics. Verify exact same frames and all required shader selections. No timing subtraction from a total CPU number to fabricate steady CPU.
* G3: retain the existing synchronized full frame and GPU pass p50/p95. Measure transitions/material switches in explicitly separate intervals including actual compilation or blocking cost, not by stripping waits from those user-facing intervals. Add fixed complete Auto cycle and first material switch tests. Record every delayed frame/transition, worst duration, count and total excess against the declared pacing target where supported. p99 is diagnostic only in longer runs (hundreds or more frames); 48-frame p99 is too unstable to gate. Never infer physical refresh pacing from the software renderer. Existing visual transition tests remain.
* G4: the existing full-app capture includes readback/file IO and is a conservative proxy, not the actual first-present timestamp. Preserve that existing workload in the migration. Add separately instrumented process-start to first valid rendered frame where feasible; report actual endpoint. Collect startup sample distribution (not only median), separate cold/warm conditions clearly, use the same runner, no fabricated p95, nearest-rank p95 from actual candidate observations. Hard ceiling is absolute, not an accumulating per-PR allowance. For repeated small sample series, a single over-budget observation triggers confirmation, not a silent discard.
* G5: compare candidate startup and scene peak RSS to the absolute budgets (MiB = 1024 KiB). Record max and distribution across individual measurements; reproducible excursions over the absolute budget are red. Confirm exact quantile/confirmation implementation in review, preserving the raw excursions. Add repeated warmed identical camera/material cycles with bounded cache assertions and RSS samples at stable cycle boundaries; distinguish allocator retention/one-time cache population from sustained growth. Do not claim a leak solely from high peak or claim energy saving from RSS. Record software renderer memory as process RSS, not physical VRAM.
* G6: maintain fail-closed parsing and trust boundaries. Exact work counters for unchanged scenarios have no noise allowance. Keep the existing specialization-instrumentation guard (including unknown or partly matched interface, duplicate/missing GATE_PROGRAM, wrong shader, late results). Retain strict approved perceptual image and temporal tests; do not introduce a generic image tolerance. The gate must measure the exact candidate and target binaries and their identities.

### Deterministic verdict

Use three report categories: PASS/no confirmed violation; WARNING (measured but statistically unresolved/noisy, within-budget startup/RSS increase, or objective warning); FAIL (actual test failure, missing/invalid required evidence, confirmed relative regression or reproducible absolute cap failure). A warning is neither a proof of equality nor a failure; display its metric, raw delta and A/A resolution. Preserve the current calibrated repeat rule for relative measures, including independent confirmation. An above-resolution confirmed increase cannot be suppressed by a warning. A missing or interrupted required job is not PASS. Do not rerun until lucky; only repeat as prescribed by the fixed protocol or recover an infrastructure allocation failure.

Before implementation, reviewer must check the boundary semantics for absolute budgets and leak/transition tests (the latter require a fixed workload plus approved exact acceptance predicate, not an arbitrary machine-dependent number). Any substantive adjustment to the agreed thresholds in this document requires explicit owner review before activation.

## Historical and negative-control qualification

The following actual logs were read on 2026-12-31. Values below are a retrospective check of the old harness only; the newer per-material, warmed CPU, transition and leak tests have not run. The old required checks remain red where they were red. Existing-vs-existing results, new material budgets and optional physical validation must be distinguished. Do not claim a general PASS for a revision because its resource subset satisfies the proposed policy.

| Control revision / run | Whole-scene CPU delta (old harness) | Confirmed GPU/full-frame timing increases | Worst first-image p95 estimate from raw captures (nearest rank) | Scene peak RSS median |
| --- | ---: | ---: | ---: | ---: |
| #135 b5698d1, [52474273198](https://github.com/HerrIves/math-screensaver/actions/runs/52474273198), [52474279089](https://github.com/HerrIves/math-screensaver/actions/runs/52474279089) | +1.56% inconclusive / -0.04% | 0 / 0 | 421 ms | 253 MiB |
| #151 b4814d7, [52554150592](https://github.com/HerrIves/math-screensaver/actions/runs/52554150592) | +0.25% not detectable | 0 | 325 ms | 273 MiB |
| #152 e5a0af1, [52563621249](https://github.com/HerrIves/math-screensaver/actions/runs/52563621249) | +1.63% not detectable | 0 | 349 ms | 275 MiB |
| 4488706, [52856777268](https://github.com/HerrIves/math-screensaver/actions/runs/52856777268) | -6.52% | 0 | 433 ms | 244 MiB |
| 84e8ec4, [52870668592](https://github.com/HerrIves/math-screensaver/actions/runs/52870668592) | -6.18% | 0 | 428 ms | 243 MiB |
| f88cc7f, [52882575233](https://github.com/HerrIves/math-screensaver/actions/runs/52882575233) | -5.86% | 0 | 427 ms | 243 MiB |

Startup candidate sample maxima are below 200 MiB for all these logged first-image samples; scene medians are not proof that every individual peak is under 300 MiB. All six lack a confirmed existing CPU/GPU/full-frame or deterministic geometry regression in these particular logs. The candidate 4488706 specifically FAILS the product gate on both hosted Metal package tests; the resource-only comparison does not fix that. #159 exact f88cc7f is the current draft release candidate; its mandatory main-target resource gate is actually RED (eight confirmed startup/RSS increases) and cannot be relabeled.

Before activation, execute the new implementation against the fixed control corpus and appropriate exact baseline for each. Verify expected decisions, not just success exit codes. A control that cannot run the new comparable workload is explicitly incompatible/unqualified; review an adapter or a separate comparable fixture rather than silently skipping. Parallelize on hosted CI, preserve exact input revisions and logs. A prior small noisy delta is not a guaranteed PASS in a new measurement.

| Negative control | Expected detection |
| --- | --- |
| 4488706 vs repaired Metal (84e8ec4), zoomed Tree | Existing native image check rejects broken frame on both supported hosted Metal architectures; unchanged approved check passes repaired frame. |
| 885b584 and stored gapped-line/short-flash/perceptual fixtures from #137 | Existing approved picture comparator identifies the known defect, including line gaps and transient artifacts; accepted fixtures remain accepted. |
| Known deliberately slowed shader from #140 evidence [52530556817](https://github.com/HerrIves/math-screensaver/actions/runs/52530556817) and injected sustained CPU/GPU slowdown | Reject via the intended performance rule, not missing data or build failure. Check both warm paths and unchanged material branches. |
| Wrong/shared program, missing/duplicate/partial record, changed adapter, omitted case, geometry count change | Reject by integrity rule. Verify explicit failure reasons and nonzero exit; no false green or yellow. |
| #105 first Auto flight blocking delay (~502 ms), material-switch slow compilation | Dedicated transition/first-switch test reproduces and flags the stall. Adopt a specific threshold after inspecting fixed legitimate controls and before executing the negative-control result. |
| #111 real Track Point button cycle failure; station double-click/reset regression repaired by f88 | Test actual input event route through each follow mode and restoration/cancel, not just direct helper calls. Red on defective fixture, green on fixed fixture. |
| Synthetic startup over cap, RSS over cap, bounded cache vs synthetic unbounded allocation | Absolute-cap and sustained-growth rules distinguish expected one-off cost from a real breach/leak. Boundary (exactly at budget / just above), noise and second-series cases. |
| Known jagged curve ends | Product visual improvement/targeted test after 1.0.0 as already scheduled; not claimed covered or fixed here. Do not reclassify it as a new verified pass. |

Use synthetic reproducible fault injection if the historic entire product no longer builds on the locked modern compiler; label it as such. Include at least one A/A/unchanged control and intentional changes within approved startup/RSS budgets. Preserve all existing tests, independent tests for policy/parser/receipt, and exact before/after evidence for any graphics change. Independently review policy and implementation with Claude Code/another designated independent reviewer; no change to main until that review and mandatory qualification. Review comments can improve this draft before coding. Do not publish local machine details.

## Delivery plan

- [x] Record owner decisions, old log evidence, reference methodology, and scope.
- [ ] Independent policy review; settle exact absolute-cap aggregation and leak/transition test scope/thresholds without manufacturing pass.
- [ ] Implement versioned manifest, warmed per-case CPU, new budget classification and fail-closed report in this draft; update AGENTS.md only with agreed active rules, remove contradictory obsolete statements. Add tests first, preserve the original driver as the target-controlled authority until this change is accepted.
- [ ] Qualify candidate driver separately against historic and synthetic good/bad controls on hosted CI; evidence both old trusted driver and proposed driver. The existing required driver must not be bypassed to certify itself; gate-only changes need independent proof.
- [ ] Review exact implemented head and all checks. Ordinary protected merge of gate-only PR after approval; no temporary admin bypass, gate relaxation beyond the owner-approved policy, force push, or direct main push.
- [ ] Rebase/merge new main into release branch without discarding reviewed product changes; verify merge tree and exact version stamp. Run full new mandatory gate, package and installer qualification. Prepare SHA256 and publish v1.0.0 only after all hard criteria pass.

## References

* [Microsoft: Plan and measure app performance](https://learn.microsoft.com/en-us/windows/apps/develop/performance/planning-measuring-performance) — distinct measurable latency, fluidity and resource goals; first-launch guideline.
* [Apple: Optimizing App Launch (WWDC19)](https://developer.apple.com/videos/play/wwdc2019/423/) — first-frame target and cold/warm launches; iOS example, not macOS certification.
* [Apple: Preventing memory-use regressions](https://developer.apple.com/documentation/xcode/preventing-memory-use-regressions) — peak and growth.
* [Apple: Eliminate animation hitches with XCTest](https://developer.apple.com/videos/play/wwdc2020/10077/) — hitch count, duration and normalized hitch rate.
* [Google: Frame Rate](https://developer.android.com/games/optimize/framerate) — tail percentile and frame-interval histograms.

The 500 ms/1 s startup and 200/300 MiB RAM budgets are explicit MathSaver project choices, not universal hardware guarantees or externally mandated thresholds.
