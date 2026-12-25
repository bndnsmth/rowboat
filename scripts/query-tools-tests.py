#!/usr/bin/env python3
"""Exercise SQL editing, comparison and grid tools in two private native workspaces."""
import argparse
from pathlib import Path
import runpy

options = runpy.run_path(str(Path(__file__).with_name("workspace-options-tests.py")))
grid, wait = options["grid"], options["wait"]
Atspi, field, button = options["Atspi"], options["field"], options["button"]
table, label = Atspi.Role.TABLE, Atspi.Role.LABEL


class Driver(options["Driver"]):
    def draft(self):
        return self.find("SQL editor", field).text()

    def smart(self, action):
        self.find("Smart SQL actions", button, timeout=5).press()
        self.find(action, button).press()

    def sql_actions(self):
        self.command("search explorer")
        self.hit("Generate SELECT ·")
        ns = "public" if self.pg else "main"
        query = f'SELECT *\nFROM "{ns}"."customers"\nLIMIT 100;'
        assert self.draft() == query, self.draft()
        self.smart("Expand SELECT *")
        assert '"customers"."id", "customers"."name"' in self.draft()
        self.key("z", "ctrl")
        assert self.draft() == query
        self.editor("SELECT c.nmae FROM customers c")
        self.find("Smart SQL actions", button, timeout=5)
        self.command("correct nmae")
        assert self.draft() == 'SELECT c."name" FROM customers c'
        self.editor("SELECT o.* FROM orders o JOIN customers c")
        self.find("Smart SQL actions", button, timeout=5).press()
        self.find("Suggest JOIN", button)
        self.snap("smart")
        self.hit("Suggest JOIN")
        assert self.draft().endswith(' ON "o"."customer_id" = "c"."id"'), self.draft()
        assert not self.data("state").get("history")
        self.smart("Expand SELECT o.*")
        assert self.draft().startswith('SELECT o."id", "o"."customer_id"')
        self.key("Return", "ctrl")
        assert self.entry(1)["row_count"] == 3

    def stats(self):
        self.command("open table")
        self.text("orders")
        self.key("Return")
        self.find("3 rows, 4 columns", table, timeout=5)
        self.key("Home", "ctrl")
        self.key("Down", "shift")
        self.key("Down", "shift")
        self.hit("Clipboard actions")
        self.find("Copy as IN list", button).press()
        assert self.run("wl-paste", "-n") == "IN (10, 11, 12)"
        self.key("Right", "shift")
        self.key("Right", "shift")
        self.snap("statistics")
        for action, value in [("Selected", "9"), ("Sum", "50"), ("Avg", "6.25"), ("NULL", "1")]:
            self.hit(f"Copy {action} · {value}")
            assert self.run("wl-paste", "-n") == value
        for kind in ("where", "values", "insert"):
            self.command("copy as " + kind)
            text = self.run("wl-paste", "-n")
            if kind == "where":
                assert '"amount" IS NULL' in text and self.sql(f"SELECT COUNT(*) FROM orders {text}")[0][0] == "3"
            elif kind == "values":
                assert text.startswith("VALUES ") and len(self.sql(text)) == 3
            else:
                assert text.startswith("INSERT INTO ") and '"orders" ("id", "customer_id", "amount")' in text
        self.key("Home", "ctrl")
        self.key("Right")
        self.key("Right")
        self.key("Right")
        self.command("copy as values")
        text = self.run("wl-paste", "-n")
        assert self.sql(text) == [["North's"]], text

    def peek(self):
        x, y, _, _ = self.find("3 rows, 4 columns", table).bounds()
        self.point(x+170, y+53)
        self.find("Open referenced row ·", button, timeout=5)
        self.find("North Star", label)
        self.snap("peek")
        self.hit("Open referenced row ·")
        self.find("1 row, 5 columns", table, timeout=5)
        self.key("Left", "alt")
        self.find("3 rows, 4 columns", table)
        self.point(x+170, y+80)
        self.find("Saffron Press", label, timeout=5)
        self.point(10, 10)
        wait(lambda: all("Open referenced row ·" not in n.name for n in self.tree()), "Stale preview")

    def compare(self):
        self.find("Query 1", button).press()
        query = "SELECT id, amount FROM orders ORDER BY id"
        assert self.run_all(query, 2)["row_count"] == 3
        self.sql("""UPDATE orders SET amount=99 WHERE id=11;
                    DELETE FROM orders WHERE id=10;
                    INSERT INTO orders VALUES(14,1,1,'new');""")
        self.hit("Run options")
        self.hit("Run & Compare")
        assert self.entry(3)["sql"] == query
        for text in ("1 added", "1 removed", "1 changed", "1 unchanged", "ms  →  After"):
            self.find(text, label, timeout=5)
        self.hit("Changed · 11")
        self.find("Copy replacement · amount · 99", button)
        self.snap("changes")
        self.hit("Return to live")
        self.find("3 rows, 2 columns", table)
        self.editor("SELECT missing_field FROM orders")
        self.command("run and compare")
        assert self.entry(4).get("error")
        self.command("pinned snapshots")
        self.find("Pinned results", Atspi.Role.DIALOG)
        self.find("Before 3", button)
        assert self.copy() == "11"
        self.key("Escape")

    def types(self):
        sql = ("SELECT 42 AS n, '0042' AS postal, 42.0 AS exact_value, NULL AS missing, "
               + ("TRUE AS b, decode('00ff','hex') AS bytes" if self.pg else "X'00ff' AS bytes"))
        assert self.run_all(sql, 5)["row_count"] == 1
        self.find(f"1 row, {6 if self.pg else 5} columns", table, timeout=5)
        self.key("F6")
        self.key("Home", "ctrl")
        self.key("End", "shift")
        self.find("Copy Sum · 84", button)
        self.find("Copy Avg · 42", button)
        self.find("Copy NULL · 1", button)
        self.command("copy as values")
        values = self.run("wl-paste", "-n")
        if self.pg:
            assert values == "VALUES (42, E'0042', 42.0, NULL, TRUE, decode('00ff', 'hex'))", values
        else:
            assert values == "VALUES (42, '0042', 42.0, NULL, X'00ff')", values
        assert self.sql(values) == self.sql(sql)
        self.command("copy as insert")
        assert self.run("wl-paste", "-n").startswith('INSERT INTO "target_table" ("n", "postal"')

    def timers(self):
        self.hit("Begin")
        self.find("Transaction open · 00:01", label, timeout=4)
        self.snap("transaction")
        self.hit("Connections · Manage connections")
        self.find("Write SQL offline").press()
        self.find("2 open workspaces", button)
        self.find("TX open 00:", button)
        self.snap("background")
        options["record"]["resize"](self, 760, 540)
        self.find("Open transaction in", button)
        self.snap("background-small")
        self.hit("2 open workspaces")
        self.find("Workspaces and windows", state=Atspi.StateType.EXPANDED)
        self.find("TX open 00:", Atspi.Role.CHECK_BOX)
        self.snap("workspace-menu")
        self.key("Escape")
        options["record"]["resize"](self, 1280, 800)
        self.hit("TX open 00:")
        self.find("Rollback", button)
        assert not self.run_all("SAVEPOINT s; ROLLBACK TO s; RELEASE s", 6).get("error")
        assert "00:00" not in self.find("Transaction open ·", label).name
        restart = "ROLLBACK AND CHAIN" if self.pg else "ROLLBACK; BEGIN"
        assert not self.run_all(restart, 7).get("error")
        self.find("Transaction open · 00:00", label)
        self.hit("Rollback")
        self.find("Begin", button)
        self.command("preferences")
        self.find("Results").press()
        for title, value in (("Amber warning after", "2"), ("Red alert after", "6")):
            self.find(title, field).focus()
            self.key("a", "ctrl")
            self.text(value)
        self.snap("thresholds")
        self.find("Save", button).press()
        wait(lambda: self.data("state")["preferences"].get("transaction_alert_minutes") == 6, "Missing alert threshold")
        assert self.data("state")["preferences"]["transaction_warn_minutes"] == 2

    def guarded_compare(self):
        self.production()
        before = "SELECT id, amount FROM orders WHERE id=11"
        assert self.run_all(before, 8)["row_count"] == 1
        write = "UPDATE orders SET amount=amount+1 WHERE id=11 RETURNING id, amount"
        self.editor(write)
        self.command("run and compare")
        self.find("Production · Confirm write", Atspi.Role.DIALOG)
        self.key("Escape")
        assert len(self.data("state")["history"]) == 8 and self.sql(before) == [["11", "99"]]
        self.command("run and compare")
        self.find("Production · Confirm write", Atspi.Role.DIALOG)
        self.hit("Run SQL")
        assert self.entry(9)["sql"] == write
        self.find("1 changed", label, timeout=5)
        self.find("Copy replacement · amount · 100", button)
        self.hit("Return to live")
        assert self.sql(before) == [["11", "100"]]

    def dynamic_compare(self):
        assert self.run_all("SELECT 1 AS id, 42 AS n", 10)["row_count"] == 1
        self.editor("SELECT 1 AS id, '42' AS n")
        self.command("run and compare")
        assert self.entry(11)["row_count"] == 1
        self.find("1 changed", label)
        self.find("Copy original · n · 42", button)
        self.hit('Copy replacement · n · "42"')
        assert self.run("wl-paste", "-n") == "42"
        self.hit("Return to live")

    def dynamic_peek(self):
        self.command("open table")
        self.text("typed_children")
        self.key("Return")
        for offset, expected in ((53, "Numeric key"), (80, "Text key")):
            x, y, _, _ = self.find("2 rows, 2 columns", table, timeout=5).bounds()
            self.point(x+170, y+offset)
            self.find(expected, label, timeout=5)
            self.hit("Open referenced row ·")
            self.find("1 row, 2 columns", table, timeout=5)
            if offset == 53:
                self.command("edit table filters")
                self.find("Editing the number switches to text.", label)
                self.snap("typed-filter")
                self.key("Escape")
            self.key("Home", "ctrl")
            self.key("Right")
            assert self.copy() == expected
            self.key("Left", "alt")
        self.find("2 rows, 2 columns", table, timeout=5)

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE orders(id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id),
                    amount INTEGER, notes TEXT);
                    INSERT INTO orders VALUES (10,1,6,'North''s'),(11,2,7,'East'),(12,1,NULL,'West');""")
        if not self.pg:
            self.sql("""CREATE TABLE typed_parents(id PRIMARY KEY, label TEXT);
                        INSERT INTO typed_parents VALUES(42,'Numeric key'),('42','Text key');
                        CREATE TABLE typed_children(id INTEGER PRIMARY KEY, ref REFERENCES typed_parents(id));
                        INSERT INTO typed_children VALUES(1,42),(2,'42');""")
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("orders", timeout=8)
            self.sql_actions()
            self.stats()
            self.peek()
            self.compare()
            self.types()
            self.timers()
            self.guarded_compare()
            if not self.pg:
                self.dynamic_compare()
                self.dynamic_peek()
            self.quit()
        print("Native query tools passed:", "PostgreSQL" if self.pg else "SQLite")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=("sqlite", "postgres", "all"), default="all")
    case = parser.parse_args().case
    if case in ("sqlite", "all"):
        grid["run"](Driver)
    if case in ("postgres", "all"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
