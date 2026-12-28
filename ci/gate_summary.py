#!/usr/bin/env python3
"""Show the resource gate's evidence on the run page. It explains and never decides.

The verdicts come from perf_gate.py; this file only reads evidence.json. The
charts are plain text, so they need no picture hosting and no artifact quota.
"""
import argparse
import json
import os
from pathlib import Path
import statistics

GROWTH = "confirmed_regression"
UNCLEAR = "inconclusive_regression"
UNSTABLE = "measurement_unreliable"
ONCE = "not_reproduced"
STATUS = {
    GROWTH: "🔴 grew",
    UNCLEAR: "🟡 unclear",
    UNSTABLE: "🟡 too noisy to judge",
    ONCE: "🟡 grew in one series only",
    "repeat_required": "🟡 not finished",
    "not_detectable_with_current_runner": "🟢 no growth seen",
    "not_confirmed_noise": "🟢 no growth seen",
    "not_increased": "🟢 not higher",
    "diagnostic_only": "⚪ information only",
}
BLOCKING = (GROWTH, UNCLEAR, UNSTABLE, ONCE)
METRICS = {
    "rss_kib": "peak memory",
    "cpu_seconds": "processor time",
    "wall_seconds": "total time",
    "gpu_p50_ms": "GPU time, typical frame",
    "gpu_p95_ms": "GPU time, slow frames (p95)",
    "wall_p50_ms": "whole frame, typical",
    "wall_p95_ms": "whole frame, slow frames (p95)",
    "cold_prepare_ms": "first preparation",
    "prepare_p50_ms": "preparation, typical frame",
    "prepare_p95_ms": "preparation, slow frames (p95)",
    "submitted_segments": "segments drawn",
    "submitted_vertices": "vertices drawn",
}
CHART = 48
SIDE = 10  # cells on each side of zero in the small change bar
NOISE = 5  # cells that stand for the runner's own noise


def split(metric):
    """'first/fhd-chase16/rss_kib' -> group, scene, measured value."""
    *scene, kind = metric.split("/")
    if scene[0] == "first":
        return "Start and first image of the whole program", scene[-1], kind
    if scene[0] == "scene_process":
        return "All scenes together", "all scenes", kind
    return "Drawing, scene by scene", scene[-1], kind


def title(metric):
    group, scene, kind = split(metric)
    first = "first image, " if group.startswith("Start") else ""
    return f"{first}{scene}: {METRICS.get(kind, kind)}"


def number(value, kind):
    if kind == "rss_kib":
        return f"{value / 1024:.2f} MiB"
    if kind.endswith("_seconds"):
        return f"{value:.3f} s"
    if kind.endswith("_ms"):
        return f"{value:.3f} ms"
    return f"{value:,.0f}"


def difference(value, kind):
    if kind == "rss_kib" and abs(value) < 1024:
        return f"{value:+.0f} KiB"
    if kind.endswith("_seconds") and abs(value) < 0.1:
        return f"{value * 1000:+.1f} ms"
    sign = "-" if value < 0 else "+"
    return sign + number(abs(value), kind)


def change_bar(delta, noise):
    """Change from zero; the shaded middle is as wide as the runner's own noise."""
    if noise > 0:
        filled = min(SIDE, round(abs(delta) / noise * NOISE))
    else:
        filled = SIDE if delta else 0
    if delta and not filled:
        filled = 1
    shade = "·" * (SIDE - NOISE) + "░" * NOISE
    if delta < 0:
        return shade[:SIDE - filled] + "█" * filled + "│" + shade[::-1]
    return shade + "│" + "█" * filled + shade[::-1][filled:]


def runs(value, variant):
    return [x for block in value["blocks"] for x in block[variant]]


