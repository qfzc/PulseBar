"""Capture only the launched child's on-screen panel. Fail closed on missing pixels."""
from pathlib import Path
import subprocess as sp
import time


def compile_probe(folder):
    probe = folder / "window_pixels"
    sp.run(["swiftc", "scripts/window_pixels.swift", "-o", probe], check=True)
    return probe


def window_id(probe, app):
    if app.poll() is not None:
        raise RuntimeError("Desktop process exited")
    result = sp.run([probe, str(app.pid)], capture_output=True, text=True)
    value = result.stdout.strip()
    return value if result.returncode == 0 and value.isdecimal() else None


def capture(probe, app, dest, same=None):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        win = window_id(probe, app)
        if not win:
            time.sleep(.1)
            continue
        if same and same != win:
            raise AssertionError("Unexpected panel replacement")
        time.sleep(.45)
        if window_id(probe, app) != win:
            continue
        if sp.run(["screencapture", "-x", "-o", "-l", win, dest]).returncode:
            continue
        result = sp.run([probe, dest], capture_output=True, text=True)
        if result.returncode == 0:
            print(dest.name, result.stdout.strip(), flush=True)
            return win
    raise RuntimeError(f"No readable panel for {dest.name}")
