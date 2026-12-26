"""Separate Darwin diagnostic. Only save aggregate vmmap rows of isolated children."""

from memory_trial import extract, counters
from measure import process, send, wait_for
from pathlib import Path
import sys
import tempfile
import time
import subprocess
import json


def regions(app):
    lines = subprocess.check_output(
        ["vmmap", "-summary", str(app.pid)], text=True
    ).splitlines()
    names = (
        "Malloc Large (empty)",
        "Malloc Large",
        "Malloc Small",
        "CoreAnimation",
        "mapped file",
        "__TEXT",
        "Untagged",
    )
    groups = {}
    for name in names:
        for line in lines:
            if line.startswith(name + "  "):
                groups[name] = line[len(name) :].split()[1]
    totals = [line.split() for line in lines if line.startswith("TOTAL ")]
    return dict(
        resident=groups,
        dirty=totals[0][3],
        allocated=totals[-1][6],
        allocations=int(totals[-1][5]),
    )


def run(version):
    with tempfile.TemporaryDirectory() as t:
        binary, config, _ = extract(Path(t), "arm64", version)
        with process(["--pin"], config, binary) as (a, log, start), process(
            ["--pin"], config, binary
        ) as (b, _, _):

            def point(phase):
                row = dict(
                    phase=phase,
                    seconds=round(time.monotonic() - start, 2),
                    rss_mib=counters(a)[0],
                    control_mib=counters(b)[0],
                    panel=regions(a),
                    control=regions(b),
                )
                print(json.dumps(row), flush=True)

            time.sleep(6)
            point(0)
            for i in range(1, 41):
                send(a, "toggle")
                wait_for(a, log, "Panel visible=true", i)
                time.sleep(0.45)
                if i == 1:
                    point("open")
                send(a, "hide")
                wait_for(a, log, "Closed", i)
                time.sleep(0.35)
                if i in (1, 10, 20, 40):
                    point(i)
            time.sleep(60)
            point("rest")


if __name__ == "__main__":
    run(sys.argv[1])
