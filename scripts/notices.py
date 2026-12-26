"""Collect locked normal dependency notices at build time, without network access."""
import functools
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

VENDOR = Path("vendor/iced_winit/LICENSE")
RESOURCES = Path("PulseBar.app/Contents/Resources")
NOTICE = Path("ThirdPartyNotices")
ICED = NOTICE / "iced_winit" / "LICENSE"
CARGO = NOTICE / "Cargo.txt"
PATTERN = re.compile(r"^(licen[cs]e|unlicense|copying|notice|copyright|authors|ofl)([._-]|$)", re.I)


def content(path):
    data = path.read_bytes()
    if not data.strip():
        raise ValueError(f"Empty notice: {path}")
    return data


def inventory(target):
    args = ["cargo", "tree", "--locked", "--offline", "--target", target,
            "--workspace", "-e", "normal", "--prefix", "none", "--format", "{p}"]
    names = {tuple(line.split()[:2]) for line in subprocess.check_output(args).decode().splitlines() if line.strip()}
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--filter-platform", target]))
    texts = {}
    index = [f"PulseBar normal dependency notices for {target}", "Identical files share a SHA-256 reference."]
    found = False
    for pkg in sorted(metadata["packages"], key=lambda p: p["id"]):
        key = (pkg["name"], "v" + pkg["version"])
        if key not in names:
            continue
        names.remove(key)
        root = Path(pkg["manifest_path"]).parent
        if not pkg["source"]:
            if root == VENDOR.resolve().parent:
                found = True
                index.append(" ".join(key) + " MIT - see iced_winit/LICENSE (modified by PulseBar)")
            elif pkg["id"] not in metadata["workspace_members"]:
                raise ValueError(f"Unreviewed local dependency: {key}")
            continue
        index.append("\n" + " ".join(key) + " " + (pkg["license"] or "see license file"))
        files = {p for p in root.rglob("*") if PATTERN.match(p.name)
                 and p.suffix.lower() != ".rs" and p.is_file()}
        if pkg["license_file"]:
            files.add(root / pkg["license_file"])
        if not files:
            index.append("  No standalone file in crate. Authors: " + ", ".join(pkg["authors"]))
        for path in sorted(files):
            data = content(path)
            digest = hashlib.sha256(data).hexdigest()
            texts[digest] = data
            index.append(f"  {path.relative_to(root).as_posix()} {digest}")
    if names or not found:
        raise ValueError(f"Incomplete dependency inventory for {target}: {names}, vendor={found}")
    return "\n".join(index).encode() + b"".join(
        b"\n\n=== " + digest.encode() + b" ===\n" + data for digest, data in texts.items())


@functools.lru_cache(None)
def expected(target):
    result = {Path("LICENSE"): content(Path("LICENSE")), ICED: content(VENDOR), CARGO: inventory(target)}
    if result[ICED] == result[Path("LICENSE")]:
        raise ValueError("Project license substituted for iced_winit")
    if hashlib.sha256(result[ICED]).hexdigest() != "fc9086ba4eba4b77e4c603906362742bc3715ffa2c7810c6074fe7780d3a0398":
        raise ValueError("Review changed iced_winit license against upstream")
    for name in (
        "README.md", "clipboard-win-5.5.0-LICENSE", "lyon_geom-1.0.20-LICENSE-MIT",
        "mac-notification-sys-0.6.16-LICENSE-Apache", "mac-notification-sys-0.6.16-LICENSE-MIT",
        "objc2-0.5.3-LICENSE.txt", "objc2-0.6.5-LICENSE.md",
    ):
        result[NOTICE / "supplemental" / name] = content(Path("third-party") / name)
    if target.endswith("-apple-darwin"):
        result.update({RESOURCES / p: data for p, data in list(result.items())})
    return result


def verify(directory, target):
    for name, data in expected(target).items():
        path = directory / name
        if not path.is_file() or path.is_symlink() or path.read_bytes() != data:
            raise RuntimeError(f"Invalid license: {name}")


def stage(directory, target):
    for name, data in expected(target).items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    verify(directory, target)


if __name__ == "__main__":
    action, folder, triple = sys.argv[1:]
    {"stage": stage, "verify": verify}[action](Path(folder), triple)
