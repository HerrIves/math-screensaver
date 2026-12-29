#!/usr/bin/env python3
"""Replay final metric summaries from the listed public historical job logs.

Download logs as JOB_ID.log. Unlike the full receipt reporter, this replay
cannot inspect raw series or test small-RSS exception eligibility.
"""
import argparse
from pathlib import Path
import re

from perf_gate_receipt import ALL_CASES, expected_metrics, summarize

JOBS = {
    "135": 162333102043,
    "138": 162376708431,
    "139": 162399647949,
    "141": 162551797236,
    "142": 162545146754,
    "144": 162563615547,
    "137": 162405590277,
    "slow negative control": 162515983107,
}
ROW = re.compile(r"(?:^|\s)base ([\w/-]+): (\d+\.\d+) -> (\d+\.\d+)"
                 r" \([+-]?\d+\.\d+%\) (\w+); delta=.*?"
                 r"(?:observed A/A resolution=(\d+\.\d+)%|deterministic geometry)")


def replay(text):
    rows = {}
    for line in text.splitlines():
        match = ROW.search(line)
        if not match:
            continue
        metric, baseline, candidate, verdict, resolution = match.groups()
        if "base:" + metric in rows:
            raise ValueError(f"duplicate final summary: {metric}")
        row = {"baseline": float(baseline), "candidate": float(candidate), "verdict": verdict}
        if resolution is not None:
            row["aa_resolution_percent"] = float(resolution)
        rows["base:" + metric] = row
    if set(rows) != {"base:" + metric for metric in expected_metrics(ALL_CASES, True)}:
        raise ValueError("missing final summary metrics")
    return summarize(rows, legacy_status="not_replayed", evidence_basis="rounded_job_log")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", type=Path)
    args = parser.parse_args()
    print("PR | shadow | green | yellow | red | diagnostic")
    print("---|---|---:|---:|---:|---:")
    for pr, job in JOBS.items():
        result = replay((args.logs / f"{job}.log").read_text())
        counts = result["counts"]
        print(f"{pr} | {result['color'].upper()} | {counts['green']} | {counts['yellow']} | "
              f"{counts['red']} | {counts['diagnostic']}")


if __name__ == "__main__":
    main()
