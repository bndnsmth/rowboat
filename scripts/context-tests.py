#!/usr/bin/env python3
"""Check a denied PostgreSQL session read without sacrificing a caller's write."""
import json
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
grid, Atspi = stream["grid"], stream["Atspi"]
button, dialog = Atspi.Role.PUSH_BUTTON, Atspi.Role.DIALOG
BACKEND = ("SELECT pid,state FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
           "AND datname=current_database() AND backend_type='client backend'")
WRITE = "UPDATE customers SET name='Private invoice' WHERE id=1"
READ = "SELECT name FROM customers WHERE id=1"
SCHEMA = "FUNCTION pg_catalog.current_schema()"


class Driver(stream["Driver"]):
    def sql(self, text):
        return stream["tx"]["Driver"].sql(self, text)

    def snap(self, name):
        return stream["desktop"]["Driver"].snap(self, "context-" + name)

    def press(self, name):
        self.find(name, button).press()

    def check(self, phase, entry):
        assert self.sql(BACKEND) == [[self.pid, "idle in transaction"]], self.sql(BACKEND)
        assert self.sql(READ) == [["North Star"]]
        self.find("Verify context", button)
        self.find("Rollback", button)
        self.find("Unverified")
        assert not any(n.role == button and n.name in ("Commit", "Run all", "Run current", "Begin")
                       for n in self.tree())
        assert not any(n.name.startswith(("Switch database ·", "Choose Explorer namespace ·", "customers"))
                       for n in self.tree())
        self.key("Return", "ctrl")
        self.history(entry)
        self.snap(phase)
        self.command("jobs and diagnostics")
        self.find("Jobs and diagnostics", dialog)
        self.find("CLI and agent calls use separate sessions")
        self.press("Copy diagnostics")
        report = self.run("wl-paste", "-n")
        assert "connected: true · In transaction · Context unverified" in report, report
        assert "SQL query · Completed" in report and "Transaction · Committed" not in report
        assert not any(secret in report for secret in ("customers", "Workshop", "invoice", "reader", "denied"))
        self.snap(phase + "-jobs")
        self.key("Escape")
        self.history(entry)

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE ROLE invoice_reader; GRANT SELECT ON customers TO invoice_reader;"
                 f"REVOKE EXECUTE ON {SCHEMA}, pg_catalog.version() FROM PUBLIC;"
                 "REVOKE SELECT ON pg_catalog.pg_namespace FROM PUBLIC")
        settings = self.data("state")
        settings["preferences"] = {"interface_font_size": 16.0}
        (self.state / "state.json").write_text(json.dumps(settings))
        with self.window():
            self.find("customers")
            (self.pid, _), = self.sql(BACKEND)
            start = (f"BEGIN; {WRITE}; SAVEPOINT rowboat_context; SET LOCAL ROLE invoice_reader; "
                     "SELECT current_user")
            assert not self.run_all(start, 1).get("error")
            self.check("denied", 1)
            self.press("Verify context")
            self.find("permission denied")
            self.check("retry-denied", 1)
            self.sql(f"GRANT EXECUTE ON {SCHEMA} TO invoice_reader")
            self.press("Verify context")
            self.find("Commit", button)
            self.find("Explorer unavailable")
            self.find("Context verified")
            self.find("Run current", button)
            assert self.sql(BACKEND) == [[self.pid, "idle in transaction"]]
            assert not self.run_all("SELECT current_user || ':' || name FROM customers WHERE id=1", 2).get("error")
            assert self.first_cell() == "invoice_reader:Private invoice"
            self.sql("GRANT SELECT ON pg_catalog.pg_namespace TO invoice_reader")
            self.press("Retry")
            self.find("customers")
            self.find("Commit", button)
            # Rolling back to the original savepoint must also reset LOCAL ROLE.
            assert not self.run_all("ROLLBACK TO SAVEPOINT rowboat_context; SELECT current_user", 3).get("error")
            self.key("Page_Down", "alt")
            assert self.first_cell() == "postgres"
            assert self.sql(BACKEND) == [[self.pid, "idle in transaction"]]
            self.press("Commit")
            self.find("Transaction committed")
            assert self.sql(READ) == [["Private invoice"]]
            self.sql(f"REVOKE EXECUTE ON {SCHEMA} FROM invoice_reader")
            assert not self.run_all("BEGIN; SET LOCAL ROLE invoice_reader; SELECT 22", 4).get("error")
            self.check_rollback()
            self.history(4)
        print("Denied context and catalog reads preserved caller write, savepoint, role and backend; "
              "verified Commit and unverified Rollback passed")

    def check_rollback(self):
        self.find("Unverified")
        resize(self, 760, 540)
        self.find("Verify context", button)
        self.find("Rollback", button)
        self.find("In transaction")
        self.find("Unverified")
        self.snap("compact")
        self.command("jobs and diagnostics")
        self.find("Jobs and diagnostics", dialog)
        self.press("Copy diagnostics")
        report = self.run("wl-paste", "-n")
        assert "connected: true · In transaction · Context unverified" in report, report
        assert "Transaction · Committed" in report and "Catalog · Stopped" in report, report
        self.snap("compact-jobs")
        self.key("Escape")
        self.press("Rollback")
        self.find("Transaction rolled back")
        self.find("Begin", button)
        self.find("Run current", button)
        assert self.sql(BACKEND) == [[self.pid, "idle"]]
        assert self.sql(READ) == [["Private invoice"]]


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as endpoint:
        Driver.endpoint = endpoint
        grid["run"](Driver)
