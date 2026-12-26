"""Separate spot checks of Darwin ledger footprint. Never used as an RSS substitute."""

import argparse
import ctypes as ct
import json
import sys
import tempfile
import time
from pathlib import Path

from measure import process, send, wait_for
from memory_trial import extract, panel, counters
from window_check import compile_probe


class Rusage(ct.Structure):
    # Darwin SDK sys/resource.h, struct rusage_info_v0.
    _fields_ = [("uuid", ct.c_uint8 * 16)] + [
        (field, ct.c_uint64)
        for field in (
            "user_time",
            "system_time",
            "pkg_idle_wkups",
            "interrupt_wkups",
            "pageins",
            "wired_size",
            "resident_size",
            "phys_footprint",
            "proc_start_abstime",
            "proc_exit_abstime",
        )
    ]


def footprint(app):
    usage = ct.CDLL("/usr/lib/libproc.dylib", use_errno=True).proc_pid_rusage
    usage.argtypes = [ct.c_int, ct.c_int, ct.POINTER(Rusage)]
    data = Rusage()
    if usage(app.pid, 0, ct.byref(data)):
        raise OSError(ct.get_errno(), "proc_pid_rusage")
    return data.phys_footprint / 1048576


def inspect(app, probe, case):
    time.sleep(5)
    if (panel(probe, app) is not None) != (case == "open"):
        raise RuntimeError("Unexpected visibility")
    return {
        "stage": case,
        "rss_MiB": counters(app)[0],
        "footprint_MiB": footprint(app),
    }


if __name__ == "__main__":
    if sys.platform != "darwin":
        raise SystemExit("Requires macOS")
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp, args.out.open("x") as log:
        binary, config, _ = extract(Path(tmp), "arm64")
        probe = compile_probe(Path(tmp))
        with process(["--tray-only"], config, binary) as (app, events, _):
            wait_for(app, events, "Tray created", timeout=25)
            print(json.dumps(inspect(app, probe, "native")), file=log, flush=True)
        with process(["--pin"], config, binary) as (app, events, _):
            wait_for(app, events, "Tray created", timeout=25)
            print(json.dumps(inspect(app, probe, "hidden")), file=log, flush=True)
            for n in range(1, 11):
                send(app, "toggle")
                wait_for(app, events, "Panel visible=true", n)
                time.sleep(0.6)
                if not panel(probe, app):
                    raise RuntimeError("Missing panel")
                if n == 1:
                    print(json.dumps(inspect(app, probe, "open")), file=log, flush=True)
                send(app, "hide")
                wait_for(app, events, "Closed", n)
                time.sleep(0.4)
                if panel(probe, app):
                    raise RuntimeError("Close failed")
            print(json.dumps(inspect(app, probe, "cycled")), file=log, flush=True)
