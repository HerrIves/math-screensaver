# R130 — consolidated owner release candidate (TEST)

This is the bounded release candidate requested by the owner, not a released
version or a merge authorization. Its product baseline is the exact owner-tested
#157 `921d03ca86e2522958efc05bf20fb42b232ce95a`; target is main
`8a0c76c3fa8c600ba662f7ba648bcf20abbdb6b1` with reviewed #140 resource gate.
They diverged at `8cf96eea261fd32f6e99601c833870150a7d3144`; the core merge
was conflict-free and its tree `c7e1a877816a79428d73725deb665f34b23ec9c6`
preserved every product source, built-in collection, font, Cargo/build and
package input from #157, and every authoritative gate file from main.

## Closure matrix from the read-only audit of 117 open PRs

Classifications describe source ancestry/equivalence and decisions, not the
GitHub open/closed state. Preserve historical branches, evidence and reviews;
do not merge or close every historical PR merely because this candidate exists.

| Group (at audit) | Count | PR numbers | Decision |
|---|---:|---|---|
| Exact ancestor of #157 | 46 | 38–45, 48, 50–52, 57–61, 93, 95–101, 103, 111, 119, 130–136, 138, 139, 142, 148–152, 155–157 | Exact approved product baseline retained. |
| Equivalent / superseded sibling | 35 | 34, 49, 82–88, 102, 104–110, 112–118, 120–127, 129, 143, 144 | Effective implementation already present; do not cherry-pick duplicates. |
| Missing at baseline | 7 | 32, 36, 47, 53, 54, 55, 145 | #53 reviewed move-only Legacy relocation and #54 reviewed performance rules integrated; #32 standalone native package work added, system macOS .saver still deferred. #47 historical worklist remains at the pinned link below, not duplicated into product. #36 optional profiling/reporting and #55 wholesale documentation reorganization deferred; current README fixes only. #145 higher-cost synchronized three-body rendering not accepted into this product; existing three-body preset retained. |
| Deferred / qualification (at initial audit) | 4 | 137, 147, 153, 154 | #137 specialization has since been integrated in #159; #153/#154 old integration chain is not a product feature. #147 deferred P3. #159 retains the trusted gate and needs its own qualification. |
| Experiment/lab, not product | 23 | 62–78, 81, 89–92, 94 | Preserve experiment evidence; do not merge unsupported optimization, bitness/downscale or rejected variants. No lowering quality, resolution, FPS, gate policy or sensor claim. |
| Rejected visual/test prototype | 2 | 141, 146 | Exclude Silk Spiral attached surface and provisional test prototype. |

