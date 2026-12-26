"""Exercise both partial migration orders in an extracted, isolated macOS trial."""

import secrets, tempfile, time, tomllib
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from memory_trial import compile_probe, extract, process, send, wait_for
from window_check import capture

out = Path("dist/local-trial/0.2.10/evidence")
calls = []
token = secrets.token_hex()
cookie = "sid=" + secrets.token_hex()


class Local(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        calls.append(
            (
                self.headers.get("Authorization") == "Bearer " + token,
                self.headers.get("Cookie") == cookie,
            )
        )
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":{"quota":2100}}')


def cmd(s):
    send(a, s)
    time.sleep(0.4)


def save():
    cmd("click 305 28")
    time.sleep(0.6)


def snap(label):
    capture(probe, a, out / ("migration-" + label + ".png"))


def verify():
    text = cfg.read_text()
    assert all(x not in text + log.read_text() for x in (token, cookie))
    return tomllib.loads(text)


with tempfile.TemporaryDirectory() as t, ThreadingHTTPServer(
    ("127.0.0.1", 0), Local
) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    b = extract(Path(t), "arm64", "0.2.10")[0]
    probe = compile_probe(Path(t))
    flags = ["--show", "--pin", "--temporary-credentials"]
    raw = f"""tray=["ai-proxy/Team","@today:ai-proxy/Team"]
disabled=["sys-core","gpu-local"]
sources=[{{name="Team",kind="new-api",url="http://127.0.0.1:{server.server_port}",key_ref="old-token",cookie_ref="old-cookie",extension=9}}] # preserve
"""
    for i in range(2):
        calls.clear()
        fields = ["field 3 " + token, "field 4 " + cookie]
        missing = ["Cookie", "Token"][i]
        with process(flags, raw, b) as (a, log, _):
            cfg = log.parent / "config.toml"
            wait_for(a, log, "Glass true")
            time.sleep(0.85)
            cmd("settings")
            if not i:
                snap("list")
            cmd("click 239 238")
            if not i:
                snap("editor")
            cmd(fields[i])
            save()
            assert f"Account save failed: {missing} missing" in log.read_text()
            assert cfg.read_text() == raw and not calls
            verify()
            cmd(fields[1 - i])
            if not i:
                cfg.parent.chmod(0o500)
                try:
                    save()
                    assert (
                        "Cannot save" in log.read_text()
                        and cfg.read_text() == raw
                        and not calls
                    )
                    verify()
                finally:
                    cfg.parent.chmod(0o700)
            save()
            saved = verify()
            assert calls == [(True, True)] * 2
            s = saved["sources"][0]
            assert s["extension"] == 9 and "# preserve" in cfg.read_text()
            assert s["key_ref"].startswith("pb1-") and s["cookie_ref"].startswith(
                "pb1-"
            )
            if not i:
                snap("ready")
            persisted = cfg.read_text()
            # A second account shares just one correctly bound reference.
            existing = ["key_ref", "cookie_ref"][i]
            invalid = ["cookie_ref", "key_ref"][i]
            fixture = (
                persisted.replace('name="Team"', 'name="Other"')
                .replace('name = "Team"', 'name = "Other"')
                .replace(s[invalid], "old-missing")
            )
            assert tomllib.loads(fixture)["sources"][0]["name"] == "Other"
            cfg.write_text(fixture)
            time.sleep(0.85)
            snap("needs-" + missing.lower())
            cmd("click 239 238")
            snap("keep-" + existing)
            save()
            assert cfg.read_text() == fixture and len(calls) == 2
            snap("blocked-" + missing.lower())
            cmd(fields[1 - i])
            save()
            assert verify()["sources"][0][existing] == s[existing]
            assert calls == [(True, True)] * 4
            print(
                "Passed partial order",
                i + 1,
                "missing",
                missing,
                "retained draft, verified header, no partial writes or sends",
                flush=True,
            )
        with process(flags, persisted, b) as (a, log, _):
            cfg = log.parent / "config.toml"
            wait_for(a, log, "Glass true")
            time.sleep(0.85)
            cmd("settings")
            assert len(calls) == 4 and cfg.read_text() == persisted
            verify()
            if not i:
                snap("restart")
    server.shutdown()
