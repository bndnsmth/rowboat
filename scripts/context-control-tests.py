#!/usr/bin/env python3
"""Interrupt only Rowboat's PostgreSQL context checks on an isolated session."""
import argparse
import json
from pathlib import Path
import runpy

fixture = runpy.run_path(str(Path(__file__).with_name("savepoint-tests.py")))
grid, wait, button, dialog = (fixture[k] for k in ("grid", "wait", "button", "dialog"))
BACKENDS = fixture["BACKENDS"]
READ = "SELECT name FROM customers WHERE id=1"
START = ("BEGIN; UPDATE customers SET name='Private invoice' WHERE id=1; "
         "SAVEPOINT rowboat_context; SET LOCAL ROLE invoice_reader; SELECT nextval('executions')")


class Fault(fixture["Fault"]):
    scope = b'"rowboat_context"'
    expire_catalog = False
    identity_reads = 0
    catalog_reads = 0

    def classify(self, tag, body):
        if tag == b"Q" and body.startswith(START.encode()):
            return "user"
        if tag in (b"Q", b"P"):
            text = body.split(b"\0", 2)[int(tag == b"P")].strip().lower()
            if text.startswith(b"select pg_catalog.current_database(),pg_catalog.current_schema()"):
                self.identity_reads += 1
            elif text.startswith(b"with visible_names as ("):
                self.catalog_reads += 1
        return super().classify(tag, body)

    def send_reply(self, client, header, body):
        # Hold the completed catalog until the real client deadline fires.
        # The cancellation connection runs independently. Release every frame
        # so libpq can drain the original exchange before its identity read.
        if self.expire_catalog and header[:1] == b"T" and b"nspname\0" in body:
            self.expire_catalog = False
            self.catalog_seen.set()
            if not self.cancelled.wait(25):
                self.error = AssertionError("Missing catalog deadline cancellation")
        super().send_reply(client, header, body)


