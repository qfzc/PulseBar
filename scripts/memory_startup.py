"""Readiness observations for the trial archive without forcing a pinned panel."""

import argparse
import json
import tempfile
import time
from pathlib import Path

from measure import process
from memory_trial import extract, panel
from window_check import compile_probe


def ready(binary, config, probe, run):
    with process(["--timing", "--local-click"], config, binary) as (app, log, start):
        seen = {}
        markers = {}
        while time.monotonic() - start < 15:
            text = log.read_text()
            elapsed = round(1000 * (time.monotonic() - start), 3)
            for line in text.split("\n")[:-1]:
                if line.startswith("Timing "):
                    _, stage, value = line.split()
                    markers.setdefault(stage, int(value) / 1000)
                    seen.setdefault(stage, elapsed)
            if "callback" in seen and "window" in seen:
                break
            if app.poll() is not None:
                break
            time.sleep(0.005)
        if "window" not in seen or "callback" not in seen:
            return {
                "run": run,
                "failure": "missing visibility or callback",
                "markers": markers,
            }
        active = panel(probe, app) is not None
        time.sleep(1.6)
        stable = panel(probe, app) is not None
        trace = [
            e for e in log.read_text().splitlines() if e in ("Blur", "Focus", "Closed")
        ]
        return {
            "run": run,
            "callback_ms": seen["callback"],
            "native_visible_ms": seen["window"],
            "created_ms": seen["created"],
            "callback_to_window_ms": round(markers["window"] - markers["callback"], 3),
            "injection_ms": round(markers["callback"] - markers["hit"], 3),
            "listed": active,
            "listed_after_1600ms": stable,
            "focus": trace,
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=10)
    parser.add_argument("--arch", choices=["arm64", "x86_64"], default="arm64")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp, args.out.open("x") as log:
        binary, config, sha = extract(Path(tmp), args.arch)
        probe = compile_probe(Path(tmp))
        for n in range(args.runs):
            result = ready(binary, config, probe, n + 1)
            print(
                json.dumps(dict(arch=args.arch, sha256=sha, **result)),
                file=log,
                flush=True,
            )
            print(result, flush=True)
