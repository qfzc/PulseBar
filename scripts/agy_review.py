"""Capture only our panel. Default to fixtures. --live uses the default agy login."""
import json
import os
from pathlib import Path
import sys
import tempfile
import time

from measure import process, send, wait_for
from window_check import compile_probe, capture

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
live = "--live" in sys.argv
tag = "live" if live else "fixture"
binary = os.getenv("PB_TEST_APP", "target/release/pulsebar-desktop")
os.environ.pop("PULSEBAR_AGY_HOME_B", None)
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    probe = compile_probe(root)
    if not live:
        home = root / "B"
        (home / ".gemini/antigravity-cli").mkdir(parents=True)
        os.environ.update(PATH=tmp + os.pathsep + os.environ["PATH"], HOME=tmp,
                          PULSEBAR_AGY_HOME_B=str(home))
        groups = [{"name": name, "buckets": [
            {"window": "5h", "remaining_fraction": 0.52},
            {"window": "weekly", "remaining_fraction": 0.84}]}
            for name in ("Gemini Models", "Claude and GPT models")]
        data = json.dumps(dict(status="SUCCESS", num_turns=0, command=dict(data=dict(groups=groups))))
        (root / "agy").write_text("""#!/bin/sh
case "$*" in
 --help) echo 'usage Show account quota usage';;
 'usage --help') echo '--json';;
 'usage --json') case "$HOME" in
 */B) echo '%s';;
 *) echo '%s';;
 esac;;
 *) exit 1;;
esac
""" % (data.replace("0.52", "0.13"), data))
        (root / "agy").chmod(0o700)
    config = '''disabled=["codex-subscription","claude-subscription","sys-core","gpu-local"]
tray=["@agy-a:Gemini Models · 5h","@agy-a:Claude and GPT models · 7d"]
'''
    with process(["--pin", "--show", "--subscriptions", "--temporary-credentials",
                  "--narrow-probe"], config, binary) as (app, log, _):
        wait_for(app, log, "Glass true")
        time.sleep(27 if live else 2)
        for cmd, suffix in [("app-light", "light"), ("app-dark", "dark"),
                            ("detail antigravity-subscription", "detail"),
                            ("settings", "settings")]:
            send(app, cmd)
            time.sleep(.6)
            capture(probe, app, out / f"agy-{tag}-{suffix}.png")
