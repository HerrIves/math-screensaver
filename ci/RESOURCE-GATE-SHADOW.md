# Resource evidence: three-state shadow report

**Proposal only.** Neither the measurement driver/harness nor its calibration,
thresholds, required exit behaviour or branch protection is changed. The new
step reads the existing `evidence.json` and creates `shadow-status.json`.
It is explicitly non-binding (`continue-on-error`). It is not a new required
check. Once this reporter exists on a target branch, that target's reporter is
used for reporting; a candidate's own reporter cannot certify itself.

| Shadow state | Evidence | What it means |
|---|---|---|
| Red | Confirmed increase in CPU/GPU/total wall/peak RSS or exact submitted geometry; missing/invalid evidence | Fix and remeasure. Technical failure is not a measured resource increase. |
| Yellow | A/A resolution outside the existing approved 10% time / 2% RSS targets, positive signal outside resolution with insufficient support, or non-reproduced increase | Unknown, not a pass and not a confirmed regression. Compare fresh matched runs. A test branch is not a stable release. |
| Green | No detected growth at adequate measured A/A resolution (including `not_detectable_with_current_runner` within that resolution); exact geometry does not increase | Only the measured software-proxy criterion is satisfied. It is not proof of mathematical zero change or energy savings. |

The byte-identical case is explicitly labelled `byte_identical`; there is no
measurement, and the note says so instead of naming an A/A resolution. The same
holds for a non-Rust case, labelled `not_applicable`. Internal
prepare timing remains diagnostic. All source verdicts, raw runs, absolute
numbers and A/A resolutions stay in the original evidence. No automatic change
to the existing check, its output, or its exit code: for example main
`50f9143f` warns on inconclusive results, whereas the reviewed stacked targets
failed those signals. The reporting command returns nonzero for shadow red in
its own non-binding step only. Yellow is never described as release-qualified.

## The receipt alone is not enough

The gate writes its receipt before it cleans up and exits. The workflow
therefore passes the real outcome of the required step to the reporter:

| Outcome of the required step | Receipt | Shadow |
|---|---|---|
| `success` | no confirmed increase | Green or yellow, from the evidence |
| `failure` | confirmed increase | Red, from the evidence |
| `failure` | no confirmed increase, for example an error after the last write | Technical red |
| `cancelled`, `skipped`, empty or unknown | any | Technical red |

The rejected evidence is kept under `unaccepted_evidence` for diagnosis. A gate
that still fails on unclear values is also a technical red here, because its
receipt does not say why the step failed. A replay of an old receipt without an
outcome is marked `"gate_outcome": "not_provided"`.

The reporter also recomputes what links the numbers: the blocks and medians of
every summary from its raw runs, the A/A resolution from the raw A/A runs, and
one adapter for the A/A, A/B and second series. It does not recompute verdicts.

## Potential future RSS exception, disabled

Candidate example: a **confirmed** small peak-RSS increase may merit review if
both independent series show a positive increase no greater than **8 MiB
(8192 KiB) AND 5%**, each at adequate A/A RSS resolution (≤2%). These are
proposed absolute and relative limits, not approved policy. The report lists
only eligible metrics for review. It does **not** make red yellow or green.
A separate sustained-memory/leak test and an explicit owner decision are
needed; peak RSS alone cannot exclude a leak. Larger increases, unknown or
incomplete evidence, and memory leaks cannot receive the exception. CPU,
GPU, total wall and geometry rules are not relaxed.

For performance-only changes, preserve expected pixel identity and check
motion and camera transitions. For intentional visible changes, show matched
before/after, describe the exact new effect, measure its incremental resource
cost, and request approval for the explicit trade-off; no global exemption
from the gate. Stable release qualification requires independent visual
acceptance, matched real-device CPU/GPU/power/energy evidence and existing
platform/security checks. Software Vulkan timings do not establish physical
watts or other GPUs' results. Green, yellow and red in this report never
automatically authorize release.

## Backtest: exact historical runs, 2026-12-29

Replayed the **final printed metric summaries** of the eight public jobs below,
without rerunning or selecting measurements. Every comparison has 102 metrics
(72 gated and 30 diagnostics). Green includes within-resolution undetectable
growth at adequate A/A resolution. Yellow distinguishes genuine unresolved
signals from the recorded confirmed regressions; it does not convert them
to a release pass. Historical required-check outcomes were red for the six
yellow PRs and for the real and deliberately slow regressions.

