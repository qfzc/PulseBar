"""macOS isolated real collectors with optional deterministic display replay."""

import ctypes as ct
from contextlib import ExitStack
import json, sys, time, tempfile, statistics, subprocess
from pathlib import Path
from memory_trial import (
    compile_probe,
    extract,
    process,
    wait_for,
    panel,
    counters,
    send,
)
from memory_footprint import Rusage
from frame_regions import regions

lib = ct.CDLL("/usr/lib/libproc.dylib", use_errno=True)
base = (ct.c_uint32 * 2)()
assert ct.CDLL(None).mach_timebase_info(base) == 0


def stats(app):
    u = Rusage()
    info = (ct.c_int32 * 24)()
    assert lib.proc_pid_rusage(app.pid, 0, ct.byref(u)) == 0
    assert lib.proc_pidinfo(app.pid, 4, 0, info, 96) == 96
    return [
        round((u.user_time + u.system_time) * base[0] / base[1] / 1e6, 4),
        u.interrupt_wkups,
        u.pkg_idle_wkups,
        info[20],
        info[21],
        info[17],
        u.phys_footprint / 1048576,
    ]


def replay(a, mode, tick):
    for key, name, interval in [("sys-core", "CPU", 2), ("gpu-local", "GPU", 3)]:
        if tick % interval:
            continue
        index = tick // interval
        seq = [9, 25, 41, 41, 100, 7, 19, 8, 50, 70, 20]
        points = [
            42 if mode == "static" else seq[(i + interval) % len(seq)]
            for i in range(max(0, index - 59), index + 1)
        ]
        value = f"{points[-1]}%"
        card = (
            dict(type="Sparkline", points=points, label=name, current_text=value)
            if name == "CPU"
            else dict(type="MetricValue", value=value, unit="", label=name)
        )
        send(
            a,
            "frame "
            + json.dumps(
                dict(id=key, name=name, summary=name + " " + value, cards=[card])
            ),
        )


def run(group, trial):
    with ExitStack() as stack:
        cases = []
        for version, mode in group:
            b, c, sha = builds[version]
            if mode != "live":
                c = (
                    "tray="
                    + {"dual": '["sys-core","gpu-local"]', "icon": "[]"}.get(
                        mode, '["sys-core"]'
                    )
                    + "\ntray_graphs="
                    + str(mode == "dual").lower()
                )
            for touched in ([True, False] if trial % 2 else [False, True]):
                a, l, _ = stack.enter_context(
                    process(
                        ["--timing", "--pin"]
                        + ([] if mode == "live" else ["--layout-replay"]),
                        c,
                        b,
                    )
                )
                cases.append(
                    (
                        a,
                        l,
                        dict(
                            version=version,
                            sha=sha,
                            mode=mode,
                            trial=trial,
                            touched=touched,
                        ),
                    )
                )
        for a, l, m in cases:
            wait_for(a, l, "Tray created", timeout=25)
            if m["mode"] != "live":
                replay(a, m["mode"], 0)
        for phase in ("initial", "after"):
            if phase == "after":
                lat = {}
                for i in range(1, 11):
                    for a, l, m in cases:
                        if m["touched"]:
                            start = time.monotonic()
                            send(a, "toggle")
                            wait_for(a, l, "Panel visible=true", i)
                            lat.setdefault(a.pid, []).append(
                                round((time.monotonic() - start) * 1000, 2)
                            )
                    time.sleep(0.5)
                    for a, l, m in cases:
                        if m["touched"]:
                            assert panel(probe, a)
                            send(a, "hide")
                            wait_for(a, l, "Closed", i)
                    time.sleep(0.35)
                    assert not any(panel(probe, a) for a, l, m in cases)
            time.sleep(5)
            data = {}
            logs = {}
            for a, l, m in cases:
                data[a.pid] = [len(l.read_text()), [], counters(a)[1]]
            start = time.monotonic()
            for tick in range(61):
                time.sleep(
                    max(
                        0, start + tick + (0.25 if tick == 60 else 0) - time.monotonic()
                    )
                )
                for a, l, m in cases:
                    if tick == 0:
                        data[a.pid][0] = len(l.read_text())
                    s = stats(a)
                    if tick == 60:
                        logs[a.pid] = l.read_text()
                    data[a.pid][1].append(
                        [round(time.monotonic() - start, 5), counters(a)[0], *s]
                    )
                    if tick < 60 and m["mode"] != "live":
                        replay(a, m["mode"], tick + (60 if phase == "after" else 0))
                for a, l, m in cases:
                    assert not panel(probe, a)
            end_cpu = {a.pid: counters(a)[1] for a, l, m in cases}
            for a, l, m in cases:
                offset, rows, ps = data[a.pid]
                text = logs[a.pid]
                tail = text[offset:]
                assert not any(
                    k in tail
                    for k in [
                        "Panel visible",
                        "Redraw",
                        "Closed",
                        "Surface bytes=",
                        "Canvas draw",
                        "Snapshot open=true",
                    ]
                )
                duration = rows[-1][0] - rows[0][0]
                assert duration >= 60
                diff = [round(y - x, 4) for x, y in zip(rows[0], rows[-1])]
                totals = {
                    k: text.count("Timing " + k + " ")
                    for k in ["subscribe", "configured", "menu"]
                }
                record = dict(
                    **m,
                    phase=phase,
                    cpu=round(diff[2] / duration / 10, 4),
                    cpu_ms=diff[2],
                    ps_ms=round(1000 * (end_cpu[a.pid] - ps)),
                    interrupt=diff[3],
                    idle=diff[4],
                    switches=diff[5],
                    messages=diff[7],
                    rss=statistics.median(r[1] for r in rows),
                    phys=statistics.median(r[8] for r in rows),
                    writes=tail.count("Timing write "),
                    flush=(
                        tail.count("Timing flush ") if m["version"] == "0.1.7" else None
                    ),
                    updates=tail.count("Snapshot open=false"),
                    redraw=tail.count("Redraw"),
                    submit=tail.count("Surface bytes="),
                    **totals,
                )
                print(record, flush=True)
                if phase == "after":
                    record["latency_ms"] = lat.get(a.pid, [])
                    record["vmmap"] = regions(a)
                    ledger = subprocess.check_output(
                        ["footprint", "-p", str(a.pid), "-f", "bytes"], text=True
                    )
                    record["surface_rows"] = [
                        row.strip()
                        for row in ledger.splitlines()
                        if "IOSurface" in row and "/" not in row
                    ]
                print(json.dumps(dict(**record, samples=rows)), file=out, flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, Path(sys.argv[1]).open("x") as out:
        root = Path(tmp)
        probe = compile_probe(root)
        versions = sys.argv[3:]
        builds = {v: extract(root, "arm64", v) for v in versions}
        if sys.argv[2] == "replay":
            for v in versions:
                for modes in [("icon", "static"), ("single", "dual")]:
                    run([(v, m) for m in modes], 1)
        else:
            for n in range(1, int(sys.argv[2]) + 1):
                run([(v, "live") for v in versions[:: 1 if n % 2 else -1]], n)
