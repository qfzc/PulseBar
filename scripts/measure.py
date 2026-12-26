"""Isolated Darwin process samples, including AppKit-only and font controls."""
import argparse
import os
from pathlib import Path
import statistics
import subprocess as sp
import tempfile
import time
from contextlib import contextmanager

parser = argparse.ArgumentParser()
parser.add_argument("--binary", default="target/release/pulsebar-desktop")
parser.add_argument("--seconds", type=int, default=60)
parser.add_argument("cases", nargs="*", default=["hidden", "open", "cycled"])



@contextmanager
def process(flags=(), config="", binary=None):
    with tempfile.TemporaryDirectory() as home:
        log = Path(home, "events")
        if config is not None:
            Path(home, "config.toml").write_text(config)
        with log.open("w") as stream:
            start = time.monotonic()
            app = sp.Popen([binary or args.binary, "--diagnostics", "--probe", *flags],
                           env=dict(os.environ, PULSEBAR_HOME=home),
                           stdin=sp.PIPE, stderr=stream, text=True)
            try:
                yield app, log, start
            finally:
                app.terminate()
                app.wait(timeout=5)


def wait_for(app, log, marker, count=1, timeout=10):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline and app.poll() is None:
        if log.read_text().count(marker) >= count:
            return
        time.sleep(.005)
    raise RuntimeError((marker, log.read_text()[-400:]))


def send(app, command):
    print(command, file=app.stdin, flush=True)


def sample(app, log, case):
    time.sleep(5)
    offset = len(log.read_text())
    rss, cpu = [], []
    start = time.monotonic()
    for i in range(args.seconds + 1):
        time.sleep(max(0, start + i - time.monotonic()))
        memory, elapsed = sp.check_output(
            ["ps", "-p", str(app.pid), "-o", "rss=,time="], text=True).split()
        minutes, seconds = elapsed.split(":")
        rss.append(int(memory))
        cpu.append(int(minutes) * 60 + float(seconds))
    duration = time.monotonic() - start
    events = log.read_text()[offset:]
    opened = case in ("open", "blank", "text")
    assert "Closed" not in events and "Panel visible" not in events
    if case in ("hidden", "open", "cycled", "icon"):
        assert f"Snapshot open={str(opened).lower()}" in events
        assert f"Snapshot open={str(not opened).lower()}" not in events
        assert ("Canvas draw" in events) == opened
    print(case, "seconds", round(duration, 2), "RSS KiB min median max",
          min(rss), statistics.median(rss), max(rss),
          "CPU seconds",round(cpu[-1]-cpu[0],3),"CPU %", round(100 * (cpu[-1] - cpu[0]) / duration, 3),
          "redraw", events.count("Redraw"), "snapshots", events.count("Snapshot"),
          "draw", events.count("Canvas draw"), flush=True)


if __name__ == "__main__":
    args = parser.parse_args()
    for case in args.cases:
        if case == "cold":
            timings = []
            for _ in range(10):
                with process() as (app, log, start):
                    wait_for(app, log, "Tray created")
                    timings.append(round(1000 * (time.monotonic() - start), 1))
            print("process spawn to tray marker ms", timings, "median", statistics.median(timings), flush=True)
            continue
        flags = ["--pin"]
        config = ""
        if case in ("tray-only", "blank", "text"):
            flags.append("--" + case)
        if case in ("empty", "blank", "text"):
            config = 'disabled=["sys-core","gpu-local"]'
        if case=="sys":
            config='disabled=["gpu-local"]'
        if case=="gpu":
            config='disabled=["sys-core"]'
        if case=="sys-icon":
            config='tray=[]\ndisabled=["gpu-local"]'
        if case == "icon":
            config = "tray=[]"
        with process(flags, config) as (app, log, _):
            wait_for(app, log, "Tray created")
            if case in ("open", "blank", "text", "cycled"):
                for n in range(1, 11 if case == "cycled" else 2):
                    send(app, "toggle")
                    wait_for(app, log, "Panel visible=true", n)
                    time.sleep(.6)
                    if case == "cycled":
                        send(app, "toggle")
                        wait_for(app, log, "Closed", n)
                        time.sleep(.3)
            sample(app, log, case)