| PR / exact merge or trial input | Job | Original job | Shadow | G / Y / R | Yellow reason count I / U |
|---|---|---|---|---:|---:|
| #135 `62421367637ac6c06cf5a1355eaa5837b79eb515` | [52474279089](https://github.com/HerrIves/math-screensaver/actions/runs/52474279089/job/162333102043) | Failure | Yellow | 65 / 7 / 0 | 0 / 7 |
| #138 `e96241d731aa76fa7861683bba8c7e1e722a14b3` | [52487388194](https://github.com/HerrIves/math-screensaver/actions/runs/52487388194/job/162376708431) | Failure | Yellow | 69 / 3 / 0 | 0 / 3 |
| #139 `113a2d633cc08d7c7ce5e0c5aaba980c1946649a` | [52494199259](https://github.com/HerrIves/math-screensaver/actions/runs/52494199259/job/162399647949) | Failure | Yellow | 61 / 11 / 0 | 2 / 9 |
| #141 `9f8426fa2cf0e357f86b33ebc7c8810bba53411b` | [52539003400](https://github.com/HerrIves/math-screensaver/actions/runs/52539003400/job/162551797236) | Failure | Yellow | 71 / 1 / 0 | 0 / 1 |
| #142 `2a728a8e15976f5754afb476cc786188390324b5` | [52537125744](https://github.com/HerrIves/math-screensaver/actions/runs/52537125744/job/162545146754) | Failure | Yellow | 58 / 14 / 0 | 4 / 10 |
| #144 `cc452bd3c2969bf74356021fcf4cbf55a6d65175` | [52542495885](https://github.com/HerrIves/math-screensaver/actions/runs/52542495885/job/162563615547) | Failure | Yellow | 65 / 7 / 0 | 2 / 5 |
| #137 `f1e60c66a050d4be82d3d762c4a1cd4fd80a23c8` | [52495965225](https://github.com/HerrIves/math-screensaver/actions/runs/52495965225/job/162405590277) | Failure | Red | 60 / 10 / 2 | 1 / 9 |
| Intentionally slow specialized fragment shader from `d080d1e6ae3559b425e0ba6cd3814b38711c31fe` | [52528617426](https://github.com/HerrIves/math-screensaver/actions/runs/52528617426/job/162515983107) | Failure | Red | 28 / 2 / 42 | 1 / 1 |

I = inconclusive outside sampled resolution; U = unreliable calibration.
For #141, the only yellow metric is peak RSS (+100 KiB); its uncertainty is
not converted to confirmed improvement. For #137 the old gate found
tree-orbit-wide GPU p95 +12.34% and wall p95 +12.33%; both remain red. The
deliberate slow-shader control remains red: CPU +400.83%, wall +337.22%,
all ten GPU p50 scenes +190.12% to +514.00%. This proves the reporting
classification does not hide these confirmed signals; it does not certify
other aspects of the specialized shader. No physical watts measured.

Full original #141 receipt was additionally replayed by the strict JSON
classifier using the actual public artifact; result 71 green, 1 yellow,
0 red, 30 diagnostic. The other seven replays use rounded job summaries,
not full raw receipts. Summary-only replay cannot establish the two-series
RSS proposal or raw completeness. No memory exception is active.

To reproduce, download the listed **job logs**, not the whole mixed-run log,
then run the backtest. The logs can also be saved from the GitHub UI. This
uses existing evidence, not GitHub reruns; GitHub may expire old logs.

```sh
mkdir -p /tmp/mathsaver-shadow-replay
while read -r run job; do
  gh run view "$run" -R HerrIves/math-screensaver --job "$job" --log \
    > "/tmp/mathsaver-shadow-replay/$job.log"
done <<'JOBS'
52474279089 162333102043
52487388194 162376708431
52494199259 162399647949
52539003400 162551797236
52537125744 162545146754
52542495885 162563615547
52495965225 162405590277
52528617426 162515983107
JOBS
python3 ci/perf_gate_backtest.py /tmp/mathsaver-shadow-replay
```

For the complete original artifact:

```sh
python3 ci/test_perf_gate.py
python3 ci/test_perf_gate_receipt.py
python3 ci/perf_gate_receipt.py --receipt evidence.json --out shadow-status.json
```

Missing or malformed snapshots, missing metrics/blocks, a summary that does not
match its raw runs, a wrong or changed adapter,
unrecognized verdicts or mismatched CI revisions produce technical red.
The gate and all source evidence are left untouched. No exception to the
required gate has been approved.
