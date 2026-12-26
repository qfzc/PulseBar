"""Run the two release executables without pinning or altering system focus."""
from contextlib import ExitStack
from pathlib import Path
from tempfile import TemporaryDirectory
from measure import process, wait_for
from window_check import compile_probe, window_id
import argparse
import time

parser = argparse.ArgumentParser()
parser.add_argument("--arm", default="target/release/pulsebar-desktop")
parser.add_argument("--intel", default="target/x86_64-apple-darwin/release/pulsebar-desktop")
args = parser.parse_args()
binaries = {"arm": args.arm, "intel": args.intel}
with TemporaryDirectory() as tmp:
    probe = compile_probe(Path(tmp))
    for group in [("arm",), ("intel",)]*3 + [("arm","intel"), ("intel","arm")]*2:
        with ExitStack() as stack:
            runs = [(name, *stack.enter_context(process(["--show"], binary=binaries[name]))) for name in group]
            for name, app, log, start in runs:
                wait_for(app, log, "Panel visible=true", timeout=25)
            time.sleep(1.6)
            for name, app, log, start in runs:
                trace = [v for v in log.read_text().splitlines() if v in ("Blur","Focus","Closed","Canvas draw")]
                print("serial" if len(group)==1 else "parallel", name,
                      "visible" if window_id(probe,app) else "hidden",
                      "draws", trace.count("Canvas draw"),
                      " ".join(v for v in trace if v!="Canvas draw"), flush=True)
