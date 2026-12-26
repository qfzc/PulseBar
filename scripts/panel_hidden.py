"""Concurrent pair with a same-age unopened control per version. vmmap after timed section."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from memory_trial import (
    process,
    extract,
    panel,
    send,
    wait_for,
    report,
    sample,
    compile_probe,
)
from frame_regions import regions
from pathlib import Path
import tempfile, time, sys

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
with ExitStack() as stack, ThreadPoolExecutor(4) as pool:
    root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
    probe = compile_probe(root)
    cases = []
    for v in ["0.1.5", "0.1.6"]:
        b, c, sha = extract(root, "arm64", v)
        for cold in [False, True]:
            a, l, _ = stack.enter_context(process(["--pin"], c, b))
            f = stack.enter_context((out / f"{v}-{int(cold)}.jsonl").open("x"))
            report(f, version=v, control=cold, sha256=sha)
            cases.append((a, l, f, cold))
    for a, l, _, _ in cases:
        wait_for(a, l, "Tray created", timeout=25)
    time.sleep(5)
    for n in range(1, 11):
        for a, l, _, cold in cases:
            if cold:
                continue
            send(a, "toggle")
            wait_for(a, l, "Panel visible=true", n)
        time.sleep(0.6)
        for a, l, _, cold in cases:
            if cold:
                continue
            assert panel(probe, a)
            send(a, "hide")
            wait_for(a, l, "Closed", n)
        time.sleep(0.4)
        assert not any(panel(probe, a) for a, _, _, _ in cases)
    tasks = [
        pool.submit(
            sample,
            f,
            probe,
            a,
            l,
            "hidden" if cold else "cycled",
            None,
            1,
            physical=True,
        )
        for a, l, f, cold in cases
    ]
    for task in tasks:
        task.result()
    for a, l, f, cold in cases:
        report(f, vmmap=regions(a), fallback=l.read_text().count("Surface fallback"))
