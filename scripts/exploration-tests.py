#!/usr/bin/env python3
"""Explore real loaded rows, draft SQL and compare plans on disposable databases."""
import argparse
from pathlib import Path
import runpy

tools = runpy.run_path(str(Path(__file__).with_name("query-tools-tests.py")))
grid, wait = tools["grid"], tools["wait"]
Atspi, button, field, table = (tools[k] for k in ("Atspi", "button", "field", "table"))
dialog = Atspi.Role.DIALOG
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]


class Driver(tools["Driver"]):
    def charts(self):
        query = "SELECT id, notes, amount FROM orders ORDER BY id"
        assert self.run_all(query, 1)["row_count"] == 4
        self.find("4 rows, 3 columns", table)
        self.command("quick charts")
        self.find("Quick charts", dialog)
        self.find("3 plotted")
        self.find("Choose Y · 3 · amount")
        self.snap("bars")
        self.find("Line", button).press()
        self.find("Grid order")
        self.snap("line")
        self.find("Scatter", button).press()
        self.find("Choose X · 1 · id", button).press()
        self.find("2 · notes", button).press()
        self.find("Choose two numeric axes")
        self.find("Choose X", button).press()
        self.find("1 · id", button).press()
        self.find("3 plotted")
        resize(self, 760, 540)
        self.snap("scatter")
        self.key("Escape")
        resize(self, 1280, 800)
        x, y, _, _ = self.find("4 rows, 3 columns", table).bounds()
        self.click(x+322, y+17, "button3")
        self.find("Profile column").press()
        self.find("Column profile", dialog)
        self.find("Choose Column · 3 · amount")
        self.find("1 · 25%")
        self.find("3 numeric")
        self.snap("profile")
        self.find("Choose Column", button).press()
        self.find("2 · notes", button).press()
        self.find("West · 2 · 50%")
        self.key("Escape")
        assert self.draft() == query
        assert len(self.data("state")["history"]) == 1
        self.find("SQL editor", field).focus()
        self.key("F6")
        self.key("Home", "ctrl")
        self.key("Down", "shift")
        self.key("Right", "shift")
        self.command("query this selection")
        wait(lambda: self.draft().startswith('WITH "selection"'), "Missing VALUES draft")
        assert self.sql(self.draft()) == [["10", "North's"], ["11", "East"]]
        assert len(self.data("state")["history"]) == 1

    def related(self):
        self.command("open table")
        self.text("orders")
        self.key("Return")
        self.find("4 rows, 4 columns", table)
        self.key("Home", "ctrl")
        self.key("Right")
        self.key("Down", "shift")
        self.command("query this selection")
        sql = self.draft()
        assert '"id" = 10' in sql and '"id" = 11' in sql, sql
        assert sorted(row[0] for row in self.sql(sql)) == ["10", "11"]
        self.snap("draft")
        self.find("orders", button).press()
        self.find("4 rows, 4 columns", table)
        self.key("Home", "ctrl")
        self.key("Down", "shift")
        self.command("related rows")
        self.find("Query parents", button, timeout=5).press()
        sql = self.draft()
        assert '"customers"' in sql and sorted(row[0] for row in self.sql(sql)) == ["1", "2"], sql
        assert len(self.data("state")["history"]) == 1

    def timeline(self):
        self.find("Query 1", button).press()
        assert self.run_all("SELECT missing_column FROM orders", 2)["error"]
        self.editor("SELECT 9876")
        self.command("query timeline")
        self.find("Query timeline", dialog)
        self.find("2 executions")
        self.find("missing_column")
        self.snap("timeline")
        rows = [n for n in self.tree() if n.name == "Restore in new tab"]
        assert len(rows) == 2
        max(rows, key=lambda n: n.bounds()[1]).press()
        assert self.draft() == "SELECT id, notes, amount FROM orders ORDER BY id"
        self.find("Query 1", button).press()
        assert self.draft() == "SELECT 9876" and len(self.data("state")["history"]) == 2

    def plans(self):
        self.editor("SELECT * FROM orders")
        self.command("explain")
        self.find("Keep baseline", button, timeout=5).press()
        self.find("Release baseline", button)
        self.editor("SELECT SUM(amount) FROM orders GROUP BY notes ORDER BY notes")
        self.command("explain")
        self.find("Compare plans", button, timeout=5).press()
        self.find("Compare plans", dialog)
        self.find("1 changed" if self.pg else "1 added")
        self.find("Seq Scan" if self.pg else "USE TEMP B-TREE")
        self.find("Before")
        self.find("After")
        self.snap("plans")
        self.key("Escape")
        self.find("Release baseline", button).press()
        self.editor("SELECT * FROM orders")
        self.command("explain")
        self.find("Compare plans", button, timeout=5).press()
        self.find("1 changed" if self.pg else "1 removed")
        self.key("Escape")
        assert len(self.data("state")["history"]) == 2

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE orders(id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id),
                    amount INTEGER, notes TEXT);
                    INSERT INTO orders VALUES (10,1,-6,'North''s'),(11,2,7,'East'),
                    (12,1,NULL,'West'),(13,3,7,'West');""")
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("orders", timeout=8)
            self.charts()
            self.related()
            self.timeline()
            self.plans()
            self.quit()
            self.open("--connection", "Workshop")
            self.find("SQL editor", field, timeout=8)
            self.find("Query 1", button).press()
            self.command("query timeline")
            self.without("2 executions", "Restore in new tab")
            assert len(self.data("state")["history"]) == 2
            self.key("Escape")
            self.quit()
        print("Charts, profiles, selection and relationship SQL, timeline and plans passed:",
              "PostgreSQL" if self.pg else "SQLite")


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
