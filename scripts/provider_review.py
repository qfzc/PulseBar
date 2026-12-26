"""Release-only loopback regression. Never use a configured keychain or capture a secret field."""

import json, os, re, secrets, subprocess as sp, tempfile, time, tomllib
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from memory_trial import compile_probe, extract, process, send, wait_for
from window_check import capture

out = Path("dist/local-trial/0.2.10/evidence")
token = secrets.token_hex()
calls = []
flags = ["--show", "--temporary-credentials", "--pin"]


class Stub(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        path = self.path.split("?")[0]
        auth = self.headers.get("Authorization")
        calls.append(
            (
                path,
                self.headers.get("New-Api-User"),
                auth == "Bearer " + token,
                auth is not None,
            )
        )
        code = (
            401
            if path.startswith("/err")
            else (
                403
                if path.startswith("/deny/api/log")
                else 429 if path.startswith("/slow/") else 200
            )
        )
        self.send_response(code)
        if code == 429:
            self.send_header("Retry-After", "150")
        self.end_headers()
        quota = 1250 if "log" in path else 45678
        if path.startswith("/long/"):
            quota = 1234567890123456789
        self.wfile.write(
            json.dumps(
                dict(data=dict(quota=quota, balance="18.25", today_actual_cost="1.54"))
            ).encode()
        )


def command(s):
    send(a, s)
    time.sleep(0.34)


def shot(n):
    capture(probe, a, out / (n + ".png"))


def tray(n):
    command("size")
    rect = re.findall(r"Tray rect ([0-9,]+)", log.read_text())[-1]
    x, y, w, h = map(int, rect.split(","))
    assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
    sp.run(["screencapture", "-x", "-R" + rect, out / (n + ".png")], check=True)


def config():
    text = (log.parent / "config.toml").read_text()
    assert token not in text + log.read_text()
    return tomllib.loads(text)


def source(name, path, extra=""):
    return f'[[sources]]\nname="{name}" # name\nkind="new-api"\nurl="{base}/{path}"\n{extra}\n'


def pins(names):
    return 'disabled=["sys-core","gpu-local","codex-subscription","claude-subscription"]\ntray=' + json.dumps(names) + "\n"


def ready():
    wait_for(a, log, "Glass true")
    time.sleep(0.6)


def check_cli():
    assert all(
        not s.get("key_ref") and not s.get("cookie_ref") for s in config()["sources"]
    )
    data = json.loads(
        sp.check_output(
            [cli, "status", "--json"],
            env=dict(os.environ, PULSEBAR_HOME=str(log.parent)),
        )
    )
    assert [c["value"] for c in data[0]["cards"][:2]] == ["18.25", "1.54"]


def edit():
    command("settings")
    command("click 238 237")


def save():
    command("click 304 28")
    time.sleep(0.55)


with tempfile.TemporaryDirectory() as t, ThreadingHTTPServer(
    ("127.0.0.1", 0), Stub
) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{server.server_port}"
    root = Path(t)
    probe = compile_probe(root)
    b, _, _ = extract(root, "arm64", "0.2.10")
    cli = b.parents[3] / "pulsebar"
    raw = pins(["ai-proxy/Team", "@today:ai-proxy/Team"]) + source(
        "Team",
        "old",
        'user_id="111"\nbalance="$.data.quota" # mapped\ntoday="$.data.quota"\nreset="$.data.reset"\nbalance_alert=50000\nfuture=9 # keep',
    )
    with process(flags, raw, b) as (a, log, _):
        ready()
        shot("template-before")
        tray("quota-before")
        edit()
        command("field 5 49000")
        save()
        cfg = log.parent / "config.toml"
        assert (
            "# mapped" in cfg.read_text()
            and config()["sources"][0]["today"] == "$.data.quota"
        )
        edit()
        command("click 123 69")
        command("field 1 " + base + "/b")
        shot("template-warning")
        save()
        updated = config()["sources"][0]
        assert updated == dict(name="Team", kind="sub2api", url=base + "/b", future=9)
        assert "# keep" in cfg.read_text() and "# name" in cfg.read_text()
        assert calls == [
            ("/old/api/user/self", "111", False, False),
            ("/b/api/v1/auth/me", None, False, False),
            ("/b/api/v1/usage/dashboard/stats", None, False, False),
        ]
        assert log.read_text().count("Simulated threshold notification") == 1
        shot("template-after")
        tray("template-tray")
        command("show")
        command("detail ai-proxy/Team")
        shot("template-detail")
        check_cli()
        saved = cfg.read_text()
    with process(flags, saved, b) as (a, log, _):
        ready()
        shot("template-restart")
        check_cli()
        assert all(not uid and not auth for _, uid, _, auth in calls[1:])
        print(
            "Same template preserved overrides. Switched and restarted with balance 18.25, today 1.54, both endpoints and no prior user header.",
            flush=True,
        )
    for first, last, label in [
        ("甲组", "乙组", "zh"),
        ("研发团队Alpha项目甲", "研发团队Alpha项目乙", "mixed"),
        ("Project-UnusuallyLongAlpha", "Project-UnusuallyLongBeta", "long"),
        ("North", "South", "errors"),
    ]:
        raw = (
            pins(["ai-proxy/" + first, "@today:ai-proxy/" + last])
            + source(first, "deny" if label == "errors" else label)
            + source(last, "err" if label == "errors" else label)
        )
        with process(
            flags + (["--compact-probe"] if label == "mixed" else []), raw, b
        ) as (a, log, _):
            ready()
            shot(label + "-main")
            tray(label + "-tray")
            if label == "errors":
                command("pin @today:ai-proxy/" + last)
                command("pin @today:ai-proxy/" + first)
                tray("forbidden-tray")
            if label in ["zh", "mixed"]:
                command("detail ai-proxy/" + first)
                shot(label + "-detail")
                command("settings")
                command("scroll 0.11")
                shot(label + "-settings")
                command("scroll 1")
                shot(label + "-order")
                command("scroll 0")
                command("click 215 237" if label == "mixed" else "click 239 237")
                shot(label + "-edit")
    print("Captured Chinese, mixed, long and failed readings", flush=True)
    calls.clear()
    with process(["--temporary-credentials", "--show"], None, b) as (a, log, _):
        ready()
        command("settings")
        command("click 289 192")
        command("field 0 研发Beta")
        command("field 1 " + base + "/draft")
        shot("draft-before")
        with process(flags, None, b) as (other, l, _):
            wait_for(other, l, "Focus")
            wait_for(a, log, "Closed")
        command("status-click")
        wait_for(a, log, "Glass true", 2)
        shot("draft-restored")
        command("field 3 " + token)
        with process(flags, None, b) as (other, l, _):
            wait_for(other, l, "Focus")
            wait_for(a, log, "Closed", 2)
        assert not config().get("sources")
        command("status-click")
        wait_for(a, log, "Glass true", 3)
        save()
        assert len(calls) == 2 and all(valid for _, _, valid, _ in calls)
        assert config()["sources"][0]["name"] == "研发Beta"
        print(
            "Two native blurs restored a draft and a masked secret. No secret in config or log.",
            flush=True,
        )
    calls.clear()
    raw = pins([]) + source("Legacy", "old", 'key_ref="fictional-reference"')
    with process(flags, raw, b) as (a, log, _):
        ready()
        moved = raw.replace("/old", "/new")
        (log.parent / "config.toml").write_text(moved)
        time.sleep(0.55)
    with process(flags, moved, b) as (a, log, _):
        ready()
        shot("legacy-blocked")
        assert not calls
        edit()
        command("field 3 " + token)
        save()
        assert config()["sources"][0]["key_ref"].startswith("pb1-")
        assert len(calls) == 2 and all(valid for _, _, valid, _ in calls)
        shot("local-recovered")
        print(
            "Legacy ref after restart made zero requests. Re-entry sent both within 1 second.",
            flush=True,
        )
    calls.clear()
    with process(
        flags,
        pins(["ai-proxy/Denied", "ai-proxy/Slow"])
        + source("Slow", "slow")
        + source("Denied", "err"),
        b,
    ) as (a, log, _):
        ready()
        command("refresh")
        command("refresh")
        shot("backoff")
        assert len(calls) == 2
        command("status-click")
        wait_for(a, log, "Closed")
        time.sleep(31)
        command("status-click")
        wait_for(a, log, "Glass true", 2)
        shot("backoff-expired")
        assert len(calls) == 2
        command("refresh")
        time.sleep(0.5)
        assert len(calls) == 3 and calls[-1][0].startswith("/err/")
        print(
            "401 and 429 waited independently. No GET on expiry, only 401 retried at 31s.",
            flush=True,
        )
    server.shutdown()
