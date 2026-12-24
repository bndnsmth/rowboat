#!/usr/bin/env python3
"""Run independent native suites with private displays, databases and logs."""
import argparse
import concurrent.futures
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
SUITES = {p.name.removesuffix("-tests.py"): [p] for p in sorted(HERE.glob("*-tests.py"))
          if p.name not in ("native-tests.py", "schema-tests.py")}
for engine in ("sqlite", "postgres"):
    SUITES["schema-" + engine] = [HERE / "schema-tests.py", "--engine", engine]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suites", nargs="*", help="space-separated suite names; defaults to all")
    parser.add_argument("-j", "--jobs", type=int, default=2, choices=range(1, 7))
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--output", type=Path, help="directory for logs, captures and report.json")
    options = parser.parse_args()
    if options.list:
        print(*SUITES, sep="\n")
        return 0
    names = list(dict.fromkeys(options.suites or SUITES))
    unknown = set(names) - SUITES.keys()
    if unknown:
        parser.error("unknown suites: " + ", ".join(sorted(unknown)))
    if not __debug__:
        parser.error("native checks require Python assertions")
    root = (options.output or Path(tempfile.mkdtemp(prefix="rowboat-native-"))).resolve()
    root.mkdir(mode=0o700, parents=True, exist_ok=True)
    print("Native test output:", root, flush=True)

    def run(name):
        env = dict(os.environ, ROWBOAT_TEST_OUT=str(root / name))
        log = root / (name + ".log")
        started = time.monotonic()
        with log.open("w") as output:
            result = subprocess.run([sys.executable, "-u", *SUITES[name]], cwd=HERE.parent,
                                    env=env, stdout=output, stderr=subprocess.STDOUT)
        return dict(name=name, seconds=round(time.monotonic() - started, 2),
                    status=result.returncode, log=log.name)

    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=options.jobs) as pool:
        futures = [pool.submit(run, name) for name in names]
        for future in concurrent.futures.as_completed(futures):
            result = future.result()
            results.append(result)
            label = "FAIL" if result["status"] else "PASS"
            print(label, result["name"], f"({result['seconds']} s)", flush=True)
            (root / "report.json").write_text(json.dumps(results, indent=2) + "\n")
    failed = [r["name"] for r in results if r["status"]]
    print(f"{len(names) - len(failed)}/{len(names)} passed.", *failed)
    return int(bool(failed))


if __name__ == "__main__":
    sys.exit(main())
