"""Run after cargo build --release on a graphical macOS or Linux host."""
from pathlib import Path
import json
import os
import subprocess
import tempfile
import time

release = Path("target/release").resolve()
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    env = dict(os.environ, HOME=tmp, PULSEBAR_HOME=tmp, PULSEBAR_PRIVATE_CANARY="not-for-child")
    config = home / "config.toml"
    (home / "plugins").mkdir()
    probe = home / "plugins/probe"
    probe.write_text("""#!/bin/sh
read -r line
test -z "$PULSEBAR_PRIVATE_CANARY" || exit 3
echo x >> "$PULSEBAR_HOME/events"
printf '[]'
""")
    probe.chmod(0o700)
    active = 'external = ["probe"]\n'
    hardware = active + 'disabled = ["codex-subscription","claude-subscription","antigravity-subscription","antigravity-subscription-b"]'
    config.write_text(hardware)
    cli = [release / "pulsebar", "status", "--json"]
    data = json.loads(subprocess.check_output(cli, env=env))
    assert {s["id"] for s in data} == {"sys-core", "gpu-local", "external/probe"}
    log = home / "events"
    log.unlink()
    with subprocess.Popen([release / "pulsebar-desktop", "--show"], env=env) as app:
        try:
            def count(n):
                for _ in range(50):
                    assert app.poll() is None
                    if log.exists() and len(log.read_text().splitlines()) == n:
                        return
                    time.sleep(.1)
                raise AssertionError(n)

            count(1)
            config.write_text('tray = [')
            time.sleep(1)
            count(1)
            config.write_text(active + 'disabled = ["external/probe","codex-subscription","claude-subscription","antigravity-subscription","antigravity-subscription-b"]')
            time.sleep(1)
            count(1)
            config.write_text(hardware)
            count(2)
            print("Desktop started, invalid reload skipped, disable/re-enable passed")
        finally:
            app.terminate()
    for command in ["head -c 65537 /dev/zero", "exec sleep 6", "echo invalid-json", "exit 7"]:
        probe.write_text("#!/bin/sh\nread -r line\n" + command + "\n")
        data = json.loads(subprocess.check_output(cli, env=env, timeout=5))
        assert next(s for s in data if s["id"] == "external/probe")["cards"][0]["label"] == "Unknown"
    print("Child environment, output cap, timeout, malformed JSON and nonzero exit passed")
    probe.write_text("""#!/bin/sh
read -r request
echo '[{"type":"StatusList","items":[{"title":"Test","subtitle":"","badge":"","action_id":"unsupported"}]}]'
""")
    data = json.loads(subprocess.check_output(cli, env=env, timeout=5))
    plugin = next(s for s in data if s["id"] == "external/probe")
    assert plugin["cards"][0]["items"][0]["action_id"] is None
