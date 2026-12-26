"""AppKit switches with simulated readings. No credential access or notifications."""

from memory_trial import compile_probe, extract, process, send, wait_for
from pathlib import Path
from window_check import capture
import sys, tempfile, time, json, tomllib

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)


def command(line):
    send(a, line)
    time.sleep(0.37)


def data(v):
    for source, label in [("sys-core", "Memory"), ("gpu-local", "GPU 0 VRAM")]:
        cards = (
            []
            if v is None
            else [
                dict(
                    type="ProgressBar",
                    label=label,
                    used=v,
                    total=100,
                    unit="GiB",
                    reset_hint=None,
                )
            ]
        )
        if v is not None and source == "sys-core":
            cards.append(
                dict(
                    type="Sparkline", label="CPU", points=[v], current_text=str(v) + "%"
                )
            )
        if source == "gpu-local":
            cards.append(
                dict(
                    type="ProgressBar",
                    label="Unified memory",
                    used=99,
                    total=100,
                    unit="GiB",
                    reset_hint=None,
                )
            )
        command(
            "frame "
            + json.dumps(dict(id=source, name=source, summary="Test", cards=cards))
        )


def read():
    return tomllib.loads((log.parent / "config.toml").read_text())


with tempfile.TemporaryDirectory() as tmp:
    probe = compile_probe(Path(tmp))
    b = extract(Path(tmp), "arm64", "0.2.10")[0]
    with process(
        ["--show", "--pin", "--temporary-credentials", "--layout-replay"], None, b
    ) as (a, log, _):
        wait_for(a, log, "Glass true")
        data(15)
        command("settings")
        for y, key in [(298, "cpu_alert"), (333, "memory_alert"), (369, "vram_alert")]:
            command("click 292 " + str(y))
            assert read()[key] == 90
            command("click 191 " + str(y))
            assert read()[key] == 89
            command("click 254 " + str(y))
            assert read()[key] == 90
        capture(probe, a, out / "thresholds-replay.png")
        for v, n in [(15, 0), (90, 3), (None, 3), (99, 3), (60, 3), (91, 6)]:
            data(v)
            assert log.read_text().count("Simulated threshold notification") == n
        print(
            "CPU, system memory and dedicated VRAM switches, crossings, unknown, recovery and shared memory exclusion passed"
        )
