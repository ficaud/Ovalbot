"""Run prebuilt Linux release examples serially and report per-process resources."""
import os
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
base = Path(sys.argv[1]).resolve()
assert (base / "examples/pipeline.rs").read_bytes() == (root / "examples/pipeline.rs").read_bytes()
for delay, count in [(0, 100), (10, 100), (50, 10), (100, 5), (200, 5)]:
    for cwd, mode in [(base, "serial"), (root, "pairs")]:
        print(mode, delay, count, flush=True)
        env = dict(os.environ, NO_PROXY="127.0.0.1", no_proxy="127.0.0.1")
        env.pop("CHECKOUT_DUMP_DIR", None)
        with subprocess.Popen(["target/release/examples/pipeline", mode, str(delay), str(count)],
                              cwd=cwd, env=env) as child:
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
            if child.returncode:
                raise SystemExit(child.returncode)
        print(f"CPU {usage.ru_utime + usage.ru_stime:.3f}s RSS {usage.ru_maxrss} KiB", flush=True)
