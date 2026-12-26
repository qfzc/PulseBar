"""Check how much of the frame cache remains after a short panel visit."""

from memory_trial import extract, process, wait_for, send, counters
from frame_regions import regions
from contextlib import ExitStack
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import time, tempfile, json

with tempfile.TemporaryDirectory() as t, ThreadPoolExecutor(2) as pool:
    builds = [extract(Path(t), "arm64", v) for v in ("0.1.2", "0.1.3")]
    for n in range(1, 7):
        with ExitStack() as stack:
            cases = {}
            for i in ([0, 1] if n % 2 else [1, 0]):
                b, c, _ = builds[i]
                a, l, _ = stack.enter_context(process(["--pin"], c, b))
                wait_for(a, l, "Tray created")
                cases[i] = (a, l)
            time.sleep(4)

            def record(phase):
                data = {str(i + 2): counters(a)[0] for i, (a, l) in cases.items()}
                row = dict(run=n, phase=phase, rss=data)
                if phase == "closed":
                    jobs = {
                        str(i + 2): pool.submit(regions, a)
                        for i, (a, l) in cases.items()
                    }
                    row["maps"] = {k: v.result() for k, v in jobs.items()}
                print(json.dumps(row), flush=True)

            record("hidden")
            for cycle in range(1, 11):
                for i, (a, l) in cases.items():
                    send(a, "toggle")
                    wait_for(a, l, "Panel visible=true", cycle)
                time.sleep(0.45)
                if cycle == 10:
                    record("open")
                for i, (a, l) in cases.items():
                    send(a, "hide")
                    wait_for(a, l, "Closed", cycle)
                time.sleep(0.4)
                if cycle == 1:
                    record("first")
            record("closed")