def run_chart(value, kind):
    """Every single run on one common axis: do the two versions overlap?"""
    base, new = runs(value, "base"), runs(value, "candidate")
    low, high = min(base + new), max(base + new)
    span = high - low

    def line(values, sign):
        cells = [0] * CHART
        for x in values:
            cells[round((x - low) / span * (CHART - 1)) if span else 0] += 1
        return "".join("·" if n == 0 else sign if n == 1 else str(min(n, 9)) for n in cells)

    left, right = number(low, kind), number(high, kind)
    return [
        "```text",
        f"main     {line(base, '○')}  median {number(statistics.median(base), kind)}",
        f"this PR  {line(new, '●')}  median {number(statistics.median(new), kind)}",
        f"         {left}{right.rjust(CHART - len(left))}",
        "```",
    ]


def grown_series(value):
    """The chart of growth that did not repeat belongs to the series that grew."""
    again = value.get("second_series")
    return again if value["verdict"] == ONCE and again["verdict"] == GROWTH else value


def noise_of(value):
    return value.get("aa_resolution_percent", 0.0)


def reason(value, kind):
    blocks = len(value["blocks"])
    change = f"{difference(value['median_delta'], kind)} ({value['delta_percent']:+.2f}%)"
    noise = f"±{noise_of(value):.2f}%"
    if value["verdict"] == GROWTH and "aa_resolution_percent" not in value:
        return f"{change}. This count is exact, so any increase stops the merge."
    if value["verdict"] == GROWTH:
        return (f"{change}. Higher in {value['upward_blocks']} of {blocks} rounds, and in "
                f"{value['disjoint_higher_blocks']} of them both runs of this PR were above both runs of main. "
                f"The same program measured twice differs by up to {noise}, so this is more than noise.")
    if value["verdict"] == ONCE:
        again = value["second_series"]
        return (f"{change} in the first series. The second series, measured right after it, shows "
                f"{difference(again['median_delta'], kind)} ({again['delta_percent']:+.2f}%). Only one of them confirms growth, "
                "so it does not count. The chart shows that series.")
    if value["verdict"] == UNCLEAR:
        middle = "" if value["median_delta"] > 0 else "The middle value did not grow. "
        return (f"{change}. {middle}Higher in {value['upward_blocks']} of {blocks} rounds; the noise is {noise}. "
                "Not enough to confirm growth and not enough to rule it out.")
    return (f"{change}, but the same program measured twice already differs by up to {noise}. "
            "This runner could not measure it well enough; it says nothing about the code.")


def table(head, right, rows):
    marks = ["---:" if i in right else "---" for i in range(len(head))]
    return ["| " + " | ".join(r) + " |" for r in [head, marks, *rows]]


def metric_rows(summary, metrics):
    rows = []
    for metric in metrics:
        value, kind = summary[metric], split(metric)[2]
        rows.append([
            f"{split(metric)[1]}: {METRICS.get(kind, kind)}",
            number(value["baseline"], kind), number(value["candidate"], kind),
            f"{value['delta_percent']:+.2f}%",
            f"`{change_bar(value['delta_percent'], noise_of(value))}`",
            f"±{noise_of(value):.2f}%" if "aa_resolution_percent" in value else "exact",
            STATUS.get(value["verdict"], value["verdict"]),
        ])
    return rows


def problem_section(heading, summary, metrics):
    if not metrics:
        return []
    lines = [f"### {heading}", ""]
    for metric in metrics:
        value, kind = summary[metric], split(metric)[2]
        lines += [f"**{title(metric)}** (`{metric}`)", "", reason(value, kind), "",
                  *run_chart(grown_series(value), kind), ""]
    return lines


