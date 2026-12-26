"""Validate all raw samples and generate portable CSV files for the memory review."""

import argparse
import csv
import json
from math import ceil
from pathlib import Path
from statistics import median

STAGES = ("native", "hidden", "open", "cycled")


def stats(rows):
    assert len(rows) == 61
    times, rss, cpu, visibility = zip(*rows)
    dt = times[-1] - times[0]
    assert dt >= 60 and all(0 < y - x < 2 for x, y in zip(times, times[1:]))
    assert all(x <= y for x, y in zip(cpu, cpu[1:]))
    assert min(rss) > 0 and len(set(visibility)) == 1
    return {
        "seconds": round(dt, 3),
        "median": median(rss),
        "p95": sorted(rss)[ceil(0.95 * len(rows)) - 1],
        "peak": max(rss),
        "first15": median(rss[:15]),
        "last15": median(rss[-15:]),
        "cpu": round((cpu[-1] - cpu[0]) * 100 / dt, 4),
    }


def validated(path, rounds):
    meta, *records = [json.loads(line) for line in path.read_text().splitlines()]
    assert meta["unit"] == "MiB"
    accepted = []
    for i in range(1, rounds + 1):
        trial = [r for r in records if r["run"] == i]
        for native in [True, False]:
            begins = [
                n
                for n, r in enumerate(trial)
                if r["stage"] == "begin" and r["native"] == native
            ]
            group = []
            for r in trial[begins[-1] + 1 :]:
                if r["stage"] == "begin":
                    break
                if r["stage"] == "invalid":
                    raise ValueError("Final attempt invalid")
                group.append(r)
            samples = [r for r in group if r["stage"] in STAGES]
            assert [r["stage"] for r in samples] == (
                ["native"] if native else list(STAGES[1:])
            )
            if not native:
                assert [r["cycle"] for r in group if r["stage"] == "close"] == list(
                    range(1, 11)
                )
            for r in samples:
                assert r["samples"][0][3] == int(r["stage"] == "open")
                for k, v in stats(r["samples"]).items():
                    assert r[k] == v, (k, r[k], v)
            accepted.extend(group)
    return meta, accepted


def export(folder):
    mixed = []
    for path, rounds in [("arm64.jsonl", 3), ("rosetta.jsonl", 1)]:
        meta, records = validated(folder / path, rounds)
        mixed.extend(dict(arch=meta["arch"], **r) for r in records)
    rows = [r for r in mixed if r["stage"] in STAGES]
    controls = {(r["arch"], r["run"]): r for r in rows if r["stage"] == "native"}
    for r in rows:
        ref = controls[r["arch"], r["run"]]
        r["delta"] = r["median"] - ref["median"]
        r["drift"] = r["last15"] - r["first15"]
    fields = [
        "arch",
        "run",
        "stage",
        "seconds",
        "median",
        "p95",
        "peak",
        "delta",
        "first15",
        "last15",
        "drift",
        "cpu",
        "snapshots",
        "redraw",
        "blur",
    ]
    with (folder / "summary.csv").open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=fields, extrasaction="ignore")
        writer.writeheader()
        writer.writerows(rows)
    with (folder / "cycles.csv").open("w", newline="") as f:
        writer = csv.writer(f)
        writer.writerow(["arch", "run", "cycle", "rss_MiB"])
        for r in mixed:
            if r["stage"] == "close":
                writer.writerow([r["arch"], r["run"], r["cycle"], r["rss"]])
    arm = [r for r in rows if r["arch"] == "arm64"]
    for case in STAGES:
        rs = [r for r in arm if r["stage"] == case]
        values = [v[1] for r in rs for v in r["samples"]]
        print(
            case,
            "pooled median, p95, max",
            median(values),
            sorted(values)[ceil(0.95 * len(values)) - 1],
            max(values),
        )
        print(
            "p95 spread",
            max(r["p95"] for r in rs) - min(r["p95"] for r in rs),
            "median increments",
            [r["delta"] for r in rs],
        )
    # Calibrate only. Freeze limits after user approval, never rebase per build.
    for mode, stages in [("hidden", ("hidden", "cycled")), ("open", ("open",))]:
        rs = [r for r in arm if r["stage"] in stages]
        worst = max(r["p95"] for r in rs)
        high = max(r["peak"] for r in rs)
        print(
            mode,
            "worst p95, peak, suggested cap",
            worst,
            high,
            4 * ceil(max(worst * 1.1, worst + 8, high + 4) / 4),
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("folder", type=Path)
    export(parser.parse_args().folder)
