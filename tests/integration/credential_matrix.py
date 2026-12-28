"""Additional per-process tests for the isolated build in credentials.py."""

import json, os, subprocess as sp, time


def matrix(cli, cfg, base, vault, fake, calls):
    trace = vault / "calls"
    env = dict(
        HOME=str(cfg.parent), NO_PROXY="*", LANG="en_US.UTF-8", PULSEBAR_HOME=str(cfg.parent), PULSEBAR_TEST_VAULT=str(vault)
    )
    second = base[base.index("[[sources]]") :].replace('"Test"', '"Second"')
    other = second.replace('"token"', '"other"').replace("/demo", "/other")
    bound = (vault / "pulsebar.bound-token").read_text()
    (vault / "pulsebar.bound-other").write_text(bound.replace("/demo", "/other"))
    ref = "pb1-" + "b" * 32
    (vault / ("pulsebar-" + ref)).write_text(bound)

    def observed(case, op, rc, before, gets, reads):
        entries = trace.read_text().splitlines()
        actual = len(calls) - before
        print("MATRIX", case, op, rc, actual, entries, flush=True)
        assert actual == gets and all(calls)
        assert (
            len(entries) == 2 * reads
            and sum(x.endswith(" read") for x in entries) == reads
        )
        assert all(
            x in ["bound read", "bound open", "desktop read", "desktop open"]
            for x in entries
        )

    pair = base + 'cookie_ref="sid"\n'
    for op in ["status", "json"]:
        cfg.write_text(pair)
        trace.write_text("")
        before = len(calls)
        args = ["status"] + (["--json"] if op == "json" else [])
        res = sp.run([cli, *args], env=env, capture_output=True, text=True, timeout=12)
        assert (
            res.returncode == 1
            and "Cookie missing" in res.stderr
            and fake not in res.stderr + res.stdout
        )
        observed("partial", op, res.returncode, before, 0, 2)
    cases = [
        ("unique", base, 0, 2, 2),
        ("same", base + second, 1, 0, 0),
        (
            "paused-duplicate",
            (base + second).replace('"gpu-local"', '"gpu-local","ai-proxy/Second"'),
            1,
            0,
            0,
        ),
        ("url", base + second.replace("/demo", "/other"), 1, 0, 0),
        ("provider", base + second.replace("new-api", "one-api"), 1, 0, 0),
        ("header", base + second.replace("key_ref", "cookie_ref"), 1, 0, 0),
        ("same-source", base + 'cookie_ref="token"\n', 1, 0, 0),
        ("independent", base + second + other.replace("Second", "Third"), 1, 2, 2),
        ("managed", (base + second).replace('"token"', f'"{ref}"'), 0, 4, 4),
        (
            "managed-target",
            (base + second.replace("/demo", "/other")).replace('"token"', f'"{ref}"'),
            1,
            0,
            0,
        ),
        (
            "managed-header",
            (base + second.replace("key_ref", "cookie_ref")).replace(
                '"token"', f'"{ref}"'
            ),
            1,
            0,
            0,
        ),
        ("invalid", "tray=[", 2, 0, 0),
    ]
    for case, text, rc, gets, reads in cases:
        cfg.write_text(text)
        for op, args in [
            (
                "check",
                ["secret", "check", ref if case.startswith("managed") else "token"],
            ),
            ("status", ["status"]),
            ("json", ["status", "--json"]),
        ]:
            before = len(calls)
            trace.write_text("")
            res = sp.run(
                [cli, *args], env=env, capture_output=True, text=True, timeout=12
            )
            assert fake not in res.stdout + res.stderr and cfg.read_text() == text
            if op == "json":
                assert len(json.loads(res.stdout)) == (
                    1
                    if rc == 2
                    else text.count("[[sources]]") - int(case == "paused-duplicate")
                )
            assert res.returncode == (int(bool(rc)) if op == "check" else rc), (
                case,
                op,
                res.returncode,
            )
            observed(
                case,
                op,
                res.returncode,
                before,
                0 if op == "check" else gets,
                int(not rc) if op == "check" else reads,
            )
    # The mock process runs without --temporary-credentials. Its only keyring
    # dependency is the instrumented fixture checked by the caller.
    for restart in range(2):
        cfg.write_text(base + second)
        trace.write_text("")
        before = len(calls)
        with sp.Popen(
            [cli.parent / "pulsebar-desktop", "--diagnostics", "--probe", "--timing"],
            env=env,
            stdin=sp.PIPE,
            stderr=sp.PIPE,
            text=True,
        ) as app:
            try:
                import threading

                lines = []

                def drain(stream):
                    for line in stream:
                        lines.append(line)

                thread = threading.Thread(target=drain, args=(app.stderr,), daemon=True)
                thread.start()

                def wait(marker, n):
                    limit = time.monotonic() + 15
                    while "".join(lines).count(marker) < n:
                        if app.poll() is not None or time.monotonic() > limit:
                            raise RuntimeError(marker)
                        time.sleep(0.05)
                    time.sleep(0.35)

                wait("Snapshot open=false", 2)
                observed("startup-duplicate", "desktop", restart, before, 0, 0)
                for name, text, n, gets, reads in [
                    ("fix", base, 3, 2, 2),
                    ("duplicate", base + second, 5, 0, 0),
                    (
                        "independent",
                        base + second + other.replace("Second", "Third"),
                        6,
                        2,
                        2,
                    ),
                ]:
                    trace.write_text("")
                    before = len(calls)
                    cfg.write_text(text)
                    wait("Snapshot open=false", n)
                    observed(name, "reload", restart, before, gets, reads)
                trace.write_text("")
                before = len(calls)
                cfg.write_text("tray=[")
                wait("Rejected", 1)
                observed("invalid", "reload", restart, before, 0, 0)
                assert fake not in "".join(lines)
            finally:
                app.terminate()
                app.wait(timeout=6)
