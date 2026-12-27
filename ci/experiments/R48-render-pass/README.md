# R48: combined scene/interface render-pass experiment (REJECTED)

**Decision: reject both runtime candidates.** This is a research-only receipt, not a feature or a performance-gate pass. Do not apply either patch or change any runtime/CI configuration to accept it. Main remains unchanged.

## Hypothesis and controlled design

Apple’s [WWDC20 tile-based GPU guidance](https://developer.apple.com/videos/play/wwdc2020/10632/) explains that combining adjacent updates to the same attachment can avoid intermediate tile-memory loads and stores. The existing native app clears/stores color in the scene pass, then loads/stores the same color in a separate transparent egui pass. The scene and UI are already ordered; this change does not require either to be re-rendered at a lower resolution, change FPS, or lower geometric detail.

- **A**: exact current-main baseline `25d22cb767d2bcabc89abdaf2a41c39a540bf783`. Baseline runtime restored from a previously verified archive and matching GitHub blobs; no Mac-only feature from PR #32 included.
- **V1**: one pass, same scene depth attachment clear/discard; pinned egui-wgpu 0.27.2 receives the same Depth32Float format, with depth writes disabled and compare Always (verified upstream dependency source). Explicit full-frame viewport and scissor reset; scene, then same egui draw order. No change to curve/scene preparation, shader, camera or FPS.
- **V2**: additionally removes the unused depth texture from the actual desktop/offscreen app, since both scene pipelines use Always and never write depth. The actual frame creates only no-depth pipelines, one set. Compatibility SceneGpu::new retains the original depth-enabled pipeline for the target-commit scene-only gate and other depth hosts. This does **not** make that stable gate an adequate measure of V2’s new render path. The exploratory harness below measures the actual no-depth path separately. Neither candidate touches the macOS ScreenSaverView draft, frozen Legacy, or current CI.

The local compiler was official Rust 1.101.0 (4fe83d837, x86_64-unknown-linux-gnu) with Cargo.lock, signed Debian Mesa 25.0.7-2+deb13u1/LLVM 19.1.7 lavapipe Vulkan. CPU adapter, four pinned CPU cores and LP_NUM_THREADS=4. No physical GPU utilization, Windows/Metal timing, display FPS, or M2 power measurement is claimed.

## Native image and functional evidence

Actual application capture entry point, identical synthetic profiles/arguments and initial phase 432, all 8 formulas at 1×/16×/64×, all 3 effects with Gold and Garland, FHD moving frames (3 per effect/palette), Settings, 4 tour steps, F, palette, configure editor, XY/XZ/YZ, high-resolution 2560×1600 normal/settings/zoom. Profile JSON unchanged in each matched capture. 2560×1600 is comparable resolution, not a physical Retina test. Additional actual GPU regression at 2 physical px/point with a deliberately offset scene viewport verifies opaque UI outside scene, empty UI clearing, non-black scene and full-frame scissor/viewport.

| Candidate | Exact matched frames | Differing frames | Maximum channel delta | Result |
|---|---:|---:|---:|---|
| V1 | 55/56 | 1 | 1/255 | REJECTED |
| V2 | 26/56 | 30 | 124/255 | REJECTED |

V1 tour step 2 differs in one blue channel of one pixel at (129,480), RGB [143,129,106] → [143,129,107]. Repeated baseline and candidate captures each match their own hash. Neighbor pixels and the count of nonblack pixels are unchanged. This is compatible with pass-boundary blend rounding, not proof of cause. No claim of complete pixel identity.

V2 differs in many frames, including a deterministic Rose Chase16 single pixel at (173,354): [255,255,114] → [184,131,38] (max delta 124). Repeated baseline and candidate captures are internally identical; this is not random frame timing. At 640×360 Chase16 Trefoil 24 pixels differ (max delta 15), Orbit 7 (max 6), and FHD moving frames also differ. This violates unchanged-image acceptance, regardless of memory/timing wins. The exact backend rasterization/precision cause is not established. Do not attempt to conceal this by rounding images, changing the shader or dropping comparisons.

V1 targeted actual GPU regression: pass. V2 full locked release native suite: **98 passed, 1 ignored optional benchmark**, including the actual 2× UI test. Both Linux release application binaries built. No actual Windows or Mac build/run for these variants; no hosted resource run requested. The compact patches preserve the locally tested source as rejected research, not applied source.

## Paired actual software Vulkan timing

The temporary timing harness uses the exact encode_frame pass bodies mechanically copied from A and the candidate; the only instrumentation writes two GPU timestamp queries around all render passes and resolves after them. In one shared release benchmark executable per experiment, mode selects A/B and actual app UI/pipeline allocation. UI cases render the real App loop with fixed phase, 60Hz simulation time and same palette/effect; scene-only uses no UI jobs. V2 actual mode really omits depth allocation. Render wall starts before App/egui update and scene preparation and ends after GPU completion. Queries are timestamps on the software Vulkan adapter, not hardware GPU utilization. CPU sum and peak RSS are per-process OS wait4 accounting; render-output startup measurements separately execute the exact baseline/candidate binaries with real capture and readback/file IO. Process wall includes initialization, startup and all fixed frames.

For each case: 8 warmups, alternating ABBA/BAAB; V1 30 timed frames, 3 A/A blocks then 5 A/B; V2 60 timed frames, 3 A/A blocks then only 2 A/B because image acceptance already failed. Raw per-frame timings and every A/A/A/B process sample retained. V2 is exploratory, not a completed acceptance protocol. The A/A maximum absolute paired/pool log-ratio is the empirical same-metric uncertainty envelope. More than 10% time/CPU or 2% RSS A/A uncertainty is unreliable, not an allowed regression; above-envelope positive effects are not silently passed. V1 confirmed regressions use the existing strong 4/5 upward, 3 disjoint, 3 above-envelope rule. A/A p95 variability remains high, and no assertion of strict no-growth can be made from these runs.

Cells below are candidate median difference **(A/A envelope)**, percent. Negative means lower resource/time. Bold marks confirmed V1 increase. U = measurement unreliable. Actual frame-time p95 is reported, not a live FPS conversion.

| Experiment / workload | CPU | Peak RSS | Wall p50 | Wall p95 | GPU p50 | GPU p95 | Process wall |
|---|---:|---:|---:|---:|---:|---:|---:|
| V1 / frame-normal | +0.50% (3.14%) | **+2.45% (0.21%)** | -6.48% (4.60%) | +1.17% (29.30%) U | -6.51% (4.29%) | -0.82% (29.96%) U | -3.96% (9.09%) |
| V1 / frame-center16 | -4.19% (9.55%) | **+2.54% (0.18%)** | -8.68% (8.52%) | -11.99% (32.49%) U | -8.77% (9.70%) | -12.21% (31.09%) U | -9.85% (11.51%) U |
| V1 / frame-retina-settings | -0.12% (3.19%) | **+3.70% (0.19%)** | -3.13% (1.75%) | +3.10% (11.61%) U | -3.17% (1.17%) | +3.48% (11.84%) U | -3.36% (5.93%) |
| V1 / frame-scene-only | +0.53% (6.98%) | +0.06% (0.08%) | -0.42% (4.95%) | -6.53% (35.41%) U | -0.51% (3.98%) | -5.29% (27.77%) U | -1.36% (6.06%) |
| V1 / first-image-normal | -1.84% (15.42%) U | **+0.34% (0.31%)** | — | — | — | — | -0.52% (19.41%) U |
| V1 / first-image-center16 | +1.55% (22.51%) U | +0.14% (0.29%) | — | — | — | — | -0.50% (19.90%) U |
| V1 / first-image-retina-settings | +0.34% (10.76%) U | **+0.44% (0.18%)** | — | — | — | — | -3.43% (21.82%) U |
| V2 / frame-normal | -5.80% (6.92%) | -4.08% (0.09%) | -12.49% (5.74%) | -19.51% (26.74%) U | -13.28% (5.35%) | -21.41% (29.98%) U | -8.16% (8.66%) |
| V2 / frame-center16 | -8.01% (8.27%) | -3.54% (1.41%) | -11.95% (7.60%) | -11.57% (55.52%) U | -11.85% (8.03%) | -12.10% (58.17%) U | -12.30% (11.14%) U |
| V2 / frame-retina-settings | -5.26% (19.93%) U | -7.06% (0.24%) | -6.00% (13.92%) U | -0.26% (34.71%) U | -5.89% (12.34%) U | +1.84% (25.41%) U | -8.68% (27.67%) U |
| V2 / frame-scene-only | -6.77% (6.40%) | -5.82% (0.27%) | -10.63% (6.16%) | -13.62% (12.08%) U | -11.07% (6.90%) | -13.49% (12.20%) U | -6.20% (5.65%) |
| V2 / first-image-normal | -0.05% (9.54%) | -5.72% (0.28%) | — | — | — | — | -0.23% (9.32%) |
| V2 / first-image-center16 | -7.72% (20.99%) U | -5.47% (0.10%) | — | — | — | — | -11.04% (27.84%) U |
| V2 / first-image-retina-settings | -8.40% (8.37%) | -9.15% (0.17%) | — | — | — | — | -2.86% (15.14%) U |

V1 confirms RSS growth in every steady UI workload and in actual first-image normal/Retina settings. The scene-only run does not show comparable memory growth, implicating the combined depth-compatible UI pipeline path; this is a measured association, not proof of allocator cause. V1 is blocked by resource regression even though median GPU pass time falls.

V2 removes depth allocation and improves some sampled metrics, but fails image parity and several timing resolution targets. It is rejected; no compensating speed or RAM improvement overrides image fidelity.

## Reproduction files and hashes

The two rejected patches and the raw compressed JSON were removed from the tree on 2026-12-27 and remain in the [Git history](https://github.com/HerrIves/math-screensaver/tree/8cf96eea261fd32f6e99601c833870150a7d3144/ci/experiments/R48-render-pass). The raw JSON includes per-frame values, startup samples, A/A envelope and block statistics, complete hash/pixel-difference matrix. The Library evidence ZIP additionally contains the temporary benchmark harness/driver text and actual repeated PPMs for V1 tour-2 and V2 Rose16. The harness is not integrated into CI. No screenshot/binary in Git.

Exact application binary SHA256:

- `base`: `0bd253efc0fdc83080350474bae462aaefec4544a3e431e23b0b79f58e05cc6f`
- `candidate-bin`: `e5045eace886227aff047074c7e572112524d36ea5c89f4c174d44a7852a5514`
- `candidate-v2-bin`: `30fa4300af4cde8e8c8f7165669e42c7ccd986e13825da140bbf895b8769c434`
- `bench-bin`: `6c685c95cecea02de96066464fa2b639a64ab799c922f69d5a77181aae4d91a1`
- `bench-v2-bin`: `b2806bf0f8bdc39e3c0755d383f1febc4d080eaa7053f1358a26349dc4712d44`

Baseline GPU source Git blob `ad52a4aa64fc7b806b94adf33dfb1d3f8de8f57c`; app source `03d3490049f7e880dae7c05043d20039d5794d85`; camera and shader unchanged. V1 GPU source in tested (pre-rustfmt) patch `06c5ffcd7ef399c47b1df0eb9ba693a8d485b70c`, main `1851aebd00b3e44a8817cfb2bfdbdb976d5e933f`; V2 GPU `5243fbb1ba084c0f943c68cc4afc98cfae78d895`, main `5716b79fa427d6d19e2ae30c02468bf133e34cb0`.

## Next experiment

Keep the production two-pass path until it can be compared on the actual Apple Silicon Mac with Metal System Trace/tile traffic, CPU/GPU timings, memory, frame pacing and matched visuals. Next low-risk target: profile actual egui buffer uploads. Pinned egui-wgpu update_buffers already skips unchanged uniform content, but rewrites vertex/index staging buffers for nonempty jobs. Test reusing exactly identical mesh/clip/texture sequences on static UI; never suppress changed UI, animation, atlas/texture updates or DPI/resize. A cache/fingerprint must not increase retained memory or CPU work. Measure buffer traffic and actual paired resource metrics, with all eight curves, UI and F. For shader work, profile current bottleneck first; R44 already rejected broad split/LUT ideas without benefit. Prefer factoring mathematically invariant work only if existing arithmetic fidelity is preserved; no resolution, FPS, effects, or geometry cuts. Do not introduce a Metal-only code path or bypass existing gate before actual hardware evidence.

No production source, workflow, Legacy content, profile behavior or Mac host modified by the research-only PR.
