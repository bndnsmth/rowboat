"""Opt-in libpq 17+ check. Default: system pg_config; --bundled .deps/drivers
uses staged archives (set CC and LDFLAGS for a bitcode-compatible linker).
Requires rowboatctl and the disposable server described in pg-fixture.py.
"""
import argparse
import os
from pathlib import Path
import runpy
import shlex
import subprocess as sp
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def build(binary, drivers):
    if drivers:
        lib = drivers / "lib"
        flags = ["-I", drivers / "include", lib / "libpq.a", lib / "libsqlite3.a",
                 "-liconv" if sys.platform == "darwin" else "-ldl", "-lm", "-pthread"]
    else:
        pg = os.environ.get("PG_CONFIG", "pg_config")
        include = sp.check_output([pg, "--includedir"], text=True).strip()
        lib = sp.check_output([pg, "--libdir"], text=True).strip()
        flags = ["-I", include, "-L", lib, "-lpq", "-lsqlite3"]
    sp.run([*shlex.split(os.environ.get("CC", "cc")), f"-DEXPECT_BUNDLED={int(bool(drivers))}",
            HERE / "pg-rows-probe.c", ROOT / "native/bridge.c", *flags,
            *shlex.split(os.environ.get("LDFLAGS", "")), "-o", binary], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ctl", type=Path, default=os.environ.get("ROWBOAT_TEST_CTL", ROOT / "bin/rowboatctl"))
    parser.add_argument("--bundled", type=Path, metavar="DRIVERS")
    args = parser.parse_args()
    postgres = runpy.run_path(str(HERE / "pg-fixture.py"))["postgres"]
    with tempfile.TemporaryDirectory(prefix="rowboat-rows-") as tmp:
        binary = Path(tmp) / "probe"
        build(binary, args.bundled)
        with postgres(tmp, args.ctl) as (endpoint, password):
            host, port = endpoint.split(":")
            if host != "127.0.0.1" or not 1024 <= int(port) < 65536:
                raise ValueError("Expected disposable loopback fixture")
            env = dict(PATH=os.environ["PATH"], HOME=tmp, ROWBOAT_DATA_DIR=tmp)
            url = f"postgres://postgres@{endpoint}/workbench?sslmode=disable"
            # Many tiny, adjacent rows; no dependency on exact packet boundaries.
            sql = "CREATE TABLE row_probe AS SELECT generate_series(1,97) AS i"
            sp.run([args.ctl, "--url", url, "query", "--sql", sql], check=True,
                   env=dict(env, ROWBOAT_PASSWORD=password), timeout=15, stdout=sp.DEVNULL)
            sp.run([binary], check=True, env=dict(env, PGPORT=port, PGPASSWORD=password), timeout=15)


if __name__ == "__main__":
    main()
