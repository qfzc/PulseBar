"""ABBA macOS window retention probe. Supply two --probe capable builds."""
import argparse
import subprocess
import statistics
import time
from measure import process, wait_for, send


def snapshot(app, count):
    time.sleep(1)
    rss = []
    for _ in range(5):
        rss.append(int(subprocess.check_output(["ps", "-p", str(app.pid), "-o", "rss="])))
        time.sleep(.1)
    vm = subprocess.check_output(["vmmap", "-summary", str(app.pid)], text=True)
    totals = [line.split() for line in vm.splitlines() if line.startswith("TOTAL ")]
    shared = next(line.split()[2] for line in vm.splitlines() if line.startswith("__TEXT "))
    print(count, statistics.median(rss), totals[0][3], totals[-1][6],
          totals[-1][5], shared, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("a")
    parser.add_argument("b")
    args = parser.parse_args()
    print("cycles rss_KiB dirty malloc_bytes allocations mapped_text")
    for binary in [args.a, args.b, args.b, args.a]:
        print(binary, flush=True)
        with process(["--pin"], binary=binary) as (app, log, _):
            wait_for(app, log, "Snapshot open=false", 2)
            snapshot(app, 0)
            for n in range(1, 31):
                send(app, "toggle")
                wait_for(app, log, "Panel visible=true", n)
                time.sleep(.32)
                send(app, "hide")
                wait_for(app, log, "Closed", n)
                time.sleep(.15)
                if n in (1, 5, 10, 20, 30):
                    snapshot(app, n)
