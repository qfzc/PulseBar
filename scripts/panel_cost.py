"""Measure idle, live, and moving-cursor events separately from release trials."""

from pathlib import Path
from memory_trial import process, extract, wait_for, send, report, compile_probe, panel
from memory_trial import counters
import tempfile, sys, time, statistics


def cpu_ms(app):
    # Use the same process CPU time source as the long windows (10 ms resolution).
    return 1000 * counters(app)[1]


def case(mode):
    with process(
        ["--show", "--pin", "--render-cost"],
        config if mode != "static" else 'disabled=["sys-core","gpu-local"]',
        binary,
    ) as (app, log, _):
        wait_for(app, log, "Glass true")
        time.sleep(4)
        window = panel(probe, app)
        assert window
        index = len(log.read_text())
        start = time.monotonic()
        cpu = cpu_ms(app)
        if mode == "hover":
            for i in range(80):
                time.sleep(max(0, start + i * 0.08 - time.monotonic()))
                send(app, f"hover {45+i} 155")
            time.sleep(0.5)
        else:
            time.sleep(12)
        cost = cpu_ms(app) - cpu
        elapsed = time.monotonic() - start
        tail = log.read_text()[index:]
        assert panel(probe, app) == window and "Surface fallback" not in tail
        frames = tail.count("Surface bytes=")
        times = [
            int(line.split()[1])
            for line in tail.splitlines()
            if line.startswith("Raster ")
        ]
        report(
            out,
            version=version,
            mode=mode,
            seconds=round(elapsed, 3),
            cpu_ms=round(cost, 2),
            push=tail.count("Snapshot open=true"),
            draw=tail.count("Redraw"),
            submits=frames,
            cpu_per_submit_ms=round(cost / frames, 2) if frames else None,
            raster_us=statistics.median(times) if times else None,
        )


with tempfile.TemporaryDirectory() as t, Path(sys.argv[1]).open("x") as out:
    root = Path(t)
    probe = compile_probe(root)
    for version in ["0.1.5", "0.1.6"]:
        binary, config, _ = extract(root, "arm64", version)
        for mode in ["static", "live", "hover"]:
            case(mode)
