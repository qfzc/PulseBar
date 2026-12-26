"""Invasive probes are run separately from the serial trials. Save aggregates only."""

from memory_trial import extract, process, send, wait_for, counters
from memory_footprint import footprint
from frame_regions import regions
from pathlib import Path
import os, re, subprocess as sp, tempfile, time, json


def trace(a):
    vm = sp.check_output(["vmmap", "-w", str(a.pid)], text=True)
    addresses = re.findall(
        r"Malloc Large (?:\(empty\) +)? *([0-9a-f]+)-[0-9a-f]+\s+\[\s*26\d\dK", vm
    )
    hits = []
    for address in addresses:
        data = sp.run(
            ["malloc_history", str(a.pid), hex(int(address, 16) + 131072)],
            text=True,
            capture_output=True,
        )
        hits.append(
            [
                name
                for name in [
                    "prepare_image",
                    "copy_image",
                    "create_image_data_handle",
                    "calloc",
                    "pulsebar-desktop",
                ]
                if name in data.stdout
            ]
        )
    return hits


def record(a, log, stage):
    data = sp.check_output(["footprint", "-p", str(a.pid), "-f", "bytes"], text=True)
    lines = [
        l.strip()
        for l in data.splitlines()
        if re.search("IOSurface|CoreAnimation|IOKit|shared memory", l, re.I)
        and "/" not in l
    ]
    events = log.read_text()
    print(
        json.dumps(
            dict(
                version=v,
                stage=stage,
                regions=regions(a),
                ledger=lines,
                rss=counters(a)[0],
                physical=footprint(a),
                surface_sizes=sorted(set(re.findall(r"Surface bytes=(\d+)", events))),
                submits=events.count("Surface bytes="),
                fallback=events.count("Surface fallback"),
            )
        ),
        flush=True,
    )


with tempfile.TemporaryDirectory() as t:
    for v in ["0.1.2", "0.1.4"]:
        b, c, _ = extract(Path(t), "arm64", v)
        for logging in [False, True]:
            if logging:
                os.environ.update(
                    MallocStackLogging="1", MallocStackLoggingNoCompact="1"
                )
            with process(["--pin"], c, b) as (a, l, _):
                if logging:
                    del (
                        os.environ["MallocStackLogging"],
                        os.environ["MallocStackLoggingNoCompact"],
                    )
                wait_for(a, l, "Tray created")
                time.sleep(3)
                if not logging:
                    record(a, l, "hidden")
                for i in range(1, 11):
                    send(a, "toggle")
                    wait_for(a, l, "Panel visible=true", i)
                    time.sleep(0.5)
                    if i == 1 and not logging:
                        record(a, l, "open")
                    send(a, "hide")
                    wait_for(a, l, "Closed", i)
                    time.sleep(0.35)
                if logging:
                    print(
                        json.dumps(dict(version=v, stage="stack", zones=trace(a))),
                        flush=True,
                    )
                else:
                    record(a, l, "closed")
                    time.sleep(8)
                    record(a, l, "rest")
