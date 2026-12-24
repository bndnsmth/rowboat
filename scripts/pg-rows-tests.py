#!/usr/bin/env python3
"""PostgreSQL query-stream row delivery on a disposable PostgreSQL 18 fixture."""
import json
import os
from pathlib import Path
import runpy
import select
import signal
import subprocess as sp
import tempfile
import threading
import time

here = Path(__file__).resolve().parent
fixture = runpy.run_path(str(here / "pg-fixture.py"))
postgres, ReplyFault = fixture["postgres"], fixture["ReplyFault"]
ctl = Path(os.environ.get("ROWBOAT_TEST_CTL", here.parent / "bin/rowboatctl")).resolve()


class Gate(ReplyFault):
    """Send three adjacent rows and a prefix of the fourth in one write."""

    def __init__(self, endpoint, prefix):
        super().__init__(endpoint)
        self.prefix = prefix
        self.ready = threading.Event()
        self.release = threading.Event()
        self.expired = threading.Event()
        self.pending = bytearray()
        self.count = 0

    def send_reply(self, client, header, body):
        if header[:1] != b"D" or self.ready.is_set():
            return super().send_reply(client, header, body)
        self.count += 1
        if self.count < 4:
            self.pending.extend(header + body)
            return
        frame = header + body
        assert self.prefix < len(frame)
        client.sendall(self.pending + frame[:self.prefix])
        self.ready.set()
        if not self.release.wait(10):
            self.expired.set()
            return
        client.sendall(frame[self.prefix:])


class CancelGate(Gate):
    """Keep the fourth row incomplete until libpq opens its cancel socket."""

    def __init__(self, endpoint):
        super().__init__(endpoint, 13)
        self.cancelled = threading.Event()

    def replies(self, client):
        if self.ready.is_set():
            self.release.set()
        super().replies(client)

    def send_reply(self, client, header, body):
        if header[:1] == b"E" and b"\0C57014\0" in body:
            self.cancelled.set()
        super().send_reply(client, header, body)


class BrokenTail(ReplyFault):
    """Keep three complete rows adjacent to a failed fourth row or missing tag."""

    def __init__(self, endpoint, fault):
        super().__init__(endpoint)
        self.fault = fault
        self.pending = bytearray()
        self.count = 0
        self.changed = False

    def send_reply(self, client, header, body):
        if header[:1] == b"D":
            self.count += 1
            if self.count <= 3:
                self.pending.extend(header + body)
                return
            assert self.count == 4
            self.changed = True
            if self.fault == "disconnect":
                client.sendall(self.pending)
                raise EOFError
            if self.fault == "field count":
                body = b"\0\2" + body[2:]
            elif self.fault == "field length":
                body = body[:2] + (0).to_bytes(4, "big") + body[6:]
            else:
                assert self.fault == "missing tag"
            client.sendall(self.pending + header + body)
            return
        if self.fault == "missing tag" and header[:1] == b"C" and body == b"SELECT 4\0":
            return
        super().send_reply(client, header, body)


def text(value):
    return {"Text": str(value)}


def numbers(n):
    return [[text(i)] for i in range(1, n + 1)]


def check(events, results, batch, limit=10000, error=False, cancel=False):
    """Match each schema, contiguous row prefix, counts, and sole terminal frame."""
    stream = iter(events)
    for index, (names, rows, affected) in enumerate(results):
        schema = next(stream)
        assert schema["event"] == "schema" and schema["result_index"] == index, schema
        assert schema["metadata_complete"] is (names is not None), schema
        assert [c["name"] for c in schema["columns"]] == (names or []), schema
        emitted = 0
        event = next(stream)
        while event["event"] == "rows":
            assert event["result_index"] == index and 0 < len(event["rows"]) <= batch, index
            for row in event["rows"]:
                assert emitted < min(limit, len(rows)), (index, "extra row", emitted)
                assert row == rows[emitted], (index, emitted, str(row)[:120], str(rows[emitted])[:120])
                emitted += 1
            event = next(stream)
        assert emitted == min(limit, len(rows)), (index, emitted, len(rows), event)
        if (error or cancel) and index == len(results) - 1:
            assert event["event"] == "error" and event["cancelled"] is cancel, event
            if cancel:
                assert event["code"] == "cancelled", event
            else:
                assert event["code"] == "query_error" and "division by zero" in event["message"], event
            break
        assert event["event"] == "result_end" and event["result_index"] == index, event
        assert event["rows_seen"] == len(rows) and event["rows_emitted"] == emitted, event
        assert event["rows_affected"] == affected and event["truncated"] is (emitted < len(rows)), event
    else:
        event = next(stream)
        assert event["event"] == "complete" and event["result_count"] == len(results), event
    assert next(stream, None) is None, "unexpected frame after terminal event"


