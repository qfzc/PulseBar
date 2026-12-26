"""Supplemental simultaneous comparison, including untouched controls. Darwin only."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
import tempfile
import sys
import time
from memory_trial import (
    compile_probe,
    extract,
    process,
    report,
    sample,
    panel,
    send,
    wait_for,
)

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(4) as pool:
    root = Path(tmp)
    probe = compile_probe(root)
    builds = {
        v: extract(root, "arm64", v)
        for v in [
            sys.argv[4] if len(sys.argv) > 4 else "0.1.2",
            sys.argv[3] if len(sys.argv) > 3 else "0.1.3",
        ]
    }
    for n in range(1, int(sys.argv[2]) + 1):
        with ExitStack() as stack:
            cases = []
            for v in list(builds)[:: 1 if n % 2 else -1]:
                b, c, sha = builds[v]
                for control in [False, True]:
                    a, l, _ = stack.enter_context(process(["--pin"], c, b))
                    f = stack.enter_context(
                        (out / f"{n}-{v}-{int(control)}.jsonl").open("x")
                    )
                    report(f, version=v, control=control, sha256=sha)
                    cases.append((a, l, f, control))

            def phase(stage):
                futures = []
                for a, l, f, control in cases:
                    win = panel(probe, a)
                    assert bool(win) == (stage == "open" and not control)
                    futures.append(
                        pool.submit(
                            sample, f, probe, a, l, stage, win, n, physical=True
                        )
                    )
                for task in futures:
                    task.result()

            for a, l, _, _ in cases:
                wait_for(a, l, "Tray created", timeout=25)
            phase("hidden")
            for i in range(1, 11):
                for a, l, _, control in cases:
                    if not control:
                        send(a, "toggle")
                        wait_for(a, l, "Panel visible=true", i)
                time.sleep(0.6)
                if i == 1:
                    phase("open")
                for a, l, _, control in cases:
                    if not control:
                        assert panel(probe, a)
                        send(a, "hide")
                        wait_for(a, l, "Closed", i)
                time.sleep(0.4)
                assert all(panel(probe, a) is None for a, _, _, _ in cases)
            phase("cycled")
