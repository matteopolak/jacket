#!/usr/bin/env python3
"""Render `jaic_sweep.py --results` files as a Markdown table of pass/fail per mode, then the
failures. Each argument is `LABEL=FILE` (the label names the interpreted or native pass, a shard
or a platform); the same label may repeat across shards and its counts add up.

    sweep_summary.py interpreted=a.json native=b.json >> "$GITHUB_STEP_SUMMARY"

Exits 1 when any case failed, so the summary step can gate the job.
"""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

OUTCOMES = ("pass", "fail", "built-only", "unavailable", "not-run-natively", "disabled")


def summarize(results: dict[str, list[dict]]) -> tuple[str, bool]:
    """(Markdown, whether every case in `results` passed or was skipped) for outcomes by label."""
    lines = ["| run | case mode | " + " | ".join(OUTCOMES) + " |", "|" + " --- |" * (len(OUTCOMES) + 2)]
    failures = []
    for label, rows in results.items():
        by_mode = defaultdict(Counter)
        for row in rows:
            by_mode[row["mode"]][row["outcome"]] += 1
            if row["outcome"] == "fail":
                failures.append((label, row))
        for mode in sorted(by_mode):
            lines.append(f"| {label} | {mode} | " + " | ".join(str(by_mode[mode][o]) for o in OUTCOMES) + " |")
    if failures:
        lines += ["", "### Failures", ""]
        lines += [f"- `{row['id']}` ({label}): {row['detail']}" for label, row in failures]
    return "\n".join(lines) + "\n", not failures


def main(argv: list[str]) -> int:
    results: dict[str, list[dict]] = defaultdict(list)
    for arg in argv:
        label, _, path = arg.partition("=")
        results[label] += json.loads(Path(path).read_text(encoding="utf-8"))
    text, ok = summarize(results)
    print(text)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
