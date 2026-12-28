"""Fixed operation for an explicitly selected, temporary tccli profile."""

import json
import sys

try:
    import requests
    from tccli.action_caller import GenericActionCaller
    from tencentcloud.common.common_client import CommonClient
    from tencentcloud.common.credential import Credential
    from tencentcloud.common.profile.client_profile import ClientProfile
    from tencentcloud.common.profile.http_profile import HttpProfile
except ImportError:
    sys.exit("tc_sdk")

HOST = "hunyuan.tencentcloudapi.com"
VERSION = "2023-09-01"
REGION = "ap-guangzhou"


class LockedSession(requests.Session):
    def __init__(self):
        super().__init__()
        self.trust_env = False

    def send(self, request, **kwargs):
        if (
            request.method != "POST"
            or request.url != "https://" + HOST + "/"
            or request.headers.get("X-TC-Action") != "DescribePkg"
        ):
            raise ValueError()
        kwargs["allow_redirects"] = False
        response = super().send(request, **kwargs)
        if response.is_redirect:
            raise ValueError()
        return response


def query(name):
    # Use only the named profile. No refresh, implicit role, metadata or default chain.
    if (
        not name
        or not name[0].isalnum()
        or len(name) > 64
        or name.lower() == "default"
        or not name.isascii()
        or not name.replace("-", "").replace("_", "").isalnum()
    ):
        sys.exit("auth")
    params = GenericActionCaller("hunyuan", "DescribePkg").parse_global_arg(
        dict(
            profile=name,
            secretId=None,
            secretKey=None,
            token=None,
            region=REGION,
            service_version=VERSION,
            endpoint=HOST,
            waiter=None,
            use_cvm_role=False,
        )
    )
    if params["use_cvm_role"] or not all(
        params.get(k) for k in ("secretId", "secretKey", "token")
    ):
        sys.exit("auth")
    credential = Credential(params["secretId"], params["secretKey"], params["token"])
    http = HttpProfile(endpoint=HOST, reqTimeout=7, reqMethod="POST")
    client = CommonClient(
        "hunyuan", VERSION, credential, REGION, ClientProfile(httpProfile=http)
    )
    return client.call_json("DescribePkg", {})


if __name__ == "__main__":
    requests.Session = LockedSession
    try:
        print(json.dumps(query(sys.argv[1])))
    except Exception as exc:
        code = str(getattr(exc, "code", "")).lower()
        if "limit" in code or "throttl" in code:
            sys.exit("429")
        if (
            "auth" in code
            or "credential" in code
            or type(exc).__name__ == "ConfigurationError"
        ):
            sys.exit("auth")
        sys.exit("query_failed")
