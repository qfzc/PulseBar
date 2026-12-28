"""Package and verify prebuilt macOS binaries locally. Run on Apple Silicon with Rosetta."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess as sp
import tempfile
import time
import zipfile

import notices
from measure import process, send, wait_for
from window_check import compile_probe, capture

TARGETS = {"aarch64-apple-darwin": "arm64", "x86_64-apple-darwin": "x86_64"}
TRIPLES = {arch: triple for triple, arch in TARGETS.items()}
EXECUTABLE = Path("PulseBar.app/Contents/MacOS/pulsebar-desktop")
version = plistlib.loads(Path("apps/desktop/Info.plist").read_bytes())["CFBundleShortVersionString"]


def run(*cmd):
    sp.run(cmd, check=True)


def package(root, arch, binaries, out, probe=None):
    folder = f"PulseBar-{version}-macOS-{arch}"
    stage = root / folder
    app = stage / "PulseBar.app"
    (stage / EXECUTABLE).parent.mkdir(parents=True)
    shutil.copyfile("apps/desktop/Info.plist", app / "Contents/Info.plist")
    for source, dest in [(binaries / "pulsebar-desktop", stage / EXECUTABLE),
                         (binaries / "pulsebar", stage / "pulsebar")]:
        shutil.copyfile(source, dest)
        dest.chmod(0o755)
    for doc in ("TRY.md", "README.md", "README.zh-CN.md", "ACCEPTANCE.md", "examples/config.toml"):
        shutil.copyfile(doc, stage / Path(doc).name)
    (stage / "examples").mkdir()
    for name in ("config.toml", "clock"):
        shutil.copy2(Path("examples") / name, stage / "examples" / name)
    (stage/"docs/images").mkdir(parents=True)
    for doc in ("subscriptions.md", "coding-plans.md", "images/overview-dark.png", "images/overview-light.png"):
        shutil.copyfile(Path("docs") / doc, stage / "docs" / doc)
    notices.stage(stage, TRIPLES[arch])
    run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
    run("codesign", "--force", "--sign", "-", "--timestamp=none",
        "--identifier", "org.pulsebar.cli", stage / "pulsebar")
    archive = root / (folder + ".zip")
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as z:
        for f in sorted(stage.rglob("*")):
            if f.is_file():
                entry = zipfile.ZipInfo(f.relative_to(root).as_posix(), (2026, 1, 1, 0, 0, 0))
                entry.create_system = 3
                entry.external_attr = (0o100755 if os.access(f, os.X_OK) else 0o100644) << 16
                z.writestr(entry, f.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    extracted = root / ("verify-" + arch)
    run("ditto", "-x", "-k", archive, extracted)
    directory = extracted / folder
    verify_files(directory, arch)
    smoke_test(directory, extracted / "isolated", arch, probe, out / "evidence")
    sha = hashlib.sha256(archive.read_bytes()).hexdigest()
    print(arch, "desktop", (directory / EXECUTABLE).stat().st_size, "CLI",
          (directory / "pulsebar").stat().st_size, "zip", archive.stat().st_size,
          "verified ad hoc signatures, panel and CLI", sha, flush=True)
    shutil.copyfile(archive, out / archive.name)
    return f"{sha}  {archive.name}\n"


def verify_files(directory, arch):
    for name in [EXECUTABLE, "pulsebar", "examples/clock"]:
        path = directory / name
        if not path.is_file() or not os.access(path, os.X_OK):
            raise RuntimeError(f"Missing or non-executable file: {path}")
    for binary in [directory / EXECUTABLE, directory / "pulsebar"]:
        actual = sp.check_output(["lipo", "-archs", binary], text=True).strip()
        if actual != arch:
            raise RuntimeError(f"{binary}: expected {arch}, got {actual}")
    notices.verify(directory, TRIPLES[arch])
    for path in [directory / "PulseBar.app", directory / "pulsebar"]:
        run("codesign", "--verify", "--strict", "--deep", path)
        details = sp.check_output(["codesign", "-dv", "--verbose=4", path],
                                  stderr=sp.STDOUT, text=True)
        if "Signature=adhoc" not in details.splitlines():
            raise RuntimeError(f"Expected ad hoc signature: {path}")


def smoke_test(directory, home, arch, probe, evidence):
    home.mkdir()
    hardware=(directory/"config.toml").read_text().replace("disabled = []",'disabled = ["codex-subscription","claude-subscription","antigravity-subscription","antigravity-subscription-b"]')
    if not all(n in hardware for n in ("codex-subscription","claude-subscription")):
        raise RuntimeError("Subscription isolation failed")
    (home/"config.toml").write_text(hardware)
    env = dict(os.environ, PULSEBAR_HOME=str(home))
    for binary in [directory / EXECUTABLE, directory / "pulsebar"]:
        reported = sp.check_output([binary, "--version"], text=True, env=env, timeout=10).strip()
        if reported != f"{binary.name} {version}":
            raise RuntimeError(f"Version mismatch for {binary.name}")
        print(arch, reported, "matches bundle version", flush=True)
    result = sp.run([directory / "pulsebar", "status", "--json"], capture_output=True,
                    env=env, check=True, timeout=15)
    if result.stderr or {x["id"] for x in json.loads(result.stdout)} != {"sys-core", "gpu-local"}:
        raise RuntimeError("Unexpected CLI status output")
    with process(["--show", "--pin", "--temporary-credentials"], hardware,
                 directory / EXECUTABLE) as (child, log, _):
        wait_for(child, log, "Panel visible=true activationPolicy=1", timeout=25)
        wait_for(child, log, "Canvas draw", timeout=25)
        if probe is None:
            return
        capture(probe, child, evidence / f"{arch}-default.png")
        send(child, "settings")
        time.sleep(.5)
        capture(probe, child, evidence / f"{arch}-settings.png")
        send(child, "solid")
        wait_for(child, log, "Glass false", timeout=15)
        capture(probe, child, evidence / f"{arch}-solid.png")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", choices=TARGETS,
                        help="Package one CI target without screen capture")
    parser.add_argument("--arm", type=Path, default=Path("target/release"))
    parser.add_argument("--intel", type=Path, default=Path("target/x86_64-apple-darwin/release"))
    parser.add_argument("--output", type=Path, default=Path("dist/local-trial") / version)
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        if args.target:
            builds = [(TARGETS[args.target], Path("target") / args.target / "release")]
            probe = None
        else:
            builds = [("arm64", args.arm), ("x86_64", args.intel)]
            probe = compile_probe(root)
            (out / "evidence").mkdir(exist_ok=True)
        sums = [package(root, arch, binaries, out, probe) for arch, binaries in builds]
    (out / "SHA256SUMS").write_text("".join(sums))
    for doc in ["ACCEPTANCE.md", "TRY.md"]:
        shutil.copyfile(doc, out / doc)
    sp.run(["shasum", "-a", "256", "-c", "SHA256SUMS"], cwd=out, check=True)


if __name__ == "__main__":
    main()
