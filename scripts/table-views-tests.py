#!/usr/bin/env python3
"""Prove Data/Structure identity and count server traffic across explicit refreshes."""
import argparse
from contextlib import contextmanager, nullcontext
import json
from pathlib import Path
import runpy
import threading

latency = runpy.run_path(str(Path(__file__).with_name("edit-latency-tests.py")))
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
stream, grid, wait = latency["stream"], latency["grid"], latency["wait"]
Atspi = stream["Atspi"]
dialog, button, field, table = Atspi.Role.DIALOG, Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY, Atspi.Role.TABLE
focused, selected = Atspi.StateType.FOCUSED, Atspi.StateType.SELECTED
INDEX = "Invoices by customer · Montréal"
SUBJECT = "ledger_entries"


class Probe(latency["Delay"]):
    def __init__(self, endpoint):
        super().__init__(endpoint)
        self.hold_tag = None
        self.tag_seen = threading.Event()
        self.release_tag = threading.Event()

    def command_tag(self, body):
        if self.hold_tag == body:
            self.hold_tag = None
            self.tag_seen.set()
            if not self.release_tag.wait(8):
                self.error = AssertionError("The transaction control reply was never released")
        return body

    @staticmethod
    def classify(tag, body):
        if tag in (b"P", b"Q"):
            sql = body.split(b"\0", 2)[int(tag == b"P")].strip().lower()
            if b' as "__rowboat_source"' in sql:
                return "user"
            if sql.startswith(b"with subject as ("):
                return "columns"
        return latency["Delay"].classify(tag, body)


