#!/usr/bin/env python3
"""Exercise PostgreSQL read setup, inspection and cancellation on a private fixture."""
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import tempfile

here = Path(__file__).resolve().parent
fixture = runpy.run_path(str(here / "pg-fixture.py"))
postgres, ReplyFault = fixture["postgres"], fixture["ReplyFault"]
ctl = Path(os.environ.get("ROWBOAT_TEST_CTL", here.parent / "bin/rowboatctl")).resolve()


class ReadReplies(ReplyFault):
    def __init__(self, endpoint, at=None, fault="omit"):
        super().__init__(endpoint)
        self.at = at
        self.fault = fault
        self.changed = False
        self.description = False
        self.tags = []

    def command_tag(self, body):
        self.tags.append(bytes(body))
        if len(self.tags) == self.at and self.fault in ("omit", "replace", "count"):
            self.changed = True
            if self.fault == "count":
                assert body == b"SELECT 1\0"
                return b"SELECT 2\0"
            if self.fault == "omit":
                return None
            return b"RELEASE\0" if body == b"SAVEPOINT\0" else b"SAVEPOINT\0"
        return body

    def send_reply(self, client, header, body):
        if len(self.tags) == self.at and not self.changed:
            if header[:1] == b"T":
                self.description = True
            if header[:1] == b"Z" and self.description and self.fault == "inspection":
                assert body == b"T"
                self.changed = True
                body = b"I"
            if header[:1] == b"C" and self.fault == "duplicate":
                self.changed = True
                client.sendall(header + body)
            if header[:1] == b"Z" and self.fault in ("idle", "active", "invalid"):
                changed = {"idle": b"I", "active": b"T", "invalid": b"?"}[self.fault]
                assert body != changed
                self.changed = True
                body = changed
            if header[:1] == b"D" and self.fault == "setting":
                # The fixed SELECT returns two fields, "on" and "hex".
                assert body.endswith(b"hex")
                self.changed = True
                body = body[:-3] + b"bad"
        super().send_reply(client, header, body)

    def replies(self, client):
        # Release the held RowDescription only when libpq opens its separate
        # cancel connection. The original ticket must never reach Execute.
        if self.catalog_seen.is_set():
            self.release_catalog.set()
        super().replies(client)


