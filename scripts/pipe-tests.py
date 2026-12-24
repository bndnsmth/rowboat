#!/usr/bin/env python3
"""A disconnected reader interrupts work. A valid device or regular file stays usable."""
import json
import os
from pathlib import Path
import select
import socket
import subprocess as sp
import tempfile

CTL = Path(os.environ.get("ROWBOAT_TEST_CTL", Path(__file__).resolve().parents[1] / "bin/rowboatctl")).resolve()


def run(root):
    env = dict(PATH=os.environ["PATH"], HOME=str(root), ROWBOAT_DATA_DIR=str(root / "state"))
    db = [CTL, "--database-file", root / "fixture.sqlite"]
    sp.run([*db, "--create", "query", "--sql", "CREATE TABLE sentinel(id INTEGER)"],
           env=env, check=True, capture_output=True, timeout=10)
    prefix = "WITH RECURSIVE n(i) AS (VALUES(0) UNION ALL SELECT i+1 FROM n WHERE i<"
    finite = prefix + "250000) SELECT max(i) AS value FROM n"
    args = [*db, "query", "--sql", finite, "--timeout", "10s", "--format", "json"]
    with open(os.devnull, "wb") as null, tempfile.TemporaryFile(dir=root) as regular:
        for sink in (null, regular):
            sp.run(args, env=env, stdout=sink, stderr=sp.PIPE, check=True, timeout=15)
        regular.seek(0)
        assert json.load(regular) == [{"value": "250000"}]
    # Wait until execution starts, close the reader during a long aggregate,
    # and require output_error (1), not a deadline (124) or a signal.
    sql = "SELECT 1; " + prefix + "200000000) SELECT max(i) FROM n; INSERT INTO sentinel VALUES(1)"
    for channel in ("pipe", "socket"):
        if channel == "pipe":
            reader, writer = os.pipe()
        else:
            pair = socket.socketpair()
            reader, writer = (s.detach() for s in pair)
        try:
            proc = sp.Popen([*db, "query-stream", "--sql", sql, "--timeout", "8s"],
                            env=env, stdout=writer, stderr=sp.PIPE)
        finally:
            os.close(writer)
        try:
            try:
                buf = b""
                while b'"result_end"' not in buf:
                    assert select.select([reader], [], [], 5)[0], "First statement did not finish"
                    piece = os.read(reader, 8192)
                    assert piece and len(buf) < 65536
                    buf += piece
            finally:
                os.close(reader)
            _, err = proc.communicate(timeout=5)
            assert proc.returncode == 1 and b"Standard output closed" in err, (channel, proc.returncode, err)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
    out = sp.check_output([*db, "query", "--sql", "SELECT count(*) AS n FROM sentinel", "--format", "json"],
                          env=env, timeout=10, stderr=sp.PIPE)
    assert json.loads(out) == [{"n": "0"}]
    print("CLI: regular file and /dev/null accepted; disconnected pipe and socket cancelled before next statement")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Python assertions are required")
    with tempfile.TemporaryDirectory(prefix="rowboat-pipe-") as directory:
        run(Path(directory))
