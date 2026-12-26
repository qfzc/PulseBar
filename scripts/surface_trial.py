"""Serial launch of verified builds. Each has an untouched same-age control."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
import sys, tempfile, time
from memory_startup import ready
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


def trial(pool, probe, out, n, version, build, attempt):
    b, c, sha = build
    with ExitStack() as stack:
        a, l, _ = stack.enter_context(process(["--pin"], c, b))
        ctrl, events, _ = stack.enter_context(process(["--pin"], c, b))
        f = stack.enter_context((out / f"{n}-{version}-{attempt}.jsonl").open("x"))
        g = stack.enter_context(
            (out / f"{n}-{version}-{attempt}-control.jsonl").open("x")
        )
        for file in [f, g]:
            report(file, version=version, sha256=sha, control=file == g)

        def phase(stage):
            window = panel(probe, a)
            if bool(window) != (stage == "open"):
                raise RuntimeError("visibility")
            task = pool.submit(
                sample, g, probe, ctrl, events, stage, None, n, physical=True
            )
            try:
                sample(f, probe, a, l, stage, window, n, physical=True)
            finally:
                task.result()

        for app, log in [(a, l), (ctrl, events)]:
            wait_for(app, log, "Tray created", timeout=25)
        phase("hidden")
        for i in range(1, 11):
            start = time.monotonic()
            send(a, "toggle")
            wait_for(a, l, "Panel visible=true", i)
            latency = round((time.monotonic() - start) * 1000, 3)
            time.sleep(0.6)
            if not panel(probe, a):
                raise RuntimeError("missing window")
            if i == 1:
                phase("open")
            send(a, "hide")
            wait_for(a, l, "Closed", i)
            time.sleep(0.4)
            if panel(probe, a) or panel(probe, ctrl):
                raise RuntimeError("unexpected window")
            report(f, cycle=i, visible_ms=latency)
        phase("cycled")
        log = l.read_text()
        report(
            f,
            total_surfaces=log.count("Surface bytes="),
            fallbacks=log.count("Surface fallback"),
        )
        if version == "0.1.4" and (
            "Surface fallback" in log or "Surface bytes=" not in log
        ):
            raise ValueError("Submission path failed")


out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory() as tmp, ThreadPoolExecutor(1) as pool:
    root = Path(tmp)
    probe = compile_probe(root)
    builds = {v: extract(root, "arm64", v) for v in ["0.1.2", "0.1.4"]}
    for n in range(1, 4):
        for v, build in builds.items():
            for attempt in range(1, 4):
                try:
                    trial(pool, probe, out, n, v, build, attempt)
                    break
                except RuntimeError as e:
                    print("Invalid trial", n, v, attempt, str(e)[:100], flush=True)
                    if attempt == 3:
                        raise
    with (out / "startup.jsonl").open("x") as f:
        for i in range(10):
            for v, (b, c, _) in builds.items():
                report(f, version=v, **ready(b, c, probe, i + 1))
