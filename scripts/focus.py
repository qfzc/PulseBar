"""Test macOS focus loss by opening a second isolated PulseBar process."""
import os
import sys
from window_check import compile_probe, capture
import subprocess
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path


def start(stack):
    home = stack.enter_context(tempfile.TemporaryDirectory())
    log = Path(home, "focus")
    stream = stack.enter_context(log.open("w"))
    app = stack.enter_context(subprocess.Popen(
        [sys.argv[1] if len(sys.argv)>1 else "target/release/pulsebar-desktop", "--show", "--diagnostics", "--probe"],
        stdin=subprocess.PIPE,text=True, stderr=stream,
        env=dict(os.environ, PULSEBAR_HOME=home)))
    stack.callback(app.terminate)
    return app,log


def wait(log, marker):
    until = time.monotonic() + 18
    while time.monotonic() < until:
        if marker in log.read_text():
            return
        time.sleep(.02)
    raise AssertionError((marker, log.read_text()[-500:]))


with ExitStack() as stack:
    probe=compile_probe(Path(stack.enter_context(tempfile.TemporaryDirectory())))
    app,first = start(stack)
    wait(first, "Panel visible=true activationPolicy=1")
    wait(first, "Focus")
    wait(first, "Canvas draw")
    assert "Closed" not in first.read_text()
    other,second = start(stack)
    wait(second, "Panel visible=true activationPolicy=1")
    wait(first, "Closed")
    until = time.monotonic() + 5
    while time.monotonic() < until and "Snapshot open=false" not in first.read_text().partition("Closed")[2]:
        time.sleep(.05)
    trace = first.read_text().splitlines()
    # Ignore teardown blur events after the window is already closed.
    closed = trace.index("Closed")
    assert "Blur" in trace[trace.index("Focus")+1:closed], trace
    assert "Snapshot open=false" in trace[closed+1:], trace
    other.terminate()
    other.wait(timeout=5)
    print("toggle",file=app.stdin,flush=True)
    capture(probe,app,Path(sys.argv[2]) if len(sys.argv)>2 else first.parent/"focus-reopen.png")
    print("Native focus, Canvas draw, blur, close and continued hidden collection passed")
