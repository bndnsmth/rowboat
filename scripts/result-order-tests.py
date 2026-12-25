#!/usr/bin/env python3
"""Check ordering, physical row ownership and earlier results of interrupted SQL."""
import argparse
import json
from pathlib import Path
import runpy

clipboard = runpy.run_path(str(Path(__file__).with_name("clipboard-tests.py")))
grid, record, tsv = clipboard["grid"], clipboard["record"], clipboard["tsv"]
wait, button, field, dialog = record["wait"], record["button"], record["field"], record["dialog"]
VALUES = [["1", "20"], ["2", "10"], ["3", "NULL"],
          ["4", "9007199254740993"], ["5", "9007199254740992"], ["6", "-2"]]
QUERY = "SELECT a AS id, b AS id FROM numbers ORDER BY a"
SWAPPED = "SELECT b AS value, a AS row_key FROM numbers ORDER BY a DESC"


class Driver(clipboard["Driver"]):
    def snap(self, name):
        return record["Driver"].snap(self, "order-" + name)

    def assert_order(self, rows):
        self.key("a", "ctrl")
        actual = self.shortcut()
        assert actual == tsv(rows), (actual, rows)
        self.key("Home", "ctrl")
        return self.selected(1, 1).bounds()

    def local(self):
        self.sql("""CREATE TABLE numbers(a INTEGER PRIMARY KEY,b BIGINT);
          INSERT INTO numbers VALUES (1,20),(2,10),(3,NULL),(4,9007199254740993),(5,9007199254740992),(6,-2)""")
        assert self.run_all(QUERY, 1)["row_count"] == 6
        self.key("F6")
        x, y, _, _ = self.assert_order(VALUES)
        asc = [VALUES[i] for i in (2, 5, 1, 0, 4, 3)]
        for column, rows in [(1, asc), (1, asc[::-1]), (0, VALUES), (1, asc)]:
            self.click(x+86+120*column, y+17)
            self.assert_order(rows)
        self.snap("duplicate-headings")
        assert self.find("SQL editor", field).text() == QUERY
        self.editor(SWAPPED)
        self.command("run for editing")
        assert self.entry(2)["sql"] == SWAPPED
        self.find("Editable snapshot")
        self.key("F6")
        swapped = [[b, a] for a, b in VALUES]
        x, y, _, _ = self.assert_order(swapped[::-1])
        self.click(x+248, y+17)
        self.assert_order(swapped)
        self.find("Editable snapshot")
        self.history(2)
        self.snap("replacement")
        print("Duplicate headings, NULL and adjacent 54-bit integers, first ascending click and explicit rerun passed")

    def table_copy(self):
        self.table()
        x, y, _, _ = self.selected(1, 1).bounds()
        for ascending, first in [(True, "3"), (False, "2"), (True, "3")]:
            self.click(x+206, y+17)
            wait(lambda: self.layout().get("order") == [["name", ascending]], "Missing name-based server sort")
            self.key("Home", "ctrl")
            assert self.shortcut() == first
        self.key("Right")
        self.selected(1, 2)
        text = 'edited é\n\t"draft"'
        self.key("Return")
        self.find("Cell value · name", field, record["focused"])
        self.paste(text)
        self.key("Return", "ctrl")
        self.selected(1, 2)
        self.find("Original value · Cobalt Studio")
        wait(self.batches, "Table draft missing")
        marker, = self.batches()
        assert marker["phase"] == "Staged"
        change, = json.loads(marker["changes"])
        raw = dict(change["Update"]["original"])
        assert raw["name"] == {"Text": "Cobalt Studio"} and raw["id"] == {"Text": "3"}
        assert change["Update"]["values"] == [["name", {"Text": text}]]
        # PostgreSQL browse casts the boolean to text. A direct query uses
        # the native text protocol's shorter "t" and "f" representations.
        copied = self.formatted("copy row")
        assert copied == tsv([["3", text, "East", "true" if self.pg else "1", "East-Cobalt Studio"]]), copied
        self.command("review changes")
        self.find("Review 1 change", dialog)
        apply = self.find("Apply change", button).bounds()
        self.find("Hide SQL preview", button).press()
        self.find("Show SQL preview", button)
        self.find("Copy JSON", button).press()
        assert json.loads(self.contents()) == change and self.find("Apply change", button).bounds() == apply
        self.find("Revert all…", button).press()
        self.find("Cancel", button, record["focused"])
        self.find("Revert all changes", button)
        assert not any(n.role == button and n.name in ("Undo change", "Apply change", "Jump", "Copy JSON")
                       for n in self.tree())
        self.snap("confirm-revert")
        self.key("Return")
        self.find("Apply change", button)
        assert self.batches() == [marker]
        self.find("Undo change", button).press()
        wait(lambda: not self.batches(), "Undo kept the staged row")
        self.selected(1, 2)
        assert self.shortcut() == "Cobalt Studio"
        assert self.sql("SELECT name FROM customers WHERE id=3") == [["Cobalt Studio"]]
        self.history(2)
        print("Name-based server sort, staged table Copy row, exact evidence, disclosure, cancel and Undo passed")

    def exercise(self):
        self.setup(*self.endpoint)
        with self.window():
            self.local()
            self.table_copy()


