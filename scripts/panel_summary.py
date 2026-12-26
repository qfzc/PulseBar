"""Build an auditable CSV from successful 61-point panel_bench windows."""

import sys, csv, json, statistics
from pathlib import Path

writer = csv.writer(sys.stdout)
writer.writerow(
    [
        "version",
        "round",
        "stage",
        "seconds",
        "cpu_pct",
        "rss_median_mib",
        "rss_p95_mib",
        "physical_median_mib",
        "physical_p95_mib",
        "updates",
        "redraws",
        "submissions",
        "fallbacks",
    ]
)
for path in sorted(Path(sys.argv[1]).glob("[0-9]*.jsonl")):
    rows = list(map(json.loads, path.open()))
    if any("invalid" in r for r in rows):
        continue
    phases = [r for r in rows if "samples" in r]
    assert [r["stage"] for r in phases] == ["hidden", "open", "cycled", "reopened"]
    for r in phases:
        rss = [v[1] for v in r["samples"]]
        phys = r["phys_MiB"]
        assert len(rss) == len(phys) == 61 and r["seconds"] >= 60
        assert all(
            bool(v[-1]) == (r["stage"] in ["open", "reopened"]) for v in r["samples"]
        )
        assert r["median"] == statistics.median(rss) and r["p95"] == sorted(rss)[57]
        writer.writerow(
            [
                rows[0]["version"],
                r["run"],
                r["stage"],
                r["seconds"],
                r["cpu"],
                r["median"],
                r["p95"],
                statistics.median(phys),
                sorted(phys)[57],
                r["snapshots"],
                r["redraw"],
                r["submitted"],
                r["fallback"],
            ]
        )
