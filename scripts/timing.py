"""Live local AppKit click and Iced interaction timing. No global input injection."""
import argparse
import statistics
import time
from measure import process, wait_for, send

parser = argparse.ArgumentParser()
parser.add_argument("--binary", default="target/release/pulsebar-desktop")
parser.add_argument("--runs", type=int, default=10)
args = parser.parse_args()


def times(log):
    values = {}
    for line in log.read_text().splitlines():
        if line.startswith("Timing "):
            _, stage, micros = line.split()
            values.setdefault(stage, []).append(int(micros) / 1000)
    return values


def describe(name, samples):
    if not samples:
        raise AssertionError(name)
    samples.sort()
    values = [min(samples), statistics.median(samples),
              samples[int(.95 * (len(samples) - 1))], max(samples)]
    print(name, len(samples), "min/median/p95/max ms", *[round(v, 2) for v in values], flush=True)


runs = []
phases = {}
for _ in range(args.runs):
    with process(["--timing", "--local-click", "--pin"], binary=args.binary) as (app, log, start):
        wait_for(app, log, "Timing callback")
        observed = (time.monotonic() - start) * 1000
        wait_for(app, log, "Timing geometry")
        wait_for(app, log, "Panel visible=true")
        data = times(log)
        callback = data["callback"][0]
        assert callback >= data["hit"][0] and len(data["toggle"]) == 1
        for begin,end in [("main","handlers"),("handlers","configured"),("configured","loaded"),("loaded","activated"),("activated","created"),("created","hit"),("hit","callback"),("callback","toggle")]:
            phases.setdefault(begin+"-"+end,[]).append(data[end][0]-data[begin][0])
        runs.append((observed, data["window"][0] - callback, data["redraw"][0] - callback,
                     data["geometry"][0] - callback))
for phase, intervals in phases.items():
    describe(phase, intervals)
for label, values in zip(["spawn-callback", "callback-window", "callback-redraw",
                          "callback-CPU-geometry"], zip(*runs)):
    describe(label, list(values))

with process(["--pin", "--timing", "--local-click"], binary=args.binary) as (app, log, start):
    wait_for(app, log, "Timing geometry")
    time.sleep(1)
    start = time.monotonic()
    for index in range(240):
        time.sleep(max(0, start + index / 120 - time.monotonic()))
        send(app, f"scroll {abs(index % 120 - 60) / 60}")
    wait_for(app, log, "Timing scroll", 240)
    time.sleep(.5)
    data = times(log)
    first, last = data["scroll"][0], data["scroll"][-1]
    for label in ("scroll", "geometry", "redraw"):
        values = [t for t in data[label] if first <= t <= last]
        describe(label + " intervals", [b-a for a, b in zip(values, values[1:])])
    # Snapshot updates remain enabled. Attribute redraws to their source separately.
    offset = len(log.read_text())
    time.sleep(10)
    tail = log.read_text()[offset:]
    print("stationary 10s", tail.count("Snapshot open=true"), "snapshots",
          tail.count("Timing redraw"), "redraws", tail.count("Timing geometry"), "geometry builds")
