#!/usr/bin/env python3
"""Check import cancellation, cleanup and commit evidence on disposable PostgreSQL."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import runpy
import signal
import subprocess as sp
import tempfile
import threading
import time

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
tx, grid, at = stream["tx"], stream["grid"], stream["at"]
ctl, wait, stop = tx["ctl"], grid["wait"], grid["stop"]


def url(endpoint):
    return f"postgres://postgres@{endpoint}/workbench?sslmode=disable"


class Relay(tx["ReplyFault"]):
    def __init__(self, endpoint, action):
        super().__init__(endpoint)
        self.action = action
        self.seen = threading.Event()
        self.resume = threading.Event()
        self.commands = []
        if action in ("disconnect", "wrong", "missing"):
            self.commit_fault = action
            self.drop.set()

    def command_tag(self, body):
        self.commands.append(body)
        if body == b"BEGIN\0" and self.action in ("begin", "wrong-begin"):
            self.seen.set()
            if self.action == "wrong-begin":
                return b"ROLLBACK\0"
        elif body == b"COMMIT\0" and self.action in ("late", "timeout"):
            self.seen.set()
        elif body == b"ROLLBACK\0" and self.action in ("cleanup", "rollback", "rollback-timeout"):
            self.seen.set()
            if self.action == "rollback":
                return None
        else:
            return body
        if not self.resume.wait(45):
            raise TimeoutError("Fixture failed to release its reply")
        return body


def command_line(root, endpoint, password, deadlines):
    env = dict(PATH=os.environ["PATH"], ROWBOAT_PASSWORD=password, HOME=str(root),
               ROWBOAT_DATA_DIR=str(root / "state"))
    path = root / "input.csv"

    def sql(text):
        reply = sp.check_output([ctl, "--url", url(endpoint), "query", "--sql", text,
                                 "--format", "json-envelope"], env=env, timeout=5)
        return json.loads(reply)["results"][-1]["rows"]

    sql("CREATE TABLE imported(id integer PRIMARY KEY)")
    actions = ["begin", "wrong-begin", "cleanup", "rollback", "late", "disconnect", "wrong", "missing"]
    if deadlines:
        actions.extend(["timeout", "rollback-timeout"])
    for action in actions:
        sql("TRUNCATE imported")
        duplicate = action in ("rollback", "cleanup", "rollback-timeout")
        path.write_text("id\n1\n" + ("1\n" if duplicate else "2\n"))
        fault = Relay(endpoint, action)
        with fault.serve() as port:
            child = sp.Popen([ctl, "--url", url(f"127.0.0.1:{port}"), "import-stream", "imported", path,
                              "--format", "csv", "--apply"], env=env, stdout=sp.PIPE, stderr=sp.PIPE)
            try:
                if action in ("begin", "late", "cleanup", "timeout", "rollback-timeout"):
                    assert fault.seen.wait(5), action
                    started = time.monotonic()
                    if "timeout" not in action:
                        child.send_signal(signal.SIGINT)
                        if action == "begin":
                            wait(lambda: fault.accepted == 2, "No startup cancellation request", 1.2)
                        else:
                            time.sleep(.15)
                            assert child.poll() is None and fault.accepted == 1, action
                        fault.resume.set()
                stdout, stderr = child.communicate(timeout=37 if "timeout" in action else 7)
                if "timeout" in action:
                    expected = 30 if action == "timeout" else 10
                    assert expected - .5 <= time.monotonic() - started <= expected + 4, action
            finally:
                fault.resume.set()
                stop(child)
            assert not stdout and password.encode() not in stderr
            code = 130 if action == "begin" else 0 if action == "late" else 1
            assert child.returncode == code, (action, child.returncode, stderr)
            if action == "begin":
                assert b"ROLLBACK\0" in fault.commands, fault.commands
            elif action == "wrong-begin":
                assert fault.seen.is_set() and b"did not confirm" in stderr, stderr
            elif action == "cleanup":
                assert b"Importing row 2" in stderr and b"unknown" not in stderr, stderr
            elif action == "late":
                assert b"Committed 2 imported rows" in stderr, stderr
            elif duplicate:
                assert b"rollback is unconfirmed" in stderr, stderr
            else:
                assert fault.lost.is_set() or action == "timeout"
                assert b"COMMIT outcome is unknown" in stderr and b"Committed" not in stderr, stderr
            committed = action not in ("begin", "wrong-begin") and not duplicate
            assert sql("SELECT id FROM imported ORDER BY id") == ([["1"], ["2"]] if committed else []), action
            print(f"Import CLI: {action} verified against durable rows", flush=True)


class Driver(at["Driver"]):
    endpoint = ()
    sql = tx["Driver"].sql
    diagnostics = tx["Driver"].diagnostics
    quit_unverified = tx["Driver"].quit_unverified

    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, "pg-import-" + name)

    def activity(self, predicate):
        return self.sql("SELECT pid, state, query, xact_start FROM pg_catalog.pg_stat_activity "
                        "WHERE datname=current_database() AND pid<>pg_backend_pid() "
                        "AND backend_type='client backend' AND " + predicate)

    def idle(self, pid):
        return self.activity(f"pid={pid} AND state='idle' AND xact_start IS NULL")

    @contextmanager
    def blocker(self, statement):
        child = sp.Popen([ctl, "--url", url(self.endpoint[0]), "query", "--sql",
                          f"BEGIN; {statement}; SELECT pg_sleep(60)"], env=self.env,
                         stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            wait(lambda: self.activity("wait_event='PgSleep'"), "Missing database blocker")
            yield
        finally:
            stop(child)

    def review(self, data):
        path = self.root / "new-rows.csv"
        path.write_text("id,name,region\n" + data)
        entry, focused = at["Atspi"].Role.ENTRY, at["Atspi"].StateType.FOCUSED
        self.key("p", "ctrl", "shift")
        self.find("Command Palette", at["Atspi"].Role.DIALOG)
        self.find("Search", entry, focused)
        self.run("wtype", "--", "import rows")
        wait(lambda: self.find("Search", entry, focused).text() == "import rows",
             "Import command lost characters")
        self.find("Import rows", state=at["Atspi"].StateType.SELECTED)
        self.key("Return")
        self.find("Existing file path", entry, focused)
        self.paste(str(path))
        wait(lambda: self.find("Existing file path", entry, focused).text() == str(path),
             "Import path did not reach the file field")
        self.key("Return", "ctrl")
        rows = data.count("\n")
        self.find(f"Apply {rows} row" + ("s" if rows != 1 else ""))

    def blocked(self, pid, phase, blocker, records):
        self.review(records)
        with self.blocker(blocker):
            self.key("Return", "ctrl", "shift")
            guard = f"pid={pid} AND wait_event_type='Lock' AND query LIKE '{phase}%'"
            wait(lambda: self.activity(guard), f"Import never blocked in {phase}")
            assert self.sql("SELECT count(*) FROM customers") == [["3"]]
            if phase == "COMMIT":
                self.find("Waiting for commit confirmation")
                self.find("1 row")
                assert all(n.name != "Cancel operation" for n in self.tree())
            else:
                self.find("Cancel operation")
            self.snap("blocked-" + phase.lower())
            self.key("Escape")
            if phase == "COMMIT":
                assert self.activity(guard), "Late Stop interrupted the commit"
                self.find("Committing import")
            else:
                wait(lambda: self.idle(pid), "Cancel left a transaction while blocker still held the lock", 4)
                self.find("Preview file")
                self.key("Escape")
        wait(lambda: self.idle(pid), "The workbench did not reuse its verified session")
        expected = "Committed" if phase == "COMMIT" else "Cancelled"
        diag = self.diagnostics()
        assert f"Import · {expected}" in diag and "Unknown outcome" not in diag, diag
        assert self.sql("SELECT count(*) FROM customers") == [["4" if phase == "COMMIT" else "3"]]
        print("Import GUI:", phase, expected, "verified on original backend", flush=True)

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("ALTER TABLE customers ADD UNIQUE(region) DEFERRABLE INITIALLY DEFERRED")
        fault = Relay(self.endpoint[0], "")
        with fault.serve() as port, at["accessibility"](self.root, self.env) as registry:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            self.start("--connection", "Workshop")
            self.observe(*registry)
            self.table()
            (pid, _, _, _), = self.activity("true")
            self.blocked(pid, "LOCK", "LOCK TABLE customers IN SHARE MODE", "4,Trial,Coast\n")
            self.blocked(pid, "INSERT", "DELETE FROM customers WHERE id=1", "4,Trial,Coast\n1,Retry,Other\n")
            self.review("4,Trial,West\n")
            self.key("Return", "ctrl", "shift")
            self.find("Preview file")
            assert self.idle(pid) and self.sql("SELECT count(*) FROM customers") == [["3"]]
            self.snap("deferred-rejected")
            self.key("Escape")
            self.blocked(pid, "COMMIT", "INSERT INTO customers(id,name,region) VALUES(5,'Holder','Coast')",
                         "4,Trial,Coast\n")
            self.table()
            self.review("5,River,Pacific\n")
            fault.drop.set()
            self.key("Return", "ctrl", "shift")
            wait(fault.lost.is_set, "Fixture did not observe a commit")
            wait(lambda: not self.activity(f"pid={pid}"), "Unverified session stayed open")
            self.find("Preview file")
            self.snap("unknown")
            self.key("Escape")
            diag = self.diagnostics()
            assert "Import · Outcome unknown" in diag and "connected: false · Unknown outcome" in diag, diag
            assert self.sql("SELECT name FROM customers WHERE id=5") == [["River"]]
            self.quit_unverified()
            assert "new-rows.csv" not in json.dumps(self.data()) and not self.data("state").get("history")
            print("Import GUI: deferred rejection reused session; lost COMMIT acknowledged as unknown", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=("all", "cli", "gui"), default="all")
    parser.add_argument("--no-deadlines", action="store_true", help="Skip the real 30s and 10s timeout cases")
    args = parser.parse_args()
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
        if args.case != "gui":
            with tempfile.TemporaryDirectory(prefix="rb-import-") as root:
                command_line(Path(root), *db, not args.no_deadlines)
        if args.case != "cli":
            Driver.endpoint = db
            grid["run"](Driver)