Historical owner worklist: [PR #47](https://github.com/HerrIves/math-screensaver/pull/47),
[`docs/r58-r61-owner-feedback` at exact 1f8770a](https://github.com/HerrIves/math-screensaver/tree/1f8770aaaa56b545cd4e9ff293f8b566a77eea0b).
Do not repurpose that large historical worklist or erase prior rejection
evidence. The accepted 14-preset catalog excludes retired built-ins Koch
snowflake, Spatial Levy C and retired material Electric Fork; personal saved
formulas and compatibility aliases remain valid.

## Initial #157 evidence (historical, not qualification of #159)

- Pinned Rust 1.101.0, full release locked tests: 257 passed, one intentional
  explicit performance benchmark ignored. Formatting clean. Core Linux binary
  SHA256 `13955bd9ab44fb8569e2179cb2bedbec4ef0a851924af5d6dd2e55201d748500`
  is identical to the exact prior #157 software-Vulkan build. Actual new native
  captures of all 14 retained scenes at matched Orbit 1.25× / Chase 16×, Gold,
  phase 1370, 960×540 and same fixed civil time: all 28/28 RGB hashes matched
  the #157 receipt. Real UI click/reopen and old/strict profile tests included.
- #53 relocation: exact reviewed Legacy tree and path-adjusted collection/manual
  archive workflow were retained, independent of active Rust product. Seven
  canonical root JSONs shared by both engines remain frozen. Node validator:
  7 curves; Python build regression PASS; actual regenerated archival preview
  hash `0c84c9b8d681873402fde5ccefcab0de09e78d16c29194ecfc488f3dde6ffca8`
  unchanged; archived host shell syntax validates. Hosted browser suites remain
  required; local offscreen native tests do not establish browser/desktop lock behavior.
- #54 performance design patterns/checklist appended in full without modifying
  the main #140 resource gate policy. RSS tradeoff must be explicit, measured
  and reviewed; no gate threshold changes or interpretation of software Vulkan
  as physical energy.
- One branch-scoped exact-head package workflow produces Windows x64 TEST
  EXE/SCR (MSVC runtime imports inspected), Linux x64 and standalone macOS
  Apple Silicon/Intel viewer packages. The initial candidate used a separate Windows static CRT comparison; #159 subsequently uses the static CRT for its TEST Windows package with direct import checks. The six historical branch-specific package
  workflows remain in Git history, not in this candidate's main-target diff.
  No system macOS .saver or physical desktop/lock/AV acceptance promised.
- Actual hosted Check collection (including legacy browser tests), main-target
  paired resource gate using its trusted target driver, exact package
  receipts and owner/independent review remain necessary. Gate warnings
  are retained, not proof of energy or resource improvement. No merge,
  release/tag, installation, security bypass, owner PC run or physical watt
  claim implied by this record.

## Current draft #159 integration (2026-12-30)

- The active candidate contains the specialized ribbon renderer, including on
  Metal, with the established shared fallback while the requested program is
  unavailable and during transitions. This is not a reversion to #157's
  general-only renderer. The owner accepted #137's bounded memory increase for speed, not an unrestricted waiver of #159's increased main-target resources;
  the mandatory resource gate and its verdict have not changed. Prior red
  gate runs remain red, including the main-target run at 36db7f1.
- The independent physical Iris Xe matrix (Claude's report, 2026-12-30) contains
  66+66 tests and reports a 24% median GPU-time reduction across all 48
  paired timings in AB/BA testing. This is a report of targeted GPU time, not
  evidence of battery drain or device-level energy; the raw physical logs were
  not independently inspected for this integration. RTX 3060 is a functional
  smoke target; physical Apple GPU and AMD remain unqualified.
- #161 (982036fcc6396911772e94e72edb8982a1d226ba) has the approved cosmetic Auto
  Fade A badge, only changing app.rs. Both of its required checks completed
  successfully against #159: [collection](https://github.com/HerrIves/math-screensaver/actions/runs/52761818524)
  and [resource](https://github.com/HerrIves/math-screensaver/actions/runs/52761818652).
  Its 88 app tests passed locally and four native capture pairs showed only
  the expected 32 badge pixels in awake/Settings, none in Hide/idle. Those are
  incremental results, not release-wide qualification.
- Windows WARP/DX12 test readback evidence: [lab run 52767665272](https://github.com/HerrIves/math-screensaver/actions/runs/52767665272)
  used exact #159 36db7f1 and lab revision f0470756b15c796bd95723f2b3d63d15e68e4a5e.
  The initial mapping could return an earlier frame even after the draw's
  submission completed; re-reading the same mapping after 200 ms did not
  refresh it, while mapping that same buffer again after unmap produced the
  intended frame without redraw. The fixed version passed 50/50 targeted
  cases and all 10 complete picture suites (13 passed, 2 intentionally ignored
  in each). Apply exactly the proven test-only second-map wrapper; its first
  mapping is discarded, the same original buffer is remapped, and strict
  image equality and original wait remain unchanged. Production capture and
  rendering are not changed; no claim about physical desktop behavior follows.
- The consolidated revision's checks and package jobs must run normally at
  its own head. Keep it draft; no merge, Ready, release, threshold change, or
  retry for a better result. Do not treat #161 or the separate lab results as
  a PASS for this revision against main.

## Startup pipeline consolidation, on d87f759 (2026-12-30)

Apply the exact three-file patch reviewed in
[one-pipeline.patch](https://github.com/HerrIves/math-screensaver/blob/ce52a4f6d4c6a0092793625c9c1436a7c5fde027/ci/startup-lab/one-pipeline.patch).
It avoids creating the second steady shared pipeline eagerly: the ordinary
shared vertex entry uses instance 0 for direct addressing and instance 1
for compact packed/indexed addressing. The latter preserves the original
corner and packed-slot mapping. Specialized and transition compact
pipelines retain their own existing compact vertex entry; background, head
and ordinary draws retain instance 0. No specialized path is disabled,
including Metal. No geometry counts, shader material formulas, mandatory
gate source, image thresholds, or readback strictness are changed.
The trusted driver's exact specialized-program detection anchors and counts
are unchanged. The in-tree comparison's "original" shared shader uses the
current WGSL, so cross-revision pixel equality needs separate evidence.

Reported by Claude from the startup lab on exact d87f759:
- Physical Intel Iris Xe, Vulkan and DX12, 256/256 cross-revision image pairs
  pixel-exact, 66/66 tests on each backend, no measurable steady GPU
  regression. DX12 startup approximately 3.2 s → 1.4 s.
- Software Vulkan startup relative to main approximately +4–5% rather than
  +36–44%, startup RSS 0…+1% rather than +8–9%. Residual all-scenes RSS
  approximately +8% or +17% rather than +19% or +31% in the reported runs:
  remaining increase is not erased, and the trusted main-target paired
  gate on this revision must decide.
- Nonstandard full WARP concurrent suite crash also occurred 10/10 on the
  control and 20/20 across two trials; this is not evidence the patch
  introduced it. The normal packaged picture-suite pattern passed 3/3 in
  the lab. Official package tests are still required.
- These lab results were reported, not independently remeasured during
  this integration. Virtual Metal cross-revision qualification is underway;
  physical Apple, AMD, and new NVIDIA results are not established. No
  device-level energy conclusion follows. Historical failed and inconclusive
  gates remain in the record. Check collection, main-target resource gate
  and all native package receipts must complete on the new exact head.
  No merge, Ready, release, threshold change, or selective retry.

## Final owner-authorized draft assembly (2026-12-30)

- Base candidate #159 at `d9ed2ec823af975179e683c6e0badd398e3a687a`: collection and all platform package jobs succeeded ([collection](https://github.com/HerrIves/math-screensaver/actions/runs/52792913123), [packages](https://github.com/HerrIves/math-screensaver/actions/runs/52792913333)); the mandatory main-target [resource gate](https://github.com/HerrIves/math-screensaver/actions/runs/52792913148) failed. That historical verdict stands.
- #162 `9a6b09872eaec91e6b3b5e0627a36c6ba25558cd`: restore the full physical viewport for the clock while preserving normal framing. Targeted rendering regressions and collection passed. Its [resource gate](https://github.com/HerrIves/math-screensaver/actions/runs/52832238702) failed on four high-zoom first-image metrics; no confirmed steady-scene or geometry growth. This does not resolve unrelated line smoothing.
- #164 `8d7f070d12553010077b6cafd62e14ca96be39c6`: retire Electric Gap, retain stable palette IDs and compatibility aliases. Electric Fork was previously retired. The [incremental resource gate](https://github.com/HerrIves/math-screensaver/actions/runs/52844432194) succeeded under the existing policy with eleven unreliable measurements and no confirmed growth; 285 tests passed, three ignored.
- #165 `5255382af9ad6085093c755455e02845866944cf`: add the owner-approved optional 42-second station animation and session-only clock. [Collection](https://github.com/HerrIves/math-screensaver/actions/runs/52852972230) passed (296 tests, three ignored). [Incremental resource gate](https://github.com/HerrIves/math-screensaver/actions/runs/52852972228) succeeded under the existing policy, with two inconclusive high-zoom p95 comparisons and fourteen unreliable measurements, no confirmed growth. The actual visuals and settings-control tests were captured on software Vulkan; active-animation energy was not measured. The final assembly includes a narrow read-only compatibility fallback for the retired Gap clock choice, with explicit Corona choices taking precedence and a Settings-click regression.
- Documentation from #163 `e0715d4449b7c5f2c9648498bf332c17816d1f45` retains the approved hero and native development captures. Replace the old Settings capture with the authentic #164 screenshot without the retired material. The documentation states 26 selectable materials, the actual 0.2.0 test version, no published release, and the explicit browser issue-form data transfer. No public metadata or social-preview settings changed.

The assembled revision is a draft. The exact final main-target resource gate, collection, and native platform packages must run normally once. Incremental gates and historical packages do not establish the final result. Hosted WARP, software Vulkan, and hosted virtual Metal are not physical-GPU or energy qualification; physical Apple GPU, AMD and the final exact revision's physical hardware behavior remain unverified. Do not waive failed or inconclusive results or alter the gate. No merge, Ready, or release publication without owner decision.

## Metal absolute-index correction (2026-12-31)

The exact assembled `4488706d0dcd5051e9fd31e9a35933fe3acdb63c` passed [Collection](https://github.com/HerrIves/math-screensaver/actions/runs/52856777348) (297 tests, three ignored) and the [Windows/Linux TEST packages](https://github.com/HerrIves/math-screensaver/actions/runs/52856777342). Both hosted Metal package tests failed the existing `tree_clock_does_not_crop_zoomed_scene` first clock-off Orbit16 case; ARM was initially unallocated and its permitted capacity-only retry reproduced the failure. The [mandatory main-target resource gate](https://github.com/HerrIves/math-screensaver/actions/runs/52856777268) failed with seven confirmed first-image regressions (Center16 CPU +14.29%, RSS +1.21%, wall +10.37%; Chase16 +11.11%, +1.14%, +9.50%; Orbit CPU +10.00%) repeated in the confirmation series; five unreliable results. The historical red results stand.

- [Read-only Intel Metal isolation](https://github.com/HerrIves/math-screensaver/actions/runs/52859038528/artifacts/18286850778) proved the existing grouped indexed ribbon could be completely black in exact pre-clock d9 and exact final 4488706d: 27 ranges, 19,201 selected segments; fresh/second-map/shared/specialized indexed images all black, same prepared culled direct and unculled direct both restore 251,503 nonblack pixels. Actual main, d9 and final app captures show the absent ribbon. The failure predates the clock fix and specialization; it is not a stale test readback. The pinned Metal backend issues the extended indexed API for nonzero base vertex or first instance.
- Transfer exactly the tested `gpu.rs` blob `17bc42ea6959a914fb83b63e93e891af65218746` from isolated `af89be54be7f37c982a15575181bdd1dd0c68c01`. Metal-only static Uint32 absolute indices `[6s,6s+1,6s+2,6s,6s+2,6s+5]` reuse four corner IDs per six indices with base vertex/first instance zero; same culled ranges and direct-vertex **specialized fragment** program. No new shader, fallback to general shading, per-frame upload, legacy change, or gate/test threshold alteration. Existing Uint16 grouped, packed and trajectory context paths otherwise unchanged. The non-Metal branch has no new buffer and the original draw/key selection; runtime test qualification still required on the exact transferred revision.
- [Intel native before/after and process proxies](https://github.com/HerrIves/math-screensaver/actions/runs/52861749954/artifacts/18287326195) visibly restore the central tree with clock off/on. Static buffer 6,291,480 bytes (6.00 MiB). Three sample pairs on virtual Intel: zoom1 startup wall .23→.26 s, process RSS 21.36→22.68 MiB; zoom16 .32→.31 s, RSS 23.62→26.36 MiB (broken vs restored image, not same-work timing). No physical GPU/energy claim. Initial lab missing rustfmt component blocked tests; the setup-only `f3dbb03ebd10b5d8f3f3bef5baa47856bf875c99` correction retained exact GPU source. [Intel qualification](https://github.com/HerrIves/math-screensaver/actions/runs/52862986983/artifacts/18288027979) fmt/standard suite 253 passed, zero failed, three ignored (includes lab benchmark); eight four-way full-resolution indexed/direct shared/specialized groups all exact. Correct direct vs absolute short alternating waited-wall proxy ranged from −30.1% to +19.5% (Tree Center6); Rose Chase64 +1.7%, mixed CPU encoding, unavailable GPU timestamp queries. No A/A calibration or physical watts.
- The corrected lab ARM-only capacity retry [strict extra parity](https://github.com/HerrIves/math-screensaver/actions/runs/52862986983/artifacts/18287204185) is **RED**, not relabeled: six of eight groups exact, Rose Chase64 1,090 changed indexed/direct pixels (max19/255), Tree Center6 64 (max27/255), specialized comparisons 1,080/63. All images nonempty; original Tree Orbit16 clock off/on exact. The strict laboratory test aborted before the standard suite; read-only static RGB analysis found no violation of the unchanged perceptual limits, but alpha and temporal evidence was not yet established.
- Owner requested the separate unchanged [ARM standard and perceptual-temporal qualification](https://github.com/HerrIves/math-screensaver/actions/runs/52867092903/artifacts/18289412478), exact same GPU blob and unchanged production picture tests/checker. Actual hosted Apple Paravirtual Integrated Metal: fmt/standard suite 253 passed, zero failed, two intentionally ignored, 44 package-filtered; both strict clock regression tests pass. Standard all-material matrix has 14/162 notable frames, every-draw-path 96/252, all within unchanged qualified limits. Four actual 120-frame 60Hz sequences, 480 prepared scene frames and 1,920 actual BGRA comparisons using the unchanged checker: zero static or temporal failures, no alpha difference, 423 actual indexed frames (Rose Chase64 117/120, Tree Center6 66/120, clock off/on 120/120 each), actual specialized program verified on every frame. Rose specialized indexed/direct max RGB28/255 and 0.941% lit RGB channel change, group5/15, gap chain4/8, motion [6,3,4,3] versus [15,8,9,9], added jumps −.225. Tree Center6 max115/255 sparse and .0374%, group7/15 chain7/8, motion [3,4,2,2], added jumps −.892. Original clock controls exact indexed/direct throughout. Shared-to-specialized isolated max255/255 in Fire Molten also exists in the same forced-direct control, with similar metrics; all approved limits pass, not pixel-identical and not a claim that differences are absent. The old strict extra parity failure remains recorded. The owner accepted this exact correction after unchanged standard and temporal qualification; no criteria changed.
- Independent review found no P1/P2 introduced by the ribbon patch. Conditional **separate, pre-existing, not reproduced** risk: Spatial Gosper's independent trajectory context has 16,807 edges and an Orbit1 second grouped draw of 423 edges with nonzero base vertex. The standard same-context comparisons do not prove tail visibility; direct/packed reference tests in `gpu::tests` are Vulkan-only and package-filtered on Metal. Do not silently include a trajectory fix without an isolated Metal reproduction and qualification. Existing strict black-ribbon regression is retained unchanged; laboratory-only probes/workflows are not transferred.

The new exact draft must run the same normal collection, required main-target resource gate and native package flow. All historical red results and extra strict parity result remain red. Hosted virtual Metal and software Vulkan/WARP are not physical energy or physical Apple qualification. No merge, Ready, release publication, or gate waiver.

## Public release version and renderer selector consolidation (2026-12-31)

The owner selected **1.0.0** as the first public release version; previous 0.2.0 packages remain historical internal TEST evidence. Bump only the local Cargo package and matching lock entry, and clarify current documentation (the original frozen 1.0 profile and isolated `profile-v1.1/` remain unchanged). The build label uses `CARGO_PKG_VERSION`, package validators derive the manifest version from Cargo metadata and verify the actual executable's `--build-info`. No dependency, storage/schema, compatibility protocol, legacy or publication change.

The [f9a8a403 mandatory resource run](https://github.com/HerrIves/math-screensaver/actions/runs/52869308946) failed closed before any measurement: the trusted main driver rejected an unknown specialized ribbon interface because the absolute Metal and direct branches each selected the same core-or-specialized pipeline, making two occurrences where the reviewed layout had one. This is a measurement-adapter compatibility error, not a measured resource increase or PASS; the earlier 4488706d seven confirmed startup regressions remain red.

Consolidate the real identical pipeline selection instead of editing the gate adapter or spoofing an anchor: packed stays first; indexed with no Metal absolute buffer retains the exact compact/Uint16 grouped draw; otherwise select the direct/core-or-specialized pipeline once, then either draw the same absolute Uint32 indexed ranges (Metal buffer present and indexed enabled) or the same ordinary direct ranges. Neither shader, specialization key, geometry, draw order/count, context/head/ambient path, backend detection nor any gate/harness/test threshold changes. The actual old trusted driver can instrument every ribbon selection with its existing two compact and one shared/direct selector. Static equivalence covers all combinations of packed/indexed flags and optional Metal buffer. The earlier real qualification belongs to the exact transferred former GPU blob `17bc42ea6959a914fb83b63e93e891af65218746`, including Intel/ARM virtual Metal and strict extra ARM parity RED; the new equivalent source must pass its own normal exact collection, package and mandatory resource runs. No main/Ready/release, no re-run for a better result.
