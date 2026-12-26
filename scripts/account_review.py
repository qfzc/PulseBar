"""Isolated macOS account UI. Only target the child window and its status item."""

import json, re, secrets, subprocess, sys, tempfile, time, tomllib
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from memory_trial import compile_probe, extract, process, send, wait_for
from window_check import capture

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
token = secrets.token_hex()
cookie = "session=" + secrets.token_hex()
requests = []


class Local(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        is_team = self.path.startswith("/a/")
        auth = self.headers.get("Authorization")
        session = self.headers.get("Cookie")
        ok = (
            (auth == "Bearer " + token and session == cookie)
            if is_team
            else (not auth and not session)
        )
        requests.append((self.path.split("?")[0], ok))
        self.send_response(401 if self.path.startswith("/bad/") or not ok else 200)
        self.end_headers()
        self.wfile.write(
            json.dumps(
                {
                    "data": {
                        "balance": "18.25",
                        "quota": 1200 if "log" in self.path else 42500,
                        "today_actual_cost": "1.54",
                    }
                }
            ).encode()
        )


def command(s):
    send(app, s)
    time.sleep(0.35)


def click(x, y):
    command(f"click {x} {y}")


def field(i, v):
    command(f"field {i} {v}")


def snap(name):
    capture(probe, app, out / (name + ".png"))


def config():
    raw = cfg.read_text()
    assert (
        token not in raw
        and cookie not in raw
        and token not in log.read_text()
        and cookie not in log.read_text()
    )
    return tomllib.loads(raw)


def tray():
    command("size")
    x, y, w, h = map(
        int, re.findall("Tray rect ([0-9,]+)", log.read_text())[-1].split(",")
    )
    assert x > 0 and 0 <= y < 60 and 16 < w < 270 and 14 < h <= 45
    subprocess.run(
        ["screencapture", "-x", f"-R{x},{y},{w},{h}", out / "account-tray.png"],
        check=True,
    )


def save():
    click(305, 29)
    time.sleep(0.42)


def add():
    click(291, 191)


def open_editor():
    click(239, 238)


with tempfile.TemporaryDirectory() as t, ThreadingHTTPServer(
    ("127.0.0.1", 0), Local
) as sv:
    Thread(target=sv.serve_forever, daemon=True).start()
    base = f"http://127.0.0.1:{sv.server_port}"
    probe = compile_probe(Path(t))
    binary = (
        "target/release/pulsebar-desktop"
        if "dev" in sys.argv
        else extract(Path(t), "arm64", "0.2.10")[0]
    )
    flags = ["--show", "--temporary-credentials", "--pin", "--timing"]
    with process(flags, None, binary) as (
        app,
        log,
        _,
    ):
        cfg = log.parent / "config.toml"
        wait_for(app, log, "Glass true")
        command("settings")
        snap("accounts-empty")
        assert not config().get("sources")
        add()
        snap("new-account")
        field(0, "Studio")
        field(1, base + "/a")
        field(2, "123")
        field(3, token)
        field(4, cookie)
        field(5, "50000")
        save()
        assert config()["sources"][0]["balance_alert"] == 50000
        assert len(requests) == 2 and all(ok for _, ok in requests)
        assert log.read_text().count("Simulated threshold notification") == 1
        snap("studio")
        click(290, 316)
        assert len(requests) == 2
        snap("retry-wait")
        click(75, 335)
        assert config()["tray"] == ["sys-core", "ai-proxy/Studio"]
        tray()
        click(28, 29)
        command("scroll 1")
        snap("account-overview")
        command("settings")
        cfg.write_text("future=42 # keep\n" + cfg.read_text() + "\n# pin\n")
        time.sleep(0.5)
        open_editor()
        orig = cfg.read_bytes()
        field(0, "Discarded")
        click(27, 28)
        assert orig == cfg.read_bytes()
        open_editor()
        field(1, base + "/other")
        save()
        snap("destination")
        assert orig == cfg.read_bytes()
        click(27, 28)
        open_editor()
        field(5, "48000")
        save()
        assert config()["sources"][0]["balance_alert"] == 48000
        assert len(requests) == 2
        open_editor()
        field(0, "Draft")
        cfg.write_text(cfg.read_text().replace("48000.0", "47000.0"))
        time.sleep(0.5)
        snap("conflict")
        save()
        assert (
            config()["sources"][0]["name"] == "Studio"
            and config()["sources"][0]["balance_alert"] == 47000
        )
        click(27, 28)
        add()
        click(122, 69)
        field(0, "Lab")
        field(1, base + "/b")
        field(5, "10")
        save()
        assert config()["sources"][1]["kind"] == "sub2api"
        assert any(path.endswith("/v1/auth/me") for path, _ in requests)
        command("scroll 0.10")
        snap("dual-accounts")
        click(27, 28)
        command("hover 10 30")
        command("scroll 1")
        snap("dual-overview")
        command("settings")
        click(290, 238)
        assert config()["disabled"] == ["ai-proxy/Studio"]
        click(290, 238)
        assert not config()["disabled"]
        assert sum(path.startswith("/a/") for path, _ in requests) == 2
        add()
        click(194, 70)
        field(0, "Sandbox")
        field(1, base + "/bad")
        save()
        if len(config()["sources"]) < 3:
            time.sleep(1)
        assert config()["sources"][2]["kind"] == "one-api"
        command("scroll 0.27")
        snap("account-error")
        before_retry = len(requests)
        click(288, 249)
        assert len(requests) == before_retry
        snap("error-retry")
        assert "# keep" in cfg.read_text() and "# pin" in cfg.read_text()
        assert all(ok for _, ok in requests)
        assert log.read_text().count("Simulated threshold notification") == 1
        persisted = cfg.read_text()
        print(
            "Saved, pinned, cancelled, edited, rejected retarget and conflict, paused, resumed and added three providers",
            flush=True,
        )
    with process(flags, persisted, binary) as (app, log, _):
        cfg = log.parent / "config.toml"
        wait_for(app, log, "Glass true")
        command("settings")
        time.sleep(0.45)
        assert (
            len(config()["sources"]) == 3 and config()["tray"][-1] == "ai-proxy/Studio"
        )
        snap("restart")
        open_editor()
        command("scroll 1")
        click(75, 454)
        snap("confirm-remove")
        save()
        assert len(config()["sources"]) == 2 and config()["tray"] == ["sys-core"]
        assert all(ok for _, ok in requests)
        print(
            "Restarted with empty temporary credential store, confirmed removal and cleaned pins",
            flush=True,
        )
    with process(flags + ["--compact-probe"], "[appearance]\nlight=true\n", binary) as (
        app,
        log,
        _,
    ):
        wait_for(app, log, "Glass true")
        command("settings")
        snap("compact-light")
        click(262, 191)
        snap("compact-editor")
        for i in range(1, 6):
            command("next-field")
            wait_for(app, log, f"Field focus {i}", timeout=2)
        snap("compact-focus")
        command("prev-field")
        wait_for(app, log, "Field focus 4", 2, timeout=2)
        print(
            "320 x 300 simulated panel with forward and backward Iced focus", flush=True
        )
    sv.shutdown()
