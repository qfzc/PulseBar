"""Serial release measurements with window and presentation checks on Darwin."""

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
from memory_startup import ready
from pathlib import Path
import tempfile, sys, time


def trial(f, version):
    b, c, sha = extract(root, "arm64", version)
    report(f, version=version, sha256=sha)
    with process(["--pin"], c, b) as (a, l, _):
        wait_for(a, l, "Tray created", timeout=25)

        def phase(name, visible):
            w = panel(probe, a)
            if bool(w) != visible:
                raise RuntimeError("window visibility")
            sample(f, probe, a, l, name, w, n, physical=True)

        phase("hidden", False)
        for i in range(1, 12):
            start = time.monotonic()
            send(a, "toggle")
            wait_for(a, l, "Panel visible=true", i)
            report(f, cycle=i, visible_ms=round((time.monotonic() - start) * 1000, 3))
            time.sleep(0.6)
            if not panel(probe, a):
                raise RuntimeError("not visible")
            if i == 1:
                phase("open", True)
            if i == 11:
                phase("reopened", True)
            send(a, "hide")
            wait_for(a, l, "Closed", i)
            time.sleep(0.4)
            if panel(probe, a):
                raise RuntimeError("unexpected window")
            if i == 10:
                phase("cycled", False)
        if "Surface fallback" in l.read_text():
            raise ValueError("unexpected fallback")


out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
with tempfile.TemporaryDirectory() as t:
    root = Path(t)
    probe = compile_probe(root)
    versions = ["0.1.5", "0.1.6"]
    for n in range(1, 4):
        for v in versions:
            if any(
                "reopened" in p.read_text() and "invalid" not in p.read_text()
                for p in out.glob(f"{n}-{v}-*.jsonl")
            ):
                continue
            for attempt in range(1, 4):
                path = out / f"{n}-{v}-{attempt}.jsonl"
                if path.exists():
                    continue
                with path.open("x") as f:
                    try:
                        trial(f, v)
                        break
                    except RuntimeError as exc:
                        report(f, invalid=str(exc)[:64])
                        if attempt == 3:
                            raise
            if "first" in sys.argv:
                sys.exit()
    with (out / "startup.jsonl").open("x") as f:
        for i in range(10):
            for v in versions:
                b, c, _ = extract(root, "arm64", v)
                report(f, version=v, **ready(b, c, probe, i + 1))
