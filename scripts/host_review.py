"""Inspect only the trial's status item, never the full desktop."""

from pathlib import Path
import re, tomllib, subprocess as sp, tempfile, time
from memory_trial import extract, process, send, wait_for, compile_probe
from window_check import capture

out = Path("dist/local-trial/0.2.10/evidence")


def cmd(line):
    send(app, line)
    time.sleep(0.34)


def shot(name):
    count = log.read_text().count("Tray rect ")
    cmd("size")
    wait_for(app, log, "Tray rect ", count + 1)
    rect = re.findall(r"Tray rect ([0-9,]+)", log.read_text())[-1]
    x, y, w, h = map(int, rect.split(","))
    assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
    sp.run(["screencapture", "-x", "-R" + rect, out / (name + ".png")], check=True)
    print(name, w, h, flush=True)


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    probe = compile_probe(root)
    frame = root / "frame"
    sp.run(["swiftc", "scripts/verify_frame.swift", "-o", frame], check=True)

    def verify():
        sp.run([frame, str(app.pid)], check=True)

    b, c, _ = extract(root, "arm64", "0.2.10")
    with process(["--pin", "--show"], c, b) as (app, log, _):
        wait_for(app, log, "Glass true")
        cmd("pin gpu-local")
        cmd("graphs")
        time.sleep(4)
        verify()
        cmd("click 130 232")
        verify()
        cmd("click 27 29")
        cmd("settings")
        verify()
        for style in ["light", "dark"]:
            cmd("app-" + style)
            for x, mode in [(79, "system"), (172, "light"), (263, "dark")]:
                cmd(f"click {x} 104")
                cmd("hover 154 26")
                cfg = tomllib.loads((log.parent / "config.toml").read_text())
                assert (
                    cfg["appearance"].get("light")
                    == {"system": None, "light": True, "dark": False}[mode]
                )
                name = "host-" + style + "-" + mode
                shot(name)
                cmd("highlight")
                assert "Highlighted true" in log.read_text()
                shot(name + "-pressed")
                cmd("unhighlight")
                assert "Highlighted false" in log.read_text()
        cmd("displays")
        verify()
        capture(probe, app, out / "after-displays.png")
        assert "Button local appearance applied" not in log.read_text()