class Interrupted(Driver):
    def count(self):
        return self.sql("SELECT count(*) FROM effects")[0][0]

    def statement(self, count, outcome, affected=1):
        self.find("Choose query result", button).press()
        self.key("Home")
        for _ in range(count):
            self.key("Down")
        self.key("Return")
        self.find(f"{count+1} of")
        result = "1 row affected" if affected == 1 else f"{affected} rows affected"
        self.find(result)
        self.find("Statement complete")
        self.find("Query " + outcome)
        self.find("Query timing", button).press()
        details = self.details(f"statement-{outcome}-{count}")
        assert "Result complete · query " + outcome in details, details
        line, = [line for line in details.splitlines() if line.startswith("Result ") and " of " in line]
        assert result in line and " ms SQL / fetch" in line and "commit" not in line, details
        assert " ms transaction check" in details and " ms namespace verification" in details, details

    def exercise(self):
        self.setup()
        with self.window():
            entry = self.run_all("CREATE TABLE effects(id INTEGER PRIMARY KEY); INSERT INTO effects VALUES(1); "
                                 "SELECT 42 AS empty WHERE 0; SELECT * FROM missing_result", 1)
            assert "missing_result" in entry["error"] and self.count() == "1"
            self.find("Query failed · 3 complete results")
            self.statement(0, "failed", 0)
            self.statement(1, "failed")
            entry = self.run_all("BEGIN; INSERT INTO effects VALUES(2); SELECT * FROM missing_result", 2)
            assert "missing_result" in entry["error"]
            self.statement(1, "failed")
            assert not self.run_all("ROLLBACK", 3).get("error") and self.count() == "1"
            self.editor("INSERT INTO effects VALUES(3); WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL "
                        "SELECT x+1 FROM n WHERE x<1000000000) SELECT sum(x) FROM n")
            self.key("Return", "ctrl", "shift")
            wait(lambda: self.count() == "2", "The first statement was not visible before cancellation")
            self.find("Stop", button).press()
            assert "cancel" in self.entry(4)["error"].lower()
            self.find("Query cancelled · 1 complete result")
            self.statement(0, "cancelled")
            assert self.run_all("SELECT count(*) FROM effects", 5)["row_count"] == 1
            assert self.first_cell() == "2" and self.count() == "2"
        print("SQLite: completed DML before a later error, rollback or cancellation, timing, counts and reuse passed")


class InterruptedPostgres(Interrupted):
    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE TABLE effects(id INTEGER PRIMARY KEY)")
        with self.window():
            self.run_all("SELECT pg_backend_pid()", 1)
            pid = self.first_cell()
            assert pid.isdigit()
            # An uncommitted multi-statement Simple Query rolls back as one
            # unit. Rowboat must retain each CommandComplete it did see.
            entry = self.run_all("INSERT INTO effects VALUES (1); SELECT 42 AS empty WHERE false; "
                                 "SELECT * FROM missing_result", 2)
            assert "missing_result" in entry["error"] and self.count() == "0"
            self.find("Query failed · 2 complete results")
            self.statement(0, "failed")
            entry = self.run_all("BEGIN; INSERT INTO effects VALUES(2); SELECT * FROM missing_result", 3)
            assert "missing_result" in entry["error"] and self.count() == "0"
            self.statement(1, "failed")
            self.find("Failed transaction · Roll back before continuing")
            self.find("Rollback", button).press()
            self.find("Begin", button)
            # Send enough bytes for PostgreSQL to flush the earlier command
            # tags to libpq before the sleeping statement is cancelled.
            self.editor("BEGIN; INSERT INTO effects VALUES (3); COMMIT; SELECT repeat('x',32768); SELECT pg_sleep(30)")
            self.key("Return", "ctrl", "shift")
            wait(lambda: self.count() == "1", "Explicit COMMIT was not visible")
            self.find("Choose query result", button).press()
            self.key("Home")
            self.key("Down")
            self.key("Return")
            self.find("1 row affected")
            self.find("Result complete · query still running")
            self.find("Stop", button).press()
            assert "cancel" in self.entry(4)["error"].lower()
            self.find("Query cancelled")
            self.statement(1, "cancelled")
            assert self.count() == "1"
            assert not self.run_all("SET statement_timeout = '200ms'", 5).get("error")
            entry = self.run_all("INSERT INTO effects VALUES(4); SELECT repeat('x',32768); SELECT pg_sleep(5)", 6)
            assert "timeout" in entry["error"] and self.count() == "1"
            self.statement(0, "timed out")
            assert not self.run_all("SET statement_timeout = 0; SELECT pg_backend_pid()", 7).get("error")
            self.find("Choose query result · 1 of 2")
            self.key("Page_Down", "alt")
            assert self.first_cell() == pid and self.sql("SELECT id FROM effects") == [["3"]]
            self.history(7)
        print("PostgreSQL: implicit and caller rollback, confirmed COMMIT before Stop, timeout and same backend passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=("sqlite", "postgres", "interrupt", "pg-interrupt", "all"), default="all")
    args = parser.parse_args()
    if args.case in ("sqlite", "all"):
        grid["run"](Driver)
    if args.case in ("postgres", "all"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
    if args.case in ("interrupt", "all"):
        grid["run"](Interrupted)
    if args.case in ("pg-interrupt", "all"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            InterruptedPostgres.endpoint = db
            grid["run"](InterruptedPostgres)
