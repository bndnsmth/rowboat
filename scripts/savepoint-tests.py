#!/usr/bin/env python3
"""Exercise an edit inside an existing transaction, including interrupted acknowledgments."""
import argparse
from contextlib import nullcontext
import json
from pathlib import Path
import runpy
import threading

latency = runpy.run_path(str(Path(__file__).with_name("edit-latency-tests.py")))
grid, stream, tx, wait = (latency[k] for k in ("grid", "stream", "tx", "wait"))
Atspi = stream["Atspi"]
button, dialog, table = Atspi.Role.PUSH_BUTTON, Atspi.Role.DIALOG, Atspi.Role.TABLE
BACKENDS = ("SELECT pid,state FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
            "AND datname=current_database() AND backend_type='client backend'")
VALUE = "Reviewed in transaction"


class Fault(latency["Delay"]):
    scope = b'"rowboat_edit_'

    def __init__(self, endpoint):
        super().__init__(endpoint)
        self.commands = []
        self.control = False
        self.expected = self.action = None
        self.seen = threading.Event()
        self.resume = threading.Event()

    def classify(self, tag, body):
        if tag in (b"Q", b"P"):
            text = body.split(b"\0", 2)[int(tag == b"P")].strip().lower()
            # A single job can check identity, apply edits and read metadata.
            # Interrupt only the requested scope on the physical session.
            self.control = False
            for prefix, name in ((b"savepoint ", "open"), (b"rollback to savepoint ", "undo"),
                                 (b"release savepoint ", "release")):
                if text.startswith(prefix + self.scope):
                    self.control = True
                    self.commands.append(name)
            if text.startswith(b'update "public"."customers" set '):
                self.commands.append("write")
        return super().classify(tag, body)

    def arm(self, command, action):
        self.resume.clear()
        self.seen.clear()
        self.action = action
        self.expected = command.encode() + b"\0"

    def command_tag(self, body):
        if self.control and body == self.expected:
            self.expected = None
            self.seen.set()
            if self.action == "wrong":
                return b"ROLLBACK\0" if body != b"ROLLBACK\0" else b"RELEASE\0"
            if self.action == "missing":
                return None
            if not self.resume.wait(8):
                self.error = AssertionError("Fixture failed to release the command acknowledgment")
        return body


