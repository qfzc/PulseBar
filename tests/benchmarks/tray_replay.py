"""Compare native title work at fixed input cadence on macOS."""
import argparse
from pathlib import Path
import sys
import statistics
import subprocess
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from measure import process, send, wait_for

parser = argparse.ArgumentParser()
parser.add_argument("--binary", default="target/release/pulsebar-desktop")
parser.add_argument("--ticks", type=int, default=30)
parser.add_argument("--cases", nargs="+", choices=["icon","static","single","double"],default=["icon","static","single","double"])
args = parser.parse_args()


def read(app):
    rss, elapsed = subprocess.check_output(
        ["ps", "-p", str(app.pid), "-o", "rss=,time="], text=True).split()
    minutes, seconds = elapsed.split(":")
    return int(rss), int(minutes) * 60 + float(seconds)


def run(case):
    tray = {"icon": [], "static": ["a"], "single": ["a"], "double": ["a", "b"]}[case]
    config = "tray = " + str(tray)
    with process(["--timing", "--replay"], config, args.binary) as (app, log, _):
        wait_for(app, log, "Timing loaded")
        send(app, "sample a 42")
        send(app, "sample b 17")
        time.sleep(5)
        send(app, "size")
        wait_for(app, log, "Width ")
        offset = len(log.read_text())
        start = time.monotonic()
        rss, cpu = read(app)
        samples = [rss]
        for i in range(args.ticks):
            x = 42 if case == "static" else [9, 25, 41, 41, 100, 7][i % 6]
            send(app, f"sample a {x}")
            send(app, f"sample b {10 + i % 80}")
            time.sleep(.25)
            send(app, "size")
            time.sleep(max(0, start+2*i+1-time.monotonic()))
            samples.append(read(app)[0])
            time.sleep(max(0, start+2*i+2-time.monotonic()))
            memory, end = read(app)
            samples.append(memory)
        duration = time.monotonic() - start
        data = log.read_text()
        widths = [int(v.split()[1]) for v in data.splitlines() if v.startswith("Width ")]
        events = data[offset:]
        assert len(widths) == args.ticks+1 and "Panel visible" not in data, (case, len(widths),data.count("Panel visible"))
        print(case, "CPU seconds", round(end-cpu, 3), "CPU %", round(100*(end-cpu)/duration, 3),
              "KiB", statistics.median(samples), "writes", events.count("Timing write"),
              "width changes", sum(a != b for a, b in zip(widths, widths[1:])),
              "widths", sorted(set(widths)), "menus", data.count("Timing menu"),
              "real samples", events.count("Snapshot open=false")-2*args.ticks, flush=True)


for case in args.cases:
    run(case)