def progress(proc, expected, batch=1):
    # Avoid buffered readline: a partial line must never defeat the deadline.
    deadline = time.monotonic() + 4
    data = bytearray()
    groups = [expected[i:i + batch] for i in range(0, len(expected), batch)]
    while data.count(b"\n") < 1 + len(groups):
        left = deadline - time.monotonic()
        assert left > 0 and select.select([proc.stdout], [], [], left)[0], (
            "stalled before next DataRow", data[:180])
        part = os.read(proc.stdout.fileno(), 65536)
        assert part, ("early EOF", data[:180])
        data.extend(part)
    lines = data.split(b"\n")
    assert json.loads(lines[0])["event"] == "schema"
    for i, group in enumerate(groups, 1):
        assert json.loads(lines[i]) == {"event": "rows", "result_index": 0, "rows": group}, i
    return data


def exercise(root, endpoint, password):
    env = dict(PATH=os.environ["PATH"], HOME=root, ROWBOAT_DATA_DIR=root, ROWBOAT_PASSWORD=password,
               DBUS_SESSION_BUS_ADDRESS=f"unix:path={root}/no-bus", LANG="C.UTF-8")

    def target(addr):
        return [ctl, "--url", f"postgres://postgres@{addr}/workbench?sslmode=disable"]

    def fail_after_prefix(ro, fault):
        gate = BrokenTail(endpoint, fault)
        with gate.serve() as port:
            args = [*target(f"127.0.0.1:{port}"), *(["--read-only"] if ro else []),
                    "query-stream", "--sql", "SELECT i FROM generate_series(1,4) i", "--batch-rows", "193"]
            proc = sp.run(args, env=env, capture_output=True, timeout=8)
        events = [json.loads(line) for line in proc.stdout.splitlines()]
        assert gate.changed and gate.count == 4 and password.encode() not in proc.stdout + proc.stderr
        assert proc.returncode == 1, (fault, ro, proc.returncode, events)
        assert [e["event"] for e in events] == ["schema", "rows", "error"], (fault, ro, events)
        assert events[1]["rows"] == numbers(4 if fault == "missing tag" else 3), (fault, ro, events)
        assert not events[-1]["cancelled"] and events[-1]["message"].strip()

    def run(sql, results, batch, *, ro=False, limit=10000, error=False, addr=endpoint, gate=None, pause=False):
        cancel = isinstance(gate, CancelGate)
        args = [*target(addr), *(["--read-only"] if ro else []), "query-stream", "--sql", sql,
                "--batch-rows", str(batch), "--limit", str(limit)]
        with sp.Popen(args, env=env, stdout=sp.PIPE, stderr=sp.PIPE) as proc:
            prefix = b""
            try:
                if gate:
                    assert gate.ready.wait(4), ("fourth DataRow never arrived", gate.count)
                    prefix = progress(proc, results[0][1][:3], batch)
                    assert not gate.expired.is_set() and prefix.endswith(b"\n")
                    assert prefix.count(b"\n") == (4 if batch == 1 else 2)
                    if not cancel:
                        gate.release.set()
                if pause:
                    prefix = progress(proc, results[0][1][:1])
                if pause or cancel:
                    # Prove the backend is still sleeping after the row became visible.
                    probe = ("SELECT count(*) AS n FROM pg_stat_activity WHERE datname=current_database() "
                             "AND pid<>pg_backend_pid() AND wait_event='PgSleep'")
                    result = sp.run([*target(endpoint), "query", "--format", "json-envelope", "--sql", probe],
                                    env=env, capture_output=True, check=True, timeout=4)
                    assert json.loads(result.stdout)["results"][0]["rows"] == [["1"]], "late first row"
                if cancel:
                    proc.send_signal(signal.SIGINT)
                out, err = proc.communicate(timeout=6 if cancel else 12)
            finally:
                if gate:
                    gate.release.set()
                if proc.poll() is None:
                    proc.kill()
                    proc.communicate()
        out = prefix + out
        assert password.encode() not in out + err
        assert proc.returncode == (130 if cancel else int(error)), (sql[:100], proc.returncode, err[:250])
        if cancel:
            assert gate.accepted == 2 and gate.cancelled.is_set() and not gate.expired.is_set()
        assert out.endswith(b"\n")
        check([json.loads(line) for line in out.splitlines()], results, batch, limit, error, cancel)

    for ro in (False, True):
        for fault in ("field count", "field length", "disconnect", "missing tag"):
            fail_after_prefix(ro, fault)
        for batch in (1, 193):  # immediate delivery and underfilled timer flush
            for size in (0, 3, 13):  # no next frame, incomplete header, incomplete body
                gate = Gate(endpoint, size)
                with gate.serve() as port:
                    run("SELECT i+1000 AS delivery_probe FROM generate_series(1,6) i",
                        [(["delivery_probe"], [[text(i)] for i in range(1001, 1007)], 6)], batch,
                        ro=ro, addr=f"127.0.0.1:{port}", gate=gate)

        # A large fifth row flushes the first four before the backend sleeps.
        gate = CancelGate(endpoint)
        with gate.serve() as port:
            run("SELECT i, CASE WHEN i=5 THEN repeat('x',100000) WHEN i=6 THEN pg_sleep(30)::text "
                "ELSE '' END AS v FROM generate_series(1,7) i",
                [(["i", "v"], [[text(i), text("")] for i in range(1, 4)], None)], 1,
                ro=ro, addr=f"127.0.0.1:{port}", gate=gate)
    print("PostgreSQL: malformed or partial rows, missing completion, disconnect and SIGINT preserve the prefix")

    # PostgreSQL buffers small replies. A large second row forces the first
    # one onto the wire before the third row's expression pauses execution.
    run("SELECT i, CASE WHEN i=2 THEN repeat('λ',50000) WHEN i=3 THEN pg_sleep(3)::text "
        "ELSE '' END AS v FROM generate_series(1,3) i",
        [(["i", "v"], [[text(1), text("")], [text(2), text("λ" * 50000)], [text(3), text("")]], 3)],
        1, pause=True)
    print("PostgreSQL: progress before held frames, partial frames and backend wakeup passed")

    for ro in (False, True):
        empty = ["empty"] if ro else None
        for batch in (1, 7, 193, 4096):
            run("SELECT 1 AS empty WHERE false; SELECT i FROM generate_series(1,5021) i; "
                "SELECT 2 AS empty LIMIT 0; SELECT 42 AS tail",
                [(empty, [], 0), (["i"], numbers(5021), 5021), (empty, [], 0), (["tail"], [[text(42)]], 1)],
                batch, ro=ro)
            # A real ErrorResponse follows already emitted DataRows in the same
            # statement. Even a pending, underfilled output batch must survive.
            run("SELECT 9 AS kept; SELECT i, 1/(318-i) AS v FROM generate_series(1,400) i; SELECT 99",
                [(["kept"], [[text(9)]], 1),
                 (["i", "v"], [[text(i), text(1 // (318-i))] for i in range(1, 318)], None)],
                batch, ro=ro, error=True)
        for limit in (0, 17, 513):
            run("SELECT i FROM generate_series(1,513) i; SELECT i FROM generate_series(1,17) i",
                [(["i"], numbers(513), 513), (["i"], numbers(17), 17)], 11, ro=ro, limit=limit)

        cols = [f"v{j}" for j in range(129)]
        run("SELECT " + ",".join(f"i+{j} AS {name}" for j, name in enumerate(cols)) +
            " FROM generate_series(1,79) i",
            [(cols, [[text(i+j) for j in range(len(cols))] for i in range(1, 80)], 79)], 19, ro=ro)
        run("SELECT i, CASE WHEN i%2=0 THEN repeat('λ雪🛶',30000)||i END AS s, "
            "CASE i%3 WHEN 1 THEN decode('00ff805c','hex') WHEN 2 THEN ''::bytea END AS b "
            "FROM generate_series(1,13) i",
            [(["i", "s", "b"], [[text(i), "Null" if i % 2 else text("λ雪🛶" * 30000 + str(i)),
                                  ["Null", {"Binary": [0, 255, 128, 92]}, {"Binary": []}][i % 3]]
                                 for i in range(1, 14)], 13)], 31, ro=ro)

    run("CREATE TEMP TABLE m(i int); INSERT INTO m SELECT generate_series(1,733) RETURNING i; "
        "UPDATE m SET i=i+1 WHERE false RETURNING i; UPDATE m SET i=i+1; "
        "DELETE FROM m RETURNING 7 AS marker; SELECT count(*) AS remaining FROM m",
        [(None, [], 0), (["i"], numbers(733), 733), (None, [], 0), (None, [], 733),
         (["marker"], [[text(7)]] * 733, 733), (["remaining"], [[text(0)]], 1)], 23)
    print("PostgreSQL: mixed results, server errors, batches, caps, wide rows, UTF-8, NULL, bytea and RETURNING passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="rowboat-rows-") as root, postgres(root, ctl) as server:
        exercise(root, *server)
