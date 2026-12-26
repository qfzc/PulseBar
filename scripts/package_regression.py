"""Negative checks: python3 scripts/package_regression.py package/*.zip"""
from pathlib import Path
import subprocess as sp
import sys
import tempfile

import notices
from package import EXECUTABLE, TARGETS, run, verify_files


def check(archive):
    arch = archive.stem.split("-")[-1]
    other, = set(TARGETS.values()) - {arch}
    with tempfile.TemporaryDirectory() as tmp:
        run("ditto", "-x", "-k", archive, tmp)
        directory = Path(tmp) / archive.stem
        verify_files(directory, arch)

        def reject(expected, error, reason):
            try:
                verify_files(directory, expected)
            except error as exc:
                if reason not in str(exc):
                    raise
            else:
                raise AssertionError(f"Accepted invalid package: {reason}")

        reject(other, RuntimeError, f"expected {other}")
        for name in (EXECUTABLE, "pulsebar", "examples/clock"):
            path = directory / name
            path.chmod(0o644)
            reject(arch, RuntimeError, f"non-executable file: {path}")
            path.chmod(0o755)
        for root in (Path("."), notices.RESOURCES):
            for name in (Path("LICENSE"), notices.ICED, notices.CARGO):
                path = directory / root / name
                original = path.read_bytes()
                reason = f"Invalid license: {root / name}"
                path.unlink()
                reject(arch, RuntimeError, reason)
                path.write_bytes(b"")
                reject(arch, RuntimeError, reason)
                path.write_bytes((notices.VENDOR if name == Path("LICENSE") else Path("LICENSE")).read_bytes())
                reject(arch, RuntimeError, reason)
                path.write_bytes(original)
        verify_files(directory, arch)
        print(arch, "rejected missing, empty and substituted notices at root and inside app")
        cli = directory / "pulsebar"
        original = cli.read_bytes()
        run("codesign", "--remove-signature", cli)
        reject(arch, sp.CalledProcessError, "codesign")
        cli.write_bytes(original)
        verify_files(directory, arch)
        run("codesign", "--remove-signature", directory / "PulseBar.app")
        reject(arch, sp.CalledProcessError, "codesign")
        print(arch, "rejected wrong architecture, missing execute bits and unsigned CLI/app")


if __name__ == "__main__":
    if not sys.argv[1:]:
        sys.exit(__doc__)
    for filename in sys.argv[1:]:
        check(Path(filename))
