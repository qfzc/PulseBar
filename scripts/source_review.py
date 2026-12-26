"""macOS desktop integration with synthetic binaries and temporary bindings."""

import sys
from measure import process, send, wait_for
from window_check import capture, compile_probe
from pathlib import Path
import os, time, tempfile, json, subprocess as sp

T = Path(sys.argv[1])
T.mkdir(parents=True, exist_ok=True)
out = T / "simulation"
out.mkdir(exist_ok=True)


def stub(name, content):
    f = t / name
    f.write_text("#!/bin/sh\n" + content)
    f.chmod(0o700)


def run(line):
    if line.startswith("shot "):
        capture(probe, a, out / (line[5:] + ".png"))
    elif line.startswith("verify "):
        s = sp.check_output(
            [cli, "status", "--json"], env=dict(os.environ, PULSEBAR_HOME=str(l.parent))
        )
        rows = {
            x["id"]: x["subscription"] for x in json.loads(s) if "subscription" in x
        }
        assert rows["codex-subscription"]["seven_day"]["remaining_percent"] == 95
        current = rows["claude-subscription"]
        assert current["source"] == line.split()[1]
        print("CLI verified", current["source"], "Codex unchanged")
        if current["source"] == "claude-profile":
            assert (
                current["five_hour"]["remaining_percent"] == 12
                and current["seven_day"]["remaining_percent"] == 78
            )
            for key, offset in [("five_hour",8100), ("seven_day",363600)]:
                reset = current[key]["resets_at"]
                assert reset == epoch + offset
                print(key, time.strftime("%m/%d %H:%M:%S", time.localtime(reset)))
        else:
            assert current["error"] == "control_not_available"
    elif line == "reject":
        scenario.write_text("E")
    elif line == "reset":
        scenario.unlink()
        assert not (l.parent / "claude-profile.json").exists()
    elif line == "replace":
        target.rename(t/"old")
    elif line == "restore":
        (t/"old").rename(target)
    else:
        send(a, line.replace("@path", str(target)))
        time.sleep(0.45)


with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
    probe = compile_probe(Path(tmp))
    t = Path(tmp)
    sp.run(["cc", "scripts/control_fixture.c", "-o", t / "claude"], check=True)
    home = t / "home"
    (home / ".claude").mkdir(parents=True)
    stub(
        "codex",
        'read a;echo \'{"id":1,"result":{}}\';read a;read a;echo \'{"id":2,"result":{"rateLimits":{"primary":{"windowDurationMins":10080,"usedPercent":5}}}}\'',
    )
    target = t / "profile"
    target.mkdir()
    (target / "settings.json").write_text("{}")
    for key in list(os.environ):
        if key.startswith(("ANTHROPIC_", "CLAUDE_", "PULSEBAR_CLAUDE_", "CODEX_")):
            del os.environ[key]
    epoch=int(time.time())
    scenario = t / "scenario"
    os.environ.update(PB_SCENARIO=str(scenario), PB_EPOCH=str(epoch),PATH=tmp + ":" + os.environ["PATH"], HOME=str(home), PB_COUNTER=str(t / 'calls'))
    app = os.getenv("PB_TEST_APP", "target/release/pulsebar-desktop")
    cli = os.getenv("PB_CLI", "target/release/pulsebar")
    with process(
        [
            "--show",
            "--pin",
            "--subscriptions",
            "--temporary-credentials",
            "--narrow-probe",
        ],
        'tray=["@week:codex-subscription","claude-subscription"]\ntray_graphs=true\n',
        app,
    ) as (a, l, _):
        wait_for(a, l, "Glass true")
        time.sleep(1)
        for c in [
            "app-light",
            "shot overview",
            "click 103 149",
            "shot detail",
            "click 155 167",
            "shot pick",
        ]:
            run(c)
        for c in [
            "click 42 244",
            "shot consent",
            "click 127 195",
            "shot cancelled",
            "verify claude-control",
            "target @path",
            "click 125 172",
            "app-dark",
            "shot preview",
            "verify claude-control",
            "reject",
            "click 120 197",
            "verify claude-control",
            "reset",
            "click 125 172",
            "replace",
            "click 120 197",
            "shot changed",
            "verify claude-control",
            "restore",
            "click 125 172",
            "app-dark",
            "click 120 197",
            "app-dark",
            "shot saved",
            "verify claude-profile",
            "app-dark",
            "show",
            "shot both",
            "click 103 149",
            "shot linked",
            "click 153 228",
            "shot revert",
            "click 78 209",
            "verify claude-control",
            "shot restored",
        ]:
            run(c)
        assert not (l.parent / "claude-profile.json").exists()
        # Three previews, one fresh verification and an independent CLI process.
        assert (t / "calls").read_text().splitlines() == ["usage"] * 5
        print("Preview rechecked on save, separate CLI query, restored default")

        for command in ("click 210 171", "toggle claude-subscription"):
            run("click 155 167")
            run("target @path")
            scenario.write_text("H")
            run("click 125 172")
            pid = int(scenario.read_text())
            run(command)
            for _ in range(100):
                try:
                    os.kill(pid, 0)
                except ProcessLookupError:
                    break
                time.sleep(.01)
            else:
                raise AssertionError("pending preview survived " + command)
            assert not (l.parent / "claude-profile.json").exists()
            print("Reaped pending preview after", command)
