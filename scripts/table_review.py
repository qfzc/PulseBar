"""CLI release examples. No credentials, only a loopback fixture."""

from pathlib import Path
from memory_trial import extract
import os, tempfile, json, subprocess as sp, unicodedata
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread

out = Path("dist/local-trial/0.2.10")


class Local(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        self.send_response(401 if self.path.startswith("/error/") else 200)
        self.end_headers()
        self.wfile.write(b'{"data":{"quota":1234567890123456789}}')


def width(line):
    return sum(2 if unicodedata.east_asian_width(c) in ("W", "F") else 1 for c in line)


with tempfile.TemporaryDirectory() as tmp, ThreadingHTTPServer(
    ("127.0.0.1", 0), Local
) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    root = Path(tmp)
    cli = extract(root, "arm64", "0.2.10")[0].parents[3] / "pulsebar"
    cfg = root / "config.toml"
    config = 'disabled=["sys-core","gpu-local","codex-subscription","claude-subscription"]\n'
    for path, name in [
        ("ok", "开发团队 Alpha 很长的账号名称用来检查终端换行"),
        ("error", "错误示例"),
    ]:
        config += f'[[sources]]\nname="{name}"\nkind="new-api"\nurl="http://127.0.0.1:{server.server_port}/{path}"\n'
    cfg.write_text(config)
    for n in [96, 38, 18]:
        env = dict(os.environ, PULSEBAR_HOME=tmp, COLUMNS=str(n))
        r = sp.run([cli, "status"], env=env, capture_output=True, text=True, check=True)
        assert not r.stderr and max(map(width, r.stdout.splitlines())) <= n
        joined = r.stdout.replace(" ", "").replace("|", "").replace("\n", "")
        assert all(
            s in joined
            for s in [
                "1234567890123456789quota",
                "Authenticationrequired",
                "开发团队Alpha",
                "ResetUnknown",
            ]
        )
        (out / f"cli-{n}.txt").write_text(r.stdout)
        print(n, "columns", len(r.stdout.splitlines()), "lines")
    r = sp.run(
        [cli, "status", "--json"], env=env, capture_output=True, text=True, check=True
    )
    assert len(json.loads(r.stdout)) == 2 and not r.stderr
    (out / "cli.json").write_text(r.stdout)
    import pty, termios

    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (24, 38))
        r = sp.run(
            [cli, "status"],
            env=dict(env, COLUMNS="110"),
            stdout=slave,
            stderr=sp.PIPE,
            check=True,
            timeout=10,
        )
        rendered = os.read(master, 8192).decode().replace("\r\n", "\n")
        assert not r.stderr and rendered == (out / "cli-38.txt").read_text()
        print("38-column pseudo-terminal overrode COLUMNS=110 and matched pipe")
    finally:
        os.close(master)
        os.close(slave)
    cfg.write_text("tray=[")
    for extra in [[], ["--json"]]:
        r = sp.run([cli, "status", *extra], env=env, capture_output=True, text=True)
        assert r.returncode == 2
        if extra:
            assert json.loads(r.stdout) == {"error": "invalid_config"}
    print("JSON snapshots and both invalid-config exit codes passed")
    server.shutdown()