class Driver(fixture["Driver"]):
    def snap(self, name):
        return fixture["stream"]["desktop"]["Driver"].snap(self, f"context-{self.case}-{name}")

    def private(self):
        assert self.sql(BACKENDS) == [[self.pid, "idle in transaction"]]
        assert self.sql(READ) == [["North Star"]]
        self.history(1)
        self.find("Commit", button)
        self.find("Rollback", button)

    def deadline(self):
        for after_query in (True, False):
            catalogs = self.fault.catalog_reads
            identities = self.fault.identity_reads
            self.fault.catalog_seen.clear()
            self.fault.cancelled.clear()
            self.fault.expire_catalog = True
            if after_query:
                self.editor("SELECT nextval('executions')")
                self.key("Return", "ctrl", "shift")
            else:
                self.press("Refresh")
            wait(self.fault.catalog_seen.is_set, "No metadata reply to delay")
            self.find("Explorer unavailable", timeout=25)
            self.find("Retry", button)
            assert self.fault.cancelled.is_set() and not self.fault.error
            assert (self.fault.catalog_reads, self.fault.identity_reads) == (catalogs + 1, identities + 1)
            assert self.sql(BACKENDS) == [[self.pid, "idle"]]
            self.history(1)
            assert not self.data("state")["history"][0].get("error")
            if not after_query:
                self.find("Context verified · Explorer unavailable: Catalog read timed out")
                self.snap("retained")
            assert self.first_cell() == "1"
            self.press("Retry")
            self.find("customers")
            assert (self.fault.catalog_reads, self.fault.identity_reads) == (catalogs + 2, identities + 1)
            assert self.sql(BACKENDS) == [[self.pid, "idle"]]
            self.history(1)
        assert self.fault.accepted == 3  # physical session and two cancellations
        print("Post-query and Refresh deadlines: one identity read per timeout, same backend, no SQL replay")

    def stops(self):
        with self.fault.measure() as probe:
            assert not self.run_all(START, 1).get("error")
        assert (probe.exchanges, probe.user_executions, probe.context) == (1, 1, 4), probe
        self.private()
        self.sql("CREATE TABLE never_published(id integer)")
        for command in ("SAVEPOINT", "catalog", "ROLLBACK", "RELEASE"):
            # Stop in a control phase must wait for ownership to settle. A
            # cancelled catalog SELECT itself must be drained and rolled back.
            self.fault.commands.clear()
            self.fault.cancelled.clear()
            if command == "catalog":
                self.fault.hold_catalog.set()
                seen, release = self.fault.catalog_seen, self.fault.release_catalog
            else:
                self.fault.arm(command, "hold")
                seen, release = self.fault.seen, self.fault.resume
            with self.fault.measure() as probe:
                try:
                    self.command("refresh catalog")
                    wait(seen.is_set, f"Missing {command} reply")
                    self.press("Stop")
                    self.find("Cancelling operation")
                    if command == "catalog":
                        wait(self.fault.cancelled.is_set, "Missing PostgreSQL cancellation")
                    else:
                        assert not self.fault.cancelled.is_set()
                finally:
                    release.set()
                self.private()
            assert not any("never_published" in n.name for n in self.tree())
            assert self.fault.commands == ["open", "undo", "release"], self.fault.commands
            assert probe.exchanges == 0 and probe.context == (3 if command == "SAVEPOINT" else 4), probe
            print(f"Stop during {command}: {probe.context} context exchanges, no publication")
        self.check_jobs("connected: true · In transaction", "Catalog · Cancelled", "SQL query · Completed")
        assert self.fault.accepted == 2
        self.command("refresh catalog")
        self.find("never_published")
        self.private()
        assert not self.run_all("ROLLBACK TO SAVEPOINT rowboat_context; SELECT current_user", 2).get("error")
        self.key("Page_Down", "alt")
        assert self.first_cell() == "postgres"
        self.press("Commit")
        self.find("Transaction committed")
        assert self.sql(READ) == [["Private invoice"]]
        assert self.sql(BACKENDS) == [[self.pid, "idle"]]
        self.history(2)

    def ambiguous(self):
        command = self.case.upper()
        self.fault.arm(command, "missing" if command == "ROLLBACK" else "wrong")
        with self.fault.measure() as probe:
            assert not self.run_all(START, 1).get("error")
            self.find("Unknown outcome · Reconnect", button)
        assert self.fault.seen.is_set() and probe.user_executions == 1
        steps = {"SAVEPOINT": ["open"], "ROLLBACK": ["open", "undo"], "RELEASE": ["open", "undo", "release"]}
        assert self.fault.commands == steps[command], self.fault.commands
        self.find("Session lost")
        assert not any(n.role == button and n.name in ("Verify context", "Begin", "Commit", "Rollback",
                                                      "Run all", "Run current", "Refresh") for n in self.tree())
        self.key("Return", "ctrl", "shift")
        self.history(1)
        wait(lambda: not self.sql(BACKENDS), "Unconfirmed context control left the transaction open")
        assert self.sql(READ) == [["North Star"]]
        assert self.fault.accepted == 1
        self.snap("retired")
        self.check_jobs("connected: false · Unknown outcome", "SQL query · Completed")
        print(f"Ambiguous {command}: session retired at {self.fault.commands}, SQL completed once")

    def staged(self):
        # Withdraw permission only after a complete review. Failure in the
        # identity preflight must leave a retryable draft and zero row writes.
        self.sql("GRANT UPDATE ON customers TO invoice_reader")
        assert not self.run_all(START, 1).get("error")
        self.private()
        self.table()
        self.find("3 rows, 5 columns", fixture["table"])
        self.stage(fixture["VALUE"], "Staged")
        self.initial, = self.batches()
        self.command("review changes")
        self.find("Commit required after Apply")
        self.sql("REVOKE EXECUTE ON FUNCTION pg_catalog.current_schema() FROM PUBLIC;"
                 "REVOKE SELECT ON pg_catalog.pg_namespace FROM PUBLIC")
        self.fault.commands.clear()
        self.press("Apply change")
        self.find("No edits submitted")
        self.find("Verify context", button)
        self.marker("Staged")
        self.find("Staged value · " + fixture["VALUE"])
        self.snap("denied")
        assert "write" not in self.fault.commands
        assert self.sql(BACKENDS) == [[self.pid, "idle in transaction"]]
        self.check_jobs("connected: true · In transaction · Context unverified", "Apply edits · Not submitted")
        self.sql("GRANT EXECUTE ON FUNCTION pg_catalog.current_schema() TO invoice_reader")
        self.press("Verify context")
        self.find("Explorer unavailable")
        self.marker("Staged")
        assert not any(n.role == button and n.name == "Apply change" for n in self.tree())
        self.sql("GRANT SELECT ON pg_catalog.pg_namespace TO invoice_reader")
        self.press("Retry")
        self.find("Apply change", button)
        self.find("Staged value · " + fixture["VALUE"])
        self.marker("Staged")
        self.private()
        assert "write" not in self.fault.commands
        self.snap("verified")
        self.press("Apply change")
        self.find("Applied in the open transaction")
        self.marker("InTransaction")
        self.private()
        assert self.fault.commands.count("write") == 1, self.fault.commands
        self.press("Commit")
        self.find("Transaction committed")
        assert self.sql(READ) == [[fixture["VALUE"]]]
        assert self.sql(BACKENDS) == [[self.pid, "idle"]]
        self.check_jobs("connected: true · Autocommit", "Transaction · Committed",
                        "Apply edits · Pending commit", "Apply edits · Not submitted")
        self.history(1)
        print("Denied Apply preflight: same-session verification and catalog retry preserved the draft; one explicit write")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE ROLE invoice_reader; GRANT SELECT ON customers TO invoice_reader;"
                 "CREATE SEQUENCE executions; GRANT USAGE ON executions TO invoice_reader")
        self.fault = Fault(self.endpoint[0])
        with self.fault.serve() as port:
            settings = self.data("state")
            settings["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(settings))
            close = {"stop": None, "deadline": None, "staged": "Keep drafts & close"}.get(self.case, "Confirm close")
            with self.window(close_action=close):
                self.find("customers")
                (self.pid, _), = self.sql(BACKENDS)
                if self.case == "stop":
                    self.stops()
                elif self.case == "deadline":
                    self.deadline()
                elif self.case == "staged":
                    self.staged()
                else:
                    self.ambiguous()
                assert not self.fault.error
            # A sequence is observable even if a retired session rolled back.
            calls = self.sql("SELECT last_value,is_called::integer FROM executions")
            assert calls == [["1", "1"]], calls


if __name__ == "__main__":
    cases = ("stop", "savepoint", "rollback", "release", "staged", "deadline")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=(*cases, "all"), default="all")
    choice = parser.parse_args().case
    for name in cases:
        if choice in (name, "all"):
            with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
                Driver.endpoint, Driver.case = db, name
                grid["run"](Driver)
