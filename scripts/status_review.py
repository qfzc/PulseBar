"""Check isolated release status items and app windows, never the full screen."""

from pathlib import Path
import tempfile, tomllib, time, re, sys, subprocess as sp
from memory_trial import extract, process, send, wait_for, compile_probe
from window_check import capture

out = Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)


def grab(name):
    capture(probe, a, out / f"{name}.png")


def tray(name, i):
    send(a, "size")
    wait_for(a, l, "Tray rect ", i)
    rect = re.findall("Tray rect ([0-9,]+)", l.read_text())[-1]
    x, y, w, h = map(int, rect.split(","))
    assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
    sp.run(["screencapture", "-x", "-R" + rect, out / f"{name}.png"], check=True)


def cmd(s):
    send(a, s)
    time.sleep(0.5)
    return tomllib.loads((l.parent / "config.toml").read_text())


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    probe = compile_probe(root)
    if "dev" in sys.argv:
        b, c = (
            "target/release/pulsebar-desktop",
            Path("examples/config.toml").read_text(),
        )
    else:
        b, c, _ = extract(root, "arm64", "0.2.10")
    for style in ("light", "dark"):
        with process(
            [
                "--pin",
                "--timing",
                "--local-click",
                "--" + style + "-button",
            ],
            c,
            b,
        ) as (a, l, _):
            wait_for(a, l, "Glass true")
            time.sleep(6)
            cmd("app-" + style)
            grab("overview-" + style)
            tray("tray-" + style, 1)
            if style == "dark":
                cmd("click 251 120")
                grab("gpu-detail")
                cmd("click 26 30")
                grab("back")
                cmd("click 110 236")
                grab("memory")
                cmd("click 26 30")
                cmd("click 309 28")
                grab("settings")
                assert cmd("click 171 105")["appearance"]["light"]
                assert not cmd("click 296 105")["appearance"]["light"]
                assert cmd("click 297 137")["appearance"]["reduce_transparency"]
                wait_for(a, l, "Glass false")
                grab("solid")
                cmd("solid")
                wait_for(a, l, "Glass true", 2)
                cmd("show")
                assert cmd("pin gpu-local")["tray"] == ["sys-core", "gpu-local"]
                cmd("graphs")
                time.sleep(6)
                tray("dual", 2)
                cmd("graphs")
                cmd("pin sys-core")
                cmd("pin gpu-local")
                tray("icon", 3)
                cmd("pin sys-core")
                tray("restored", 4)
                cmd("toggle gpu-local")
                grab("cpu-only")
                cmd("toggle gpu-local")
                cmd("toggle sys-core")
                grab("gpu-only")
                cmd("toggle sys-core")
                time.sleep(2)
                grab("both")
                assert not cmd("size")["disabled"]
                cmd("status-click")
                wait_for(a, l, "Closed")
                cmd("status-click")
                wait_for(a, l, "Panel visible=true", 2)
                assert l.read_text().count("Local status hit true") == 2
                grab("tray-click-reopen")
            print(
                style,
                "native callback",
                l.read_text().count("Timing callback"),
                "appearance",
                [
                    line
                    for line in l.read_text().splitlines()
                    if line.startswith("Button local ")
                ][-1:],
                flush=True,
            )
    if "focus" in sys.argv:
        sp.run(["python3", "scripts/focus.py", b, out / "focus-reopen.png"], check=True)
