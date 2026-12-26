"""Alternate pinned open requests in two isolated releases to reduce time drift."""

from memory_trial import compile_probe, extract, panel, process, send, wait_for
import sys
import tempfile
import time
import json
from contextlib import ExitStack
from pathlib import Path

with ExitStack() as stack:
    root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
    probe = compile_probe(root)
    apps = {}
    for v in ["0.1.2", sys.argv[1] if len(sys.argv) > 1 else "0.1.3"]:
        binary, config, _ = extract(root, "arm64", v)
        app, log, _ = stack.enter_context(process(["--pin"], config, binary))
        wait_for(app, log, "Tray created")
        apps[v] = (app, log)
    for i in range(1, 42):
        for v in list(apps)[:: 1 if i % 2 else -1]:
            a, l = apps[v]
            start = time.monotonic()
            send(a, "toggle")
            wait_for(a, l, "Panel visible=true", i)
            elapsed = (time.monotonic() - start) * 1000
            time.sleep(0.4)
            assert panel(probe, a)
            send(a, "hide")
            wait_for(a, l, "Closed", i)
            time.sleep(0.2)
            assert not panel(probe, a)
            if v == "0.1.4":
                assert (
                    "Surface fallback" not in l.read_text()
                    and "Surface bytes=" in l.read_text()
                )
            print(
                json.dumps(dict(version=v, cycle=i, visible_ms=round(elapsed, 3))),
                flush=True,
            )
