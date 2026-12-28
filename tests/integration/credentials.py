"""Run CLI as separate processes against a throwaway, file-backed keyring crate."""

import json, os, secrets, shutil, subprocess as sp, tempfile, sys, tomllib
from pathlib import Path
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread

calls = []
fake = secrets.token_hex()
old = secrets.token_hex()


class Local(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        calls.append(self.headers.get("Authorization") == "Bearer " + fake)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"data":{"quota":21}}')


def binary(root):
    targets = ["-p", "pulsebar-cli"]
    if "--desktop" in sys.argv:
        targets.extend(["-p", "pulsebar-desktop"])
    for path in ["Cargo.lock", "Cargo.toml"]:
        shutil.copy(path, root / path)
    for path in ["crates", "apps", "vendor"]:
        shutil.copytree(path, root / path)
    mock = root / "mock"
    (mock / "src").mkdir(parents=True)
    shutil.copy(Path(__file__).with_name("fixtures") / "test_vault.rs", mock / "src/lib.rs")
    packages = tomllib.loads((root / "Cargo.lock").read_text())["package"]
    version, = [p["version"] for p in packages if p["name"] == "keyring"]
    (mock / "Cargo.toml").write_text(
        f"""[package]
name="keyring"
version="{version}"
edition="2024"
[features]
apple-native=[]
windows-native=[]
linux-native=[]
"""
    )
    manifest = root / "Cargo.toml"
    table = "[patch.crates-io]"
    text = manifest.read_text()
    assert text.count(table) == 1
    manifest.write_text(text.replace(table, table + '\nkeyring={path="mock"}'))
    env = dict(os.environ, CARGO_TARGET_DIR=str(root / "build"))
    tree = sp.check_output(
        ["cargo", "tree", "--offline", *targets, "-i", "keyring"],
        text=True,
        cwd=root,
        env=env,
    )
    if str(mock.resolve()) not in tree:
        raise RuntimeError("Mock dependency required")
    sp.run(
        ["cargo", "build", "--offline", "-q", "--locked", *targets],
        cwd=root,
        check=True,
        env=env,
    )
    return root / "build/debug/pulsebar"


with tempfile.TemporaryDirectory() as t, ThreadingHTTPServer(
    ("127.0.0.1", 0), Local
) as server:
    root = Path(t)
    cli = binary(root)
    Thread(target=server.serve_forever, daemon=True).start()
    vault = root / "test-vault"
    vault.mkdir()
    legacy = vault / "pulsebar-token"
    legacy.write_text(old)
    record = vault / "pulsebar.bound-token"
    cfg = root / "config.toml"
    base = f'disabled=["sys-core","gpu-local","codex-subscription","claude-subscription","antigravity-subscription","antigravity-subscription-b"]\n[appearance]\nlanguage="en"\n[[sources]]\nname="Test"\nkind="new-api"\nurl="http://127.0.0.1:{server.server_port}/demo"\nkey_ref="token"\n'

    def run(op, err="", ref="token", lock=False):
        env = dict(HOME=t, PULSEBAR_HOME=t, PULSEBAR_TEST_VAULT=str(vault), NO_PROXY="*", LANG="en_US.UTF-8")
        if lock:
            env["MOCK_LOCK"] = "1"
        args = ["status", "--json"] if op == "status" else ["secret", op, ref]
        trace.write_text("")
        before = cfg.read_bytes()
        count = len(calls)
        res = sp.run(
            [cli, *args],
            env=env,
            input=fake if op == "set" else None,
            capture_output=True,
            text=True,
            timeout=10,
        )
        assert cfg.read_bytes() == before and legacy.read_text() == old
        assert all(
            x not in res.stdout + res.stderr + cfg.read_text() for x in [fake, old]
        )
        assert res.returncode == int(bool(err)) and err.lower() in res.stderr.lower(), (
            op,
            err,
            res.returncode,
        )
        stats = trace.read_text().splitlines()
        assert not any("legacy" in line or "attributes" in line for line in stats)
        print(
            op, err or "success", res.returncode, len(calls) - count, stats, flush=True
        )
        if op == "status":
            assert isinstance(json.loads(res.stdout), list)
        elif not err:
            assert res.stdout.strip() == "Credential available"
        assert len(calls) == count + (2 if op == "status" and not err else 0) and all(
            calls
        )

    trace = vault / "calls"
    for trial in range(2):
        record.unlink(missing_ok=True)
        cfg.write_text(base)
        run("check", "missing")
        run("status", "missing")
        run("check", "not declared", "unknown")
        run("set", "not declared", "unknown")
        run("set")
        run("check")
        run("status")
        saved = record.read_bytes()
        for changed in [
            base.replace("/demo", "/other"),
            base.replace("new-api", "sub2api"),
            base.replace("key_ref", "cookie_ref"),
        ]:
            cfg.write_text(changed)
            run("check", "binding mismatch")
            run("status", "binding mismatch")
        cfg.write_text(base + 'cookie_ref="token"\n')
        run("check", "more than once")
        run("set", "more than once")
        cfg.write_text(base)
        for op in ["set", "check", "status"]:
            run(op, "store unavailable", lock=True)
        assert record.read_bytes() == saved
        record.write_text("broken")
        run("check", "invalid")
        run("status", "invalid")
        record.write_bytes(saved)
        cfg.write_text(base.replace("token", "missing"))
        run("check", "missing", "missing")
        run("status", "missing")
        cfg.write_text(base)
        run("check")
        run("status")
        print(
            "Round",
            trial + 1,
            "passed. URL, provider and header mismatches each rejected on check and status. No requests for checks or failures. Recovery succeeded.",
        )
    if "--desktop" in sys.argv:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from credential_matrix import matrix

        matrix(cli, cfg, base, vault, fake, calls)
    server.shutdown()
