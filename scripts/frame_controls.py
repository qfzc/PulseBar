"""Diagnostic ablations. All use isolated default collectors."""

from frame_regions import regions
from memory_trial import counters, process, wait_for, send, extract
from pathlib import Path
import os, tempfile, json, time

with tempfile.TemporaryDirectory() as tmp:
    b, c, _ = extract(Path(tmp), "arm64")
    for mode in ["default", "solid", "blank", "text", "workers2", "default"]:
        if mode == "workers2":
            os.environ["TOKIO_WORKER_THREADS"] = "2"
        flags = ["--pin"] + (["--" + mode] if mode in ("blank", "text") else [])
        with process(flags, c, b) as (a, l, s):
            wait_for(a, l, "Tray created")
            if mode == "workers2":
                del os.environ["TOKIO_WORKER_THREADS"]
            time.sleep(5)
            row = dict(mode=mode, hidden=counters(a)[0])
            for n in range(1, 11):
                send(a, "toggle")
                wait_for(a, l, "Panel visible=true", n)
                if n == 1:
                    if mode == "solid":
                        send(a, "solid")
                        wait_for(a, l, "Glass false")
                    time.sleep(2)
                    row["open"] = counters(a)[0]
                time.sleep(0.45)
                send(a, "hide")
                wait_for(a, l, "Closed", n)
                time.sleep(0.35)
            row["closed"] = counters(a)[0]
            row["regions"] = regions(a)
            print(json.dumps(row), flush=True)