def compare_section(name, summary):
    by = {v: [m for m in summary if summary[m]["verdict"] == v] for v in BLOCKING}
    lines = [] if name == "base" else [f"## Extra comparison: {name}", ""]
    lines += problem_section("🔴 Confirmed growth", summary, by[GROWTH])
    lines += problem_section("🟡 Unclear: some rounds higher, some not", summary, by[UNCLEAR])
    lines += problem_section("🟡 Grew in only one of the two series", summary, by[ONCE])
    # Noise is a property of the runner: one line each is enough.
    if by[UNSTABLE]:
        lines += ["### 🟡 Too noisy to judge", ""]
        lines += [f"- **{title(m)}**: {reason(summary[m], split(m)[2])}" for m in by[UNSTABLE]]
        lines += [""]
    if any(by[v] for v in (GROWTH, UNCLEAR, ONCE)):
        lines += ["Each sign is one run, a digit is several runs at the same place. "
                  "○ and ● in separate places: a real difference. Mixed: noise.", ""]
    groups = {}
    for metric in summary:
        groups.setdefault(split(metric)[0], []).append(metric)
    checks = []
    for group, metrics in groups.items():
        verdicts = [summary[m]["verdict"] for m in metrics]
        bad = [f"{verdicts.count(v)} {STATUS[v].split(' ', 1)[1]}" for v in BLOCKING if v in verdicts]
        sign = "🔴" if GROWTH in verdicts else "🟡" if bad else "🟢"
        checks.append([group, sign, f"{len(metrics)} values" + ("".join(f", {b}" for b in bad) or ", no growth seen")])
    lines += ["### All checks", "", *table(["Check", "Status", "Details"], set(), checks), ""]
    for group, metrics in groups.items():
        lines += [f"<details><summary>{group}: all {len(metrics)} values</summary>", "",
                  *table(["Value", "main", "this PR", "Change", "Change against noise", "Noise", "Result"],
                         {1, 2, 3, 5}, metric_rows(summary, metrics)), "", "</details>", ""]
    return lines


def render(evidence):
    status = evidence.get("status")
    if status in ("not_rust_affecting", "no_rust_either_tree"):
        return "# 🟢 Resource gate: not needed\n\nThis change does not touch the Rust program.\n"
    comparisons = evidence.get("comparisons", {}).values()
    if comparisons and all(c.get("status") == "identical_programs" for c in comparisons):
        return ("# 🟢 Resource gate: not needed\n\nThe program is byte for byte the same with and without this PR, "
                "so it cannot use more resources.\n")
    summaries = {name: c["summary"] for name, c in evidence.get("comparisons", {}).items() if c.get("summary")}
    finished = status in ("no_confirmed_regression", GROWTH, UNCLEAR)
    counts = {v: sum(m["verdict"] == v for s in summaries.values() for m in s.values()) for v in BLOCKING}
    if not finished:
        head = "🔴 not finished"
        why = f"The measurement stopped before a result: {evidence.get('error') or 'see the log'}."
    elif status == GROWTH:
        head = "🔴 stopped, this PR uses more resources"
        why = f"{counts[GROWTH]} value(s) grew for certain. The rule is zero confirmed growth."
    elif status == UNCLEAR:
        head = "🟡 no confirmed growth, some values unclear"
        why = (f"No growth is confirmed. {counts[UNCLEAR]} value(s) are unclear and {counts[UNSTABLE]} were too noisy "
               "to judge. This also happens when the program did not change.")
        if counts[ONCE]:
            why += f" {counts[ONCE]} value(s) grew in only one of the two series."
    else:
        head = "🟢 passed"
        why = "No value grew more than this runner can measure."
    lines = [f"# Resource gate: {head}", "", why, "",
             f"main `{str(evidence.get('base'))[:9]}` against this PR merged into it `{str(evidence.get('head'))[:9]}`, "
             "same runner, software graphics (not a real graphics card).", ""]
    for name, summary in summaries.items():
        lines += compare_section(name, summary)
    if summaries:
        lines += ["How to read `·····░░░░░│██████····`: the line is zero, the bar is the change of this PR "
                  "(right is more, left is less), the shaded part is the noise of this runner. "
                  "A bar inside the shaded part means nothing.", "",
                  "Scene names: `tree-chase16` is the Christmas tree, chase camera, zoom 16. `wide` is 3440x1440, "
                  "the others are 1920x1080.", ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("evidence", type=Path)
    args = parser.parse_args()
    if args.evidence.exists():
        text = render(json.loads(args.evidence.read_text(encoding="utf-8")))
    else:
        text = "# 🔴 Resource gate: not finished\n\nNothing was measured; the log of the failed step says why.\n"
    target = os.environ.get("GITHUB_STEP_SUMMARY")
    if target:
        with open(target, "a", encoding="utf-8") as stream:
            stream.write(text)
    else:
        print(text)


if __name__ == "__main__":
    main()
