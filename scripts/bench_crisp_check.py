#!/usr/bin/env python3
"""Median wall + peak RSS for `crisp check` (no GNU time required)."""
from __future__ import annotations

import resource
import statistics
import subprocess
import sys
import time


def run_once(crisp: str, corpus: str) -> tuple[float, int]:
    start = time.perf_counter()
    subprocess.run([crisp, "check", corpus], capture_output=True, check=False)
    wall = time.perf_counter() - start
    rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    return wall, rss


def median(vals: list[float]) -> float:
    return statistics.median(vals) if vals else 0.0


def main() -> None:
    old, new, corpus, runs = sys.argv[1:5]
    runs_n = int(runs)
    old_w, old_r, new_w, new_r = [], [], [], []
    for i in range(runs_n):
        if i % 2 == 0:
            w, r = run_once(old, corpus)
            old_w.append(w)
            old_r.append(r)
            w, r = run_once(new, corpus)
            new_w.append(w)
            new_r.append(r)
        else:
            w, r = run_once(new, corpus)
            new_w.append(w)
            new_r.append(r)
            w, r = run_once(old, corpus)
            old_w.append(w)
            old_r.append(r)
    ow, nw = median(old_w), median(new_w)
    orss, nrss = median(old_r), median(new_r)
    pw = (nw - ow) / ow * 100 if ow else 0
    pr = (nrss - orss) / orss * 100 if orss else 0
    print(f"| {corpus} | wall (s) | {ow:.3f} | {nw:.3f} | {pw:+.1f}% |")
    print(f"| {corpus} | peak RSS (KB) | {orss:.0f} | {nrss:.0f} | {pr:+.1f}% |")


if __name__ == "__main__":
    main()