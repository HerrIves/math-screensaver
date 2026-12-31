# Historical gate v2 controls

These fixtures preserve the observed inputs of archived GitHub-hosted software
Vulkan experiments; they are **not** release qualification or a claim that the
new gate has passed. The original jobs remain failed. Relative results refer
to the historical driver; new warmed CPU, material sharding, transition, leak,
frame scheduling, and absolute-cap confirmation data cannot be manufactured.

## Reading the data

Each JSON has a source run/job, exact revisions where obtainable, runner
image, driver Git blob SHA, and evidence provenance. Seven original artifact
ZIP SHA-256 digests were independently verified before reading evidence.json.
The ephemeral deliberately slowed shader trial had no artifact; its exact
injected change, transient candidate prefix, and log-derived observations
are recorded instead. All adapter descriptions are hosted software renderers,
not physical hardware. CPU models were not reported in these logs.

`comparisons.<name>.blocks` retains ordered A/A, A/B and, when run,
second-series blocks. Each row is a vector described by `row_fields`.
Zip `metric_columns` with `raw_per_process_metrics` for the individual
observations used by the old gate; suffixes specify units. These are exact
artifact inputs, not rounded logged medians. A null means unavailable.
`nearest_rank_columns` and `nearest_rank_quantiles` supply the nearest-rank
quantiles independently derived from raw frame samples for evaluating the
corrected percentile convention without importing every full frame trace.
`first_image_sha256_columns` and `case_order` likewise identify the image
hashes and program observations. The `old_summary` and calibration are old
driver values, suitable for cross-checking policy replay, never trusted alone
in a live gate. Negative-trial `old_summary` values instead have the precision
printed in the source log, and its individual process metrics absent from
that log are null. Full per-frame traces and original log text are omitted
for compactness; original ZIP and JSON digests are recorded when available.

The seven positive/near-positive controls are a retrospective subset
expecting warnings rather than confirmed relative frame regressions.
Run 52563621249 has one candidate scene peak of 308300 KiB and one target
peak of 307476 KiB, both above 307200 KiB. No second series was acquired by
that old driver; this is unconfirmed, not a pass. Run 52856777268 also has an
independent verified G1 failure on both hosted Metal architectures (run
52856777342). The repaired candidates' resource measurements do not repair
that historical failure. Run 52539626042 is the known negative timing
control: the injected shader slowdown produces confirmed GPU and wall
increases in all ten scenes in both series, with specialized program
selection 56/56 throughout.

The fixture corpus does not change policy, provide an active waiver, or
authorize missing results. A full qualification must execute the new gate on
comparable hosted workloads and verify required negative controls by their
intended failure reason.
