"""Local event and native visibility tests on the verified 0.1.5 ZIPs."""

from memory_trial import compile_probe, extract, panel, process, report, send, wait_for
from pathlib import Path
import subprocess as sp
import tempfile, time
from window_check import capture
from memory_startup import ready
from memory_footprint import footprint
import os, tomllib

out = Path("dist/local-trial/0.1.5/evidence")
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    probe = compile_probe(root)
    for arch in ("x86_64", "arm64"):
        b, c, _ = extract(root, arch, "0.1.5")
        (root / "config.toml").write_text(c)
        a = sp.Popen(
            [b, "--show"], env=dict(os.environ, PULSEBAR_HOME=tmp), stderr=sp.DEVNULL
        )
        try:
            capture(probe, a, out / (arch + "-try.png"))
        finally:
            a.terminate()
            a.wait()
    with process(["--pin", "--show", "--fallback"], c, b) as (a, l, _):
        wait_for(a, l, "Surface fallback")
        capture(probe, a, out / "fallback.png")
    with process(["--pin", "--show"], c, b) as (a, l, _):
        wait_for(a, l, "Glass true")

        def run(cmd):
            send(a, cmd)
            time.sleep(0.65)
            return tomllib.loads((l.parent / "config.toml").read_text())

        run("click 310 28")
        run("scroll 1")
        capture(probe, a, out / "pin-before.png")
        print("pin click", run("click 301 151")["tray"])
        print("raise click", run("click 246 340").get("panel_order"))
        print("hide click", run("click 296 407").get("panel_hidden"))
        run("scroll 0.5")
        run("hover 110 178")
        capture(probe, a, out / "preview.png")
        run("scroll 0")
        print("switch click", run("click 297 334").get("disabled"))
        print("switch restore", run("click 297 334").get("disabled"))
        run("show")
        run("hide")
        wait_for(a, l, "Closed")
        for n in range(2, 42):
            send(a, "toggle")
            wait_for(a, l, "Panel visible=true", n)
            assert panel(probe, a)
            send(a, "hide")
            wait_for(a, l, "Closed", n)
            until = time.monotonic() + 1
            while panel(probe, a):
                if time.monotonic() > until:
                    raise AssertionError("still visible")
                time.sleep(0.015)
            if n in [2, 11, 21, 41]:
                print("after", n - 1, "physical", footprint(a))
        print("fallbacks", l.read_text().count("Surface fallback"))
    with (out.parent / "startup-ui.jsonl").open("w") as f:
        for n in range(10):
            report(f, **ready(b, c, probe, n + 1))