class Driver(stream["Driver"]):
    endpoint = ()
    case = "sqlite"

    def sql(self, text):
        if self.pg:
            return tx["Driver"].sql(self, text)
        return super().sql(text)

    def snap(self, name):
        return stream["desktop"]["Driver"].snap(self, f"savepoint-{self.case}-{name}")

    def press(self, name):
        self.find(name, button).press()

    def marker(self, phase):
        wait(lambda: self.batches() == [dict(self.initial, phase=phase)], f"Expected durable {phase}")

    def check_jobs(self, state, *outcomes):
        self.command("jobs and diagnostics")
        self.find("Jobs and diagnostics", dialog)
        self.find("CLI and agent calls use separate sessions")
        self.press("Copy diagnostics")
        data = self.run("wl-paste", "-n")
        assert state in data and all(item in data for item in outcomes), data
        assert all(value not in data for value in ("Workshop", "customers", VALUE, "Caller edit", str(self.root)))
        assert len(data.splitlines()) <= 15
        self.snap("jobs")
        self.key("Escape")

    def prepare(self):
        # The earlier write must remain visible only to this session until
        # the user's final decision. The editor never submits another query.
        start = "BEGIN; UPDATE customers SET name='Caller edit' WHERE id=2; SAVEPOINT mine;"
        assert not self.run_all(start, 1).get("error")
        self.find("Commit", button)
        if self.pg:
            (self.pid, status), = self.sql(BACKENDS)
            assert status == "idle in transaction"
        self.table()
        self.find("3 rows, 5 columns", table)
        self.stage(VALUE, "Staged")
        self.initial, = self.batches()
        self.press("Structure")
        self.press("Table actions")
        self.find("Review changes…").press()
        self.find("Review 1 change", dialog)
        self.find("Commit required after Apply")
        self.snap("review")
        assert self.sql("SELECT name FROM customers WHERE id<=2 ORDER BY id") == [["North Star"], ["Saffron Press"]]

    def interrupt(self, tag):
        self.fault.arm(tag, "hold")
        try:
            self.press("Apply change")
            wait(self.fault.seen.is_set, f"Missing {tag} reply")
            self.marker("ApplyStarted")
            self.press("Stop")
            self.find("Cancelling operation")
            assert not self.fault.cancelled.is_set()
        finally:
            self.fault.resume.set()
        self.find("Commit", button)
        assert self.sql(BACKENDS) == [[self.pid, "idle in transaction"]]
        assert self.fault.accepted == 1 and not self.fault.error

    def complete(self):
        if self.pg:
            self.interrupt("SAVEPOINT")
            self.find("No edits submitted")
            self.marker("Staged")
            assert self.fault.commands == ["open", "undo", "release"]
            self.find("Staged value · " + VALUE)
            self.command("review changes")
            self.find("Commit required after Apply")
            self.interrupt("RELEASE")
            assert self.fault.commands == ["open", "undo", "release", "open", "write", "release"]
        else:
            self.press("Apply change")
        self.find("Commit", button)
        self.find("Applied in the open transaction")
        self.marker("InTransaction")
        self.snap("pending")
        self.find("3 rows, 5 columns", table).focus()
        self.key("Home", "ctrl")
        self.key("Right")
        assert self.copy() == VALUE
        self.key("Down")
        assert self.copy() == "Caller edit"
        assert self.sql("SELECT name FROM customers WHERE id<=2 ORDER BY id") == [["North Star"], ["Saffron Press"]]
        commit = self.pg
        self.press("Commit" if commit else "Rollback")
        self.find("Autocommit")
        self.find("Transaction committed" if commit else "Transaction rolled back")
        self.snap("finished")
        expected = [[VALUE], ["Caller edit"]] if commit else [["North Star"], ["Saffron Press"]]
        assert self.sql("SELECT name FROM customers WHERE id<=2 ORDER BY id") == expected
        self.marker("InTransaction")
        tx_outcome = "Transaction · Committed" if commit else "Transaction · Rolled back"
        outcomes = [tx_outcome, "Apply edits · Pending commit"]
        if self.pg:
            outcomes.append("Apply edits · Cancelled · Not submitted")
        self.check_jobs("connected: true · Autocommit", *outcomes)
        if self.pg:
            assert self.sql(BACKENDS) == [[self.pid, "idle"]] and self.fault.accepted == 1
        print(f"{self.case}: staged Review from Structure, caller edits, pending evidence and "
              f"{'explicit Commit' if commit else 'explicit Rollback'} verified")

    def unconfirmed(self):
        opening = self.case.startswith("opening")
        self.fault.arm("SAVEPOINT" if opening else "RELEASE", "missing" if self.case.endswith("missing") else "wrong")
        self.press("Apply change")
        wait(self.fault.seen.is_set, "Missing savepoint command acknowledgment")
        self.find("Unknown outcome · Reconnect", button)
        self.find("Session lost")
        self.find("No edits submitted" if opening else "Apply outcome unknown")
        self.marker("Stale" if opening else "ApplyStarted")
        self.snap("unconfirmed")
        wait(lambda: not self.sql(BACKENDS), "Unconfirmed control left the caller session open")
        assert self.fault.commands == (["open"] if opening else ["open", "write", "release"])
        assert self.fault.accepted == 1 and not self.fault.error
        assert self.sql("SELECT name FROM customers WHERE id<=2 ORDER BY id") == [["North Star"], ["Saffron Press"]]
        assert not any(n.role == button and n.name in ("Apply change", "Commit", "Rollback") for n in self.tree())
        self.check_jobs("connected: false · Unknown outcome",
                        "Apply edits · Not submitted" if opening else "Apply edits · Outcome unknown")
        self.press("Connections")
        self.find("Connections", dialog)
        self.press("Local / Workshop")
        self.find("Session lost · this window")
        self.press("Switch to workspace")
        self.find("Unknown outcome · Reconnect", button)
        print(f"{self.case}: session retired, correct durable evidence, no second write or compensating rollback")

    def exercise(self):
        self.setup(*self.endpoint)
        self.fault = Fault(self.endpoint[0]) if self.pg else None
        with self.fault.serve() if self.pg else nullcontext() as port:
            if self.pg:
                state = self.data("state")
                state["connections"][0]["port"] = port
                (self.state / "state.json").write_text(json.dumps(state))
            with self.window(close_action="Keep drafts & close"):
                self.prepare()
                if self.case in ("sqlite", "postgres"):
                    self.complete()
                else:
                    self.unconfirmed()
                self.history(1)
            self.history(1)
            assert len(self.batches()) == 1


if __name__ == "__main__":
    cases = ("sqlite", "postgres", "opening", "opening-missing", "missing", "wrong")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=(*cases, "all"), default="all")
    choice = parser.parse_args().case
    for case in cases:
        if choice not in ("all", case):
            continue
        Driver.case = case
        if case == "sqlite":
            grid["run"](Driver)
        else:
            with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
                Driver.endpoint = db
                grid["run"](Driver)