def exercise(root, endpoint, password):
    env = dict(PATH=os.environ["PATH"], HOME=root, ROWBOAT_DATA_DIR=root, ROWBOAT_PASSWORD=password,
               DBUS_SESSION_BUS_ADDRESS=f"unix:path={root}/no-bus", LANG="C.UTF-8")

    def invoke(args, *, at=None, fault="omit", status=0, hold_description=False):
        proxy = ReadReplies(endpoint, at, fault)
        if hold_description:
            proxy.hold_catalog.set()
        with proxy.serve() as port:
            url = f"postgres://postgres@127.0.0.1:{port}/workbench?sslmode=disable"
            result = sp.run([ctl, "--url", url, *args], env=env, capture_output=True, timeout=8)
        assert password.encode() not in result.stdout + result.stderr
        assert result.returncode == status, (args, at, fault, result.returncode, result.stdout[:250], proxy.tags)
        assert proxy.changed == (at is not None), (args, at, fault, proxy.tags)
        if hold_description:
            assert proxy.catalog_seen.is_set() and proxy.accepted == 2
        return result.stdout, proxy.tags

    def stream(sql, *, timeout="3s", **kwargs):
        data, tags = invoke(["--read-only", "query-stream", "--timeout", timeout, "--sql", sql], **kwargs)
        return [json.loads(line) for line in data.splitlines()], tags

    setup = [b"BEGIN\0", b"SET\0", b"SET\0"]
    rollback = [b"ROLLBACK\0"]
    events, tags = stream("SELECT current_setting('transaction_read_only') AS ro, "
                          "current_setting('standard_conforming_strings') AS scs, current_setting('bytea_output') AS fmt")
    assert tags == setup + [b"SELECT 1\0"] + rollback
    rows = [row for e in events if e["event"] == "rows" for row in e["rows"]]
    assert rows == [[{"Text": "on"}, {"Text": "on"}, {"Text": "hex"}]], events
    events, tags = stream("SELECT 1 AS a WHERE false; SELECT 2 AS b")
    assert tags == setup + [b"SELECT 0\0"] + rollback + setup + [b"SELECT 1\0"] + rollback, tags
    assert [e["columns"][0]["name"] for e in events if e["event"] == "schema" and e["metadata_complete"]] == ["a", "b"]
    for args, expected in [(["metric-sample", "SELECT 42"], setup + [b"SET\0"]),
                           (["schema-snapshot", "--schema", "public"], setup[:2]),
                           (["--read-only", "query-stream", "--sql", "SELECT 42"], setup)]:
        data, tags = invoke(args)
        assert tags[:len(expected)] == expected and tags[-1:] == rollback
        if args[0] == "metric-sample":
            assert json.loads(data)["state"]["decimal"] == "42"
        elif args[0] == "schema-snapshot":
            assert json.loads(data)["schema"] == "public"
        for index in range(1, len(expected) + 1):
            for fault in ("omit", "replace", "duplicate", "idle"):
                if fault == "idle" and index != len(expected):
                    continue  # One ReadyForQuery per setup batch.
                data, tags = invoke(args, at=index, fault=fault, status=1)
                assert tags == expected, (args, index, fault, tags)
                if args[0] == "--read-only":
                    assert json.loads(data)["event"] == "error", data
                else:
                    assert not data, data[:100]

    # An invalid intermediate ReadyForQuery must not be concealed by a
    # subsequent ROLLBACK. Retain the delivered row without replaying it.
    for fault in ("idle", "invalid"):
        events, tags = stream("SELECT 1", at=4, fault=fault, status=1)
        assert tags == setup + [b"SELECT 1\0"], tags
        assert [e["event"] for e in events] == ["schema", "rows", "error"], events
        assert sum(len(e["rows"]) for e in events if e["event"] == "rows") == 1
    events, tags = stream("SELECT 1", at=5, fault="active", status=1)
    assert tags == setup + [b"SELECT 1\0"] + rollback and events[-1]["event"] == "error"

    # A setting acknowledgement is a row plus a completion tag. No user
    # SELECT may run after a missing, mismatched or invalid configuration.
    caller = "BEGIN; SELECT 42; END; SELECT 43"
    for at, fault in [(1, "setting"), (2, "omit"), (2, "replace"), (2, "idle"), (5, "active")]:
        events, tags = stream(caller, at=at, fault=fault, status=1)
        assert events[-1]["event"] == "error" and not any(e["event"] == "complete" for e in events)
        assert tags == [b"BEGIN\0", b"SELECT 1\0", b"SELECT 1\0", b"COMMIT\0", b"SELECT 1\0"][:max(at, 2)], tags

    # Read-only scripts use the same command checks as internal controls.
    # Never accept a missing or extra ResultEnd or dispatch a later statement.
    commands = "BEGIN; SAVEPOINT a; ROLLBACK TO a; RELEASE a; END; SELECT 43"
    expected = [b"BEGIN\0", b"SAVEPOINT\0", b"ROLLBACK\0", b"RELEASE\0", b"COMMIT\0"]
    for at in range(1, len(expected) + 1):
        for fault in ("omit", "replace", "duplicate", "idle" if at < len(expected) else "active"):
            events, tags = stream(commands, at=at, fault=fault, status=1)
            assert tags == expected[:at], (at, fault, tags)
            assert [e["event"] for e in events] == ["schema", "result_end"] * (at-1) + ["error"], events

    for sql, tag in [("SELECT 42", b"SELECT 1\0"), ("SHOW TimeZone", b"SHOW\0"),
                     ("EXPLAIN SELECT 42", b"EXPLAIN\0"), ("SELECT 1 WHERE false", b"SELECT 0\0")]:
        faults = ["omit", "replace", "duplicate"]
        if tag == b"SELECT 1\0":
            faults.append("count")
        for fault in faults:
            events, tags = stream(sql + "; SELECT 43", at=4, fault=fault, status=1)
            assert tags == setup + [tag], (sql, fault, tags)
            assert events[-1]["event"] == "error" and not any(e["event"] in ("result_end", "complete") for e in events), events
    for sql in ["SELECT 42", "SELECT NULL::xml"]:
        events, tags = stream(sql, at=3, fault="inspection", status=1)
        assert tags == setup and [e["event"] for e in events] == ["error"], (tags, events)
    for fault in ("count", "idle", "duplicate"):
        events, tags = stream("SELECT NULL::xml", at=4, fault=fault, status=1)
        assert tags == setup + [b"SELECT 1\0"] and [e["event"] for e in events] == ["error"], (tags, events)
    for fault in ("count", "omit", "replace", "duplicate", "inspection"):
        data, tags = invoke(["metric-sample", "SELECT 42"], at=4 if fault == "inspection" else 5, fault=fault, status=1)
        assert tags == setup + [b"SET\0"] + ([] if fault == "inspection" else [b"SELECT 1\0"]) and not data, (tags, data)

    # A failed Parse aborts the queued Describe. The original diagnostic must win.
    events, tags = stream("SELECT missing_column", status=1)
    assert tags == setup + rollback and len(events) == 1 and "missing_column" in events[0]["message"], (events, tags)
    events, tags = stream("SELECT nspname FROM pg_namespace", hold_description=True, timeout="300ms", status=124)
    assert tags == setup + rollback and len(events) == 1 and events[0]["cancelled"], (events, tags)
    events, tags = stream("SELECT pg_sleep(10) AS slow", timeout="300ms", status=124)
    assert tags == setup + rollback and [e["event"] for e in events] == ["schema", "error"], (events, tags)
    assert events[0]["metadata_complete"] and events[-1]["cancelled"]
    print("PostgreSQL: setup, script controls, query and metric tags, counts, inspection, type lookup, ReadyForQuery, no replay, errors and cancellation passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="rowboat-read-") as root, postgres(root, ctl) as server:
        exercise(root, *server)
