"""Run serial paired AB measurements against verified local ZIPs."""

from memory_trial import compile_probe, extract, report, run_case
from memory_startup import ready
from pathlib import Path
import tempfile
import sys

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
versions = ["0.1.3", "0.1.2"]
with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    probe = compile_probe(root)
    for n in range(1, 4):
        for v in versions:
            b, c, sha = extract(root, "arm64", v)
            for attempt in range(1, 5):
                with (out / f"{v}-{n}-{attempt}.jsonl").open("x") as f:
                    report(f, version=v, sha256=sha)
                    try:
                        run_case(f, probe, b, c, n, False)
                        break
                    except RuntimeError as exc:
                        report(f, invalid=str(exc))
                        if attempt == 4:
                            raise
    with (out / "startup.jsonl").open("x") as f:
        for n in range(10):
            for v in versions:
                b, c, _ = extract(root, "arm64", v)
                report(f, version=v, **ready(b, c, probe, n + 1))