class Driver(stream["Driver"]):
    endpoint = ()

    def sql(self, text):
        if self.pg:
            return latency["tx"]["Driver"].sql(self, text)
        return super().sql(text)

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return stream["desktop"]["Driver"].snap(self, f"table-{engine}-{name}")

    @contextmanager
    def traffic(self, label, exchanges=0, pages=0, definitions=0):
        if not self.pg:
            yield
            return
        with self.probe.measure(verification=False) as p:
            yield
        print(f"{label}: {p.exchanges} exchanges, {p.user_executions} page SELECTs, {p.columns} definitions")
        assert (p.exchanges, p.user_sql, p.user_executions, p.columns) == (
            exchanges, pages, pages, definitions), (label, p)

    def press(self, name):
        self.find(name, button).press()

    def check_bar(self, width, *names):
        bounds = [self.find(name, button).bounds() for name in names]
        x_end = 0
        for name, (x, y, w, h) in zip(names, bounds):
            assert x >= x_end and x + w <= width and y >= 0 and w >= 22 and h >= 22, (name, width, bounds)
            x_end = x + w

    def pick(self, preview=False):
        self.command("open table")
        self.find("Open table", dialog)
        self.paste(SUBJECT)
        self.find(SUBJECT + " · Table", state=selected)
        self.key("Return", *(["alt"] if preview else []))

    def first(self, n, columns=3):
        self.find(f"{n} rows, {columns} columns", table, focused)
        self.key("Home", "ctrl")
        return self.copy()

    def change_size(self):
        self.key("comma", "ctrl")
        self.find("Preferences", dialog)
        self.find("Results").press()
        self.find("Rows per page", field).focus()
        self.key("a", "ctrl")
        self.paste("2")
        self.press("Save changes")
        self.find("Preferences saved")
        wait(lambda: self.data("state")["preferences"]["page_size"] == 2, "Page size was not saved")

    def check(self):
        self.find(SUBJECT)
        self.key("p", "ctrl")
        self.find("across schemas")
        self.key("Escape")
        self.find("SQL editor", field, focused)
        with self.traffic("first browse", 6, 1, 1):
            self.pick(True)
            assert self.first(3) == "1"
        with self.traffic("page turn", 6, 1, 1):
            self.press("Next table page")
            self.find("Page 2 · 3 loaded")
            assert self.first(3) == "4"
        with self.traffic("local Find, Structure and repeated opens"):
            self.command("find in loaded rows")
            self.find("Find in loaded rows", field, focused)
            self.paste("Cedar")
            self.find("1 row, 3 columns", table).focus()
            self.key("Home", "ctrl")
            self.key("Right")
            assert self.copy() == "Cedar"
            self.sql(f"UPDATE {SUBJECT} SET label='Cedar Grove' WHERE id=5")
            for width, height in ((760, 540), (980, 600), (1280, 800), (1440, 880)):
                resize(self, width, height)
                self.check_bar(width, "Data", "Structure", "Previous table page", "Next table page",
                               "Clear Find", "Table actions")
                assert self.find("Find in loaded rows", field).bounds()[2] >= 96
                self.snap(f"data-{width}")
                self.press("Structure")
                self.find(INDEX)
                self.check_bar(width, "Data", "Structure", "Refresh structure", "Table actions")
                self.press("Copy DDL")
                ddl = self.run("wl-paste", "-n")
                assert SUBJECT in ddl and "customer,code" in ddl and "memo" not in ddl
                self.find("Rename…", button)
                self.snap(f"structure-{width}")
                self.press("Data")
                self.find("label: Cedar", table, focused)
                assert self.copy() == "Cedar"
            self.press("Structure")
            self.command("find in structure")
            self.find("Search columns", field, focused)
            self.paste("Montréal")
            self.find(INDEX)
            self.press("Table actions")
            self.find("Refresh structure")
            self.key("Escape")
            self.pick(True)
            self.find("label: Cedar", table, focused)
            assert self.copy() == "Cedar"
            self.pick()
            assert self.copy() == "Cedar"
            self.press("Structure")
            assert self.find("Search columns", field).text() == "Montréal"
            self.press("Clear")
            self.press("Data")
            assert self.copy() == "Cedar"
        with self.traffic("explicit Data refresh", 6, 1, 1):
            self.press("Refresh table")
            self.find("selection cleared")
            self.find("1 row, 3 columns", table, focused)
            self.key("Home", "ctrl")
            self.key("Right")
            assert self.copy() == "Cedar Grove"
            self.press("Clear Find")
        with self.traffic("new preference and local switches"):
            self.change_size()
            self.press("Structure")
            self.press("Data")
            self.find("Page 2 · 3 loaded")
        with self.traffic("new size resets offset", 6, 1, 1):
            self.press("Next table page")
            assert self.first(2) == "1"
        self.sql(f"ALTER TABLE {SUBJECT} ADD COLUMN memo TEXT")
        with self.traffic("Structure refresh", 4, 0, 1):
            self.press("Structure")
            self.press("Copy DDL")
            assert "memo" not in self.run("wl-paste", "-n")
            self.press("Refresh structure")
            self.find("Columns changed")
            self.press("Copy DDL")
            assert "memo" in self.run("wl-paste", "-n")
        with self.traffic("Data after metadata replacement", 6, 1, 1):
            self.press("Data")
            assert self.first(2, 4) == "1"
        self.history(0)
        if self.pg:
            self.restricted()
        print("Local toggles and selection, changed row, page size, compact bars and refreshed definition passed")

    def restricted(self):
        # Privileges are changed only on this harness's disposable database.
        self.sql(f"""CREATE ROLE ledger_reader;
            GRANT SELECT ON {SUBJECT} TO ledger_reader;
            REVOKE SELECT ON pg_catalog.pg_constraint FROM PUBLIC;""")
        self.command("show sql editor")
        start = (f"BEGIN; UPDATE {SUBJECT} SET label='pending' WHERE id=1; SAVEPOINT rowboat_page; "
                 "SAVEPOINT rowboat_structure; SET LOCAL ROLE ledger_reader; SELECT pg_backend_pid()")
        assert not self.run_all(start, 1).get("error")
        self.find("Commit", button)
        self.command("show database")
        self.find("2 rows, 4 columns", table)
        self.cancel_reads("page")
        with self.traffic("restricted browse in caller transaction", 7, 1, 1):
            self.press("Refresh table")
            assert self.first(2, 4) == "1"
            self.key("Right")
            assert self.copy() == "pending"
            assert self.sql(f"SELECT label FROM {SUBJECT} WHERE id=1") == [["East"]]
        self.cancel_reads("structure")
        with self.traffic("denied explicit Structure read", 5, 0, 1):
            self.press("Refresh structure")
            self.find("permission denied")
            self.find("Commit", button)
        self.command("show sql editor")
        assert not self.run_all(f"SELECT current_user || ':' || label FROM {SUBJECT} WHERE id=1", 2).get("error")
        assert self.first_cell() == "ledger_reader:pending"
        # An abandoned inner savepoint with the same name would leave the
        # caller's SET LOCAL ROLE in effect after this rollback.
        for step, purpose in enumerate(("structure", "page"), 3):
            sql = f"SET LOCAL ROLE ledger_reader; ROLLBACK TO SAVEPOINT rowboat_{purpose}; SELECT current_user"
            assert not self.run_all(sql, step).get("error")
            for _ in range(2):
                self.key("Page_Down", "alt")
            assert self.first_cell() == "postgres"
        self.press("Rollback")
        self.find("Autocommit")
        self.history(4)
        assert self.sql(f"SELECT label FROM {SUBJECT} WHERE id=1") == [["East"]]
        assert self.probe.accepted == 3  # one regular session and two cancels

    def cancel_reads(self, purpose):
        backend = ("SELECT pid,state,query FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
                   "AND datname=current_database() AND backend_type='client backend'")
        (pid, status, _), = self.sql(backend)
        assert status == "idle in transaction"
        regular = purpose == "page"
        sessions = self.probe.accepted
        for phase in ("SAVEPOINT", "definition", "RELEASE"):
            if phase == "definition":
                self.probe.hold_columns = True
                seen, release = self.probe.column_reply, self.probe.release_column
                self.probe.cancelled.clear()
                sessions += 1
            else:
                seen, release = self.probe.tag_seen, self.probe.release_tag
                self.probe.hold_tag = phase.encode() + b"\0"
            seen.clear()
            release.clear()
            definitions = int(phase != "SAVEPOINT")
            pages = definitions if regular else 0
            exchanges = 3 + 2 * (pages + definitions)
            with self.traffic(f"Stop {purpose} during {phase}", exchanges, pages, definitions):
                try:
                    self.press("Refresh table" if regular else "Structure" if phase == "SAVEPOINT" else "Refresh structure")
                    wait(seen.is_set, f"Missing {phase} reply")
                    self.press("Stop")
                    self.find("Cancelling operation")
                    if phase == "definition":
                        wait(self.probe.cancelled.is_set, "No PostgreSQL cancellation")
                finally:
                    release.set()
                self.find("Commit", button)
                self.find("refresh cancelled" if regular else "Structure read cancelled")
                if regular:
                    self.find("2 prior")
                row, = self.sql(backend)
                assert row == [pid, "idle in transaction", f'RELEASE SAVEPOINT "rowboat_{purpose}"'], row
                assert self.probe.accepted == sessions
        self.history(1)
        print("Stop before rows, during metadata and during cleanup kept the same PostgreSQL transaction")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql(f"""CREATE TABLE {SUBJECT}(id INTEGER PRIMARY KEY, label TEXT NOT NULL,
                  "customer,code" INTEGER REFERENCES customers(id));
                  CREATE INDEX "{INDEX}" ON {SUBJECT}("customer,code",label);
                  INSERT INTO {SUBJECT} VALUES (1,'East',1),(2,'West',2),(3,'Silver',3),
                    (4,'Juniper',2),(5,'Cedar',1),(6,'Spruce',3),(7,'Balsam',1),(8,'Lake',1);""")
        self.probe = Probe(self.endpoint[0]) if self.pg else None
        with self.probe.serve() if self.pg else nullcontext() as port:
            state = self.data("state")
            state["preferences"] = {"page_size": 3, "interface_font_size": 16.0}
            if self.pg:
                state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            with self.window():
                self.check()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=("sqlite", "postgres", "all"), default="all")
    case = parser.parse_args().case
    if case in ("sqlite", "all"):
        grid["run"](Driver)
    if case in ("postgres", "all"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
