"""Local Darwin AB measurements of an extracted PulseBar 0.1.2 trial, no source build."""

import argparse
import hashlib
import json
import math
from pathlib import Path
import plistlib
import statistics as stat
import subprocess as sp
import tempfile
import time

from measure import process, wait_for, send
from window_check import compile_probe


def extract(root, arch, version_id="0.1.2"):
    directory = Path("dist/local-trial") / version_id
    archive = directory / f"PulseBar-{version_id}-macOS-{arch}.zip"
    expected = {
        name: digest
        for digest, name in (
            line.split() for line in (directory / "SHA256SUMS").read_text().splitlines()
        )
    }
    sha = hashlib.sha256(archive.read_bytes()).hexdigest()
    if expected[archive.name] != sha:
        raise ValueError("Unexpected archive digest")
    sp.run(["ditto", "-x", "-k", archive, root], check=True)
    app = root / archive.stem / "PulseBar.app"
    binary = app / "Contents/MacOS/pulsebar-desktop"
    version = plistlib.loads((app / "Contents/Info.plist").read_bytes())[
        "CFBundleShortVersionString"
    ]
    if (
        version != version_id
        or sp.check_output(["lipo", "-archs", binary], text=True).strip() != arch
    ):
        raise ValueError("Unexpected architecture or version")
    sp.run(["codesign", "--verify", "--deep", "--strict", app], check=True)
    return binary, (app.parent / "config.toml").read_text(), sha


def panel(probe, app):
    result = sp.run([probe, str(app.pid)], capture_output=True, text=True)
    if app.poll() is not None:
        raise RuntimeError("Process exited")
    if result.returncode == 1 and not result.stderr:
        return None
    if result.returncode == 0 and result.stdout.strip().isdecimal():
        return result.stdout.strip()
    raise RuntimeError("Window enumeration failed")


def counters(app):
    rss, cpu = sp.check_output(
        ["ps", "-p", str(app.pid), "-o", "rss=,time="], text=True
    ).split()
    minutes, seconds = cpu.split(":")
    return int(rss) / 1024, int(minutes) * 60 + float(seconds)


def report(file, **values):
    print(json.dumps(values), file=file, flush=True)
    print(
        {k: v for k, v in values.items() if k not in ("samples", "phys_MiB")},
        flush=True,
    )


def sample(file, probe, app, log, stage, expected, run, *, physical=False):
    if physical:
        from memory_footprint import footprint
    ledger = []
    time.sleep(5)
    offset = len(log.read_text())
    start = time.monotonic()
    rows = []
    for tick in range(61):
        time.sleep(max(0, start + tick - time.monotonic()))
        rss, cpu = counters(app)
        elapsed = time.monotonic() - start
        win = panel(probe, app)
        if win != expected:
            raise RuntimeError(f"{stage} changed panel state at tick {tick}")
        if physical:
            ledger.append(footprint(app))
        rows.append([round(elapsed, 4), rss, cpu, int(win is not None)])
    tail = log.read_text()[offset:]
    if (
        "Closed" in tail
        or "Panel visible" in tail
        or (
            stage != "native"
            and ("Snapshot open=" + str(expected is None).lower()) in tail
        )
    ):
        raise RuntimeError(f"{stage} transient window change")
    draws = tail.count("Canvas draw")
    snapshots = tail.count("Snapshot open=")
    if bool(expected) != bool(draws) or (stage != "native" and not snapshots):
        raise RuntimeError(f"{stage} draw/collector mismatch")
    duration = rows[-1][0] - rows[0][0]
    if duration < 60:
        time.sleep(0.02)
        rss, cpu = counters(app)
        if panel(probe, app) != expected:
            raise RuntimeError("Panel changed at final check")
        if physical:
            ledger[-1] = footprint(app)
        rows[-1] = [
            round(time.monotonic() - start, 4),
            rss,
            cpu,
            int(expected is not None),
        ]
        duration = rows[-1][0] - rows[0][0]
    values = [v[1] for v in rows]
    report(
        file,
        run=run,
        stage=stage,
        seconds=round(duration, 3),
        median=stat.median(values),
        p95=sorted(values)[math.ceil(0.95 * len(values)) - 1],
        peak=max(values),
        first15=stat.median(values[:15]),
        last15=stat.median(values[-15:]),
        cpu=round((rows[-1][2] - rows[0][2]) * 100 / duration, 4),
        redraw=tail.count("Redraw"),
        snapshots=snapshots,
        blur=tail.count("Blur"),
        samples=rows,
        **(
            dict(
                phys_MiB=ledger,
                submitted=tail.count("Surface bytes="),
                fallback=tail.count("Surface fallback"),
            )
            if physical
            else {}
        ),
    )


def run_case(file, probe, binary, config, run, native):
    flags = ["--tray-only"] if native else ["--pin"]
    with process(flags, config, binary) as (app, log, start):
        wait_for(app, log, "Tray created", timeout=25)
        report(
            file,
            run=run,
            stage="native-created" if native else "created",
            spawn_ms=round((time.monotonic() - start) * 1000, 2),
        )
        sample(file, probe, app, log, "native" if native else "hidden", None, run)
        if native:
            return
        for n in range(1, 11):
            request = time.monotonic()
            send(app, "toggle")
            wait_for(app, log, "Panel visible=true", n, timeout=15)
            latency = round(1000 * (time.monotonic() - request), 3)
            time.sleep(0.6)
            win = panel(probe, app)
            if win is None:
                raise RuntimeError("Panel did not open")
            if n == 1:
                sample(file, probe, app, log, "open", win, run)
            send(app, "hide")
            wait_for(app, log, "Closed", n)
            time.sleep(0.4)
            if panel(probe, app) is not None:
                raise RuntimeError("Panel remained visible")
            report(
                file,
                run=run,
                stage="close",
                cycle=n,
                visible_ms=latency,
                rss=counters(app)[0],
            )
        sample(file, probe, app, log, "cycled", None, run)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--arch", choices=["arm64", "x86_64"], default="arm64")
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp, args.out.open("x") as file:
        root = Path(tmp)
        binary, config, sha = extract(root, args.arch)
        probe = compile_probe(root)
        report(
            file,
            arch=args.arch,
            sha256=sha,
            unit="MiB",
            columns=["elapsed_s", "rss_MiB", "cpu_s", "visible"],
        )
        for run in range(1, args.rounds + 1):
            for native in (True, False):
                for attempt in range(3):
                    try:
                        report(
                            file,
                            run=run,
                            stage="begin",
                            native=native,
                            attempt=attempt + 1,
                        )
                        run_case(file, probe, binary, config, run, native)
                        break
                    except RuntimeError as error:
                        report(
                            file,
                            run=run,
                            stage="invalid",
                            native=native,
                            reason=str(error),
                        )
                        if attempt == 2:
                            raise
