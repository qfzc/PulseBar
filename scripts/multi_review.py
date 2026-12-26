"""Native status item and multi-selection checks with visual_refresh fixtures."""

import re
import subprocess as sp
import time
from measure import send, wait_for


def capture(log, out, mode, cmd, label):
    time.sleep(0.4)
    cmd("size")
    rect = re.findall(r"Tray rect ([0-9,]+)", log.read_text())[-1]
    x, y, w, h = map(int, rect.split(","))
    assert x > 0 and y < 60 and 14 < w < 750 and 14 < h < 50
    print(label, rect, flush=True)
    sp.run(
        ["screencapture", "-x", "-R" + rect, out / f"{mode}-{label}.png"],
        check=True,
    )
    return w


def check(app, log, probe, out, mode, cmd, shot):
    def tray(label):
        capture(log, out, mode, cmd, label)

    def end(label):
        if mode != "limited":
            shot(label + "-end", "click " + ("315" if mode == "multi" else "282") + " 157")
            cmd("click 61 157")

    keys = [
        "sys-core",
        "gpu-local",
        "@memory",
        "@network",
        "codex-subscription",
        "claude-subscription",
        "@agy-a:Gemini Models · 5h",
        "@agy-a:Claude and GPT models · 7d",
        "@disk",
        "@week:codex-subscription",
        "@week:claude-subscription",
        "@agy-a:Gemini Models · 7d",
        "@agy-a:Claude and GPT models · 5h",
    ]
    tray("icon")
    for i, k in enumerate(keys):
        assert cmd("pin " + k)["tray"] == keys[: i + 1]
        if i in (0, 1, 2, 6, 12):
            tray("count-" + str(i + 1))
        if i == 6:
            cmd("settings")
            shot("seven", "hover 120 22")
            end("seven")
            cmd("show")
        if i == 2:
            cmd("settings")
            shot("three", "hover 120 19")
            if mode == "multi":
                assert cmd("click 309 208")["tray"] == [keys[1], keys[0], keys[2]]
                tray("reordered")
                shot("reorder", "hover 120 19")
                assert cmd("click 280 255")["tray"] == keys[:3]
                assert cmd("click 214 256")["tray"] == [keys[0], keys[2]]
                shot("middle-removed", "hover 120 19")
                # Simulate an external edit in this child configuration only.
                cfg = log.parent / "config.toml"
                cfg.write_text("tray=" + repr(keys[:3]) + "\n")
                time.sleep(0.6)
                shot("hot", "hover 120 19")
            cmd("show")
            cmd("detail codex-subscription")
            if mode == "multi":
                assert cmd("click 312 88")["tray"] == keys[:3] + [keys[4]]
                shot("detail-pin", "hover 120 22")
                assert cmd("click 312 88")["tray"] == keys[:3]
            cmd("show")
    cmd("settings")
    shot("selected", "hover 122 22")
    end("selected")
    cmd("graphs")
    tray("graphs")
    shot("preview", "hover 122 22")
    end("preview")
    shot("bottom", "scroll 1")
    cmd("show")
    cmd("status-click")
    wait_for(app, log, "Closed")
    cmd("status-click")
    wait_for(app, log, "Local status hit true", 2)
    shot("left", "hover 130 24")
    shot("all", "click " + ("196" if mode != "multi" else "228") + " 22")
    cmd("app-light")
    shot("day", "settings")
    end("day")
    saved = (log.parent / "config.toml").read_text()
    cmd("hide")
    wait_for(app, log, "Closed", 2)
    return keys, saved


def menu(app, log, probe, out):
    wait_for(app, log, "Tray created")
    time.sleep(1)
    # A transient popup can be dismissed between enumeration and capture.
    # Only retry against this child, never a global menu or screen region.
    for _ in range(3):
        send(app, "status-menu")
        time.sleep(0.3)
        win = sp.run([probe, str(app.pid), "--menu"], capture_output=True, text=True)
        wid = win.stdout.strip()
        if win.returncode == 0 and wid.isdecimal():
            result = sp.run(["screencapture", "-x", "-o", "-l", wid, out / "right-menu.png"])
            if result.returncode == 0:
                return
    raise AssertionError("Could not capture the trial child’s status menu")


def verify_preview(folder, mode, decoder):
    """Compare text pixels at both ends of a wide title in the replay fixture."""
    width = 352 if mode == "multi" else 320

    def masks(label):
        image = folder / f"{mode}-{label}.png"
        header, pixels = sp.check_output([decoder, image]).split(b"\n", 1)
        w, h = map(int, header.split())
        scale = w // width
        assert scale in (1, 2) and w == scale * width and h == scale * 480

        def ink(left, top, right, bottom):
            return {
                (x, y)
                for y in range(top * scale, bottom * scale)
                for x in range(left * scale, right * scale)
                if (pixels[(y * w + x) * 4 + 1] < 140) == label.startswith("day")
            }

        return (
            ink(28, 120, 52, 152),  # Pulse icon
            ink(58, 120, width - 34, 136),
            ink(58, 136, width - 34, 152),
            ink(24, 174, 103, 192),  # Mini charts label
        )

    baseline = masks("three")[3]
    assert baseline
    for name in ("seven", "selected", "preview", "day"):
        start, end = masks(name), masks(name + "-end")
        assert start[0] and start[0] == end[0], (mode, name, "icon moved")
        for row in (1, 2):
            assert start[row] and end[row] and start[row] != end[row], (mode, name, row)
        # A wrapped title pushes the switch and its label down.
        for frame in (start, end):
            assert len(frame[3] & baseline) > len(baseline) * 0.75, (mode, name, "wrap")


if __name__ == "__main__":
    import sys
    import tempfile
    from pathlib import Path

    with tempfile.TemporaryDirectory() as tmp:
        decoder = Path(tmp) / "srgb"
        sp.run(["swiftc", "scripts/srgb.swift", "-o", decoder], check=True)
        for mode in ("multi", "narrowmulti"):
            verify_preview(Path(sys.argv[1]), mode, decoder)
            print(mode, "fixed icon, both rows scroll, no wrap")
