"""Run with python -I. Stub transport before loading the fixed SDK operation."""

import json, tempfile, os, sys, runpy, socket
from pathlib import Path
import requests


def deny(*args, **kwargs):
    raise AssertionError("No network allowed")


socket.socket.connect = deny
seen = []


def fake(self, request, **kwargs):
    assert kwargs["allow_redirects"] is False
    assert request.url == "https://hunyuan.tencentcloudapi.com/"
    assert request.headers["X-TC-Region"] == "ap-guangzhou"
    assert request.headers["X-TC-Version"] == "2023-09-01"
    assert request.headers["X-TC-Action"] == "DescribePkg"
    assert request.headers["X-TC-Token"] == "fixture-token"
    assert request.headers["Authorization"].startswith(
        "TC3-HMAC-SHA256 Credential=fixture-id/"
    )
    assert json.loads(request.body) == {}
    seen.append(True)
    response = requests.Response()
    response.status_code = 200
    response._content = b'{"Response":{"RequestId":"test","PkgList":[]}}'
    response._content_consumed = True
    response.headers["Content-Type"] = "application/json"
    return response


requests.Session.send = fake
with tempfile.TemporaryDirectory() as d:
    os.environ.clear()
    os.environ.update(HOME=d, USERPROFILE=d)
    home = Path(d) / ".tccli"
    home.mkdir()
    (home / "trial.credential").write_text(
        json.dumps(
            dict(secretId="fixture-id", secretKey="fixture-key", token="fixture-token")
        )
    )
    (home / "trial.configure").write_text("{}")
    sys.argv = ["test", "trial"]
    runpy.run_path(
        "crates/plugins-ai/src/subscriptions/plans/tencent.py", run_name="__main__"
    )
    assert len(seen) == 1
    (home / "trial.credential").write_text(
        json.dumps(dict(secretId="fixture-id", secretKey="fixture-key"))
    )
    for name in ("trial", "default", "../trial", "missing"):
        sys.argv = ["test", name]
        try:
            runpy.run_path(
                "crates/plugins-ai/src/subscriptions/plans/tencent.py",
                run_name="__main__",
            )
        except SystemExit as e:
            assert e.code == "auth", e.code
        else:
            raise AssertionError("unexpected request")
    assert len(seen) == 1
