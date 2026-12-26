#!/usr/bin/env python3
"""SQL search, revision comparison and drill-down in isolated workspaces."""
import argparse
from pathlib import Path
import runpy

tools = runpy.run_path(str(Path(__file__).with_name("query-tools-tests.py")))
grid = tools["grid"]
Atspi, button, field, table = (tools[k] for k in ("Atspi", "button", "field", "table"))
focused = Atspi.StateType.FOCUSED
dialog = Atspi.Role.DIALOG
query = "SELECT id, notes, amount\nFROM orders\nORDER BY id"


class Driver(tools["Driver"]):
    def search(self):
        self.editor(query)
        self.key("Home", "ctrl")
        self.key("f", "ctrl")
        self.find("Find in SQL", field, focused)
        self.text("ID")
        self.find("1 of 2")
        self.find("Match case").press()
        self.find("0 of 0")
        self.find("Match case", state=Atspi.StateType.CHECKED).press()
        self.find("Whole word").press()
        self.find("Whole word", state=Atspi.StateType.CHECKED)
        self.find("Find in SQL", field).focus()
        self.key("Return")
        self.find("2 of 2")
        self.key("Return", "shift")
        self.find("1 of 2")
        self.key("Escape")
        self.find("SQL editor", field, focused)
        self.key("h", "ctrl")
        self.find("Find in SQL", field, focused)
        self.text("id")
        self.find("Replace with", field).focus()
        self.text("amount")
        self.snap("find")
        self.hit("Replace all")
        assert self.draft() == query.replace("id", "amount")
        self.hit("Close SQL Find")
        self.key("z", "ctrl")
        assert self.draft() == query and not self.data("state").get("history")

    def filters(self):
        assert self.run_all(query, 1)["row_count"] == 4
        self.find("SQL editor", field).focus()
        self.key("Home", "ctrl")
        self.key("f", "ctrl")
        self.find("Find in SQL", field, focused)
        self.text("orders")
        self.find("1 of 1")
        self.key("Return", "ctrl")
        self.key("Escape")
        x, y, _, _ = self.find("4 rows, 3 columns", table).bounds()
        self.click(x+210, y+51+2*27, "button3")
        self.find("Exclude this value", button).press()
        self.find("2 rows, 3 columns", table, focused)
        assert self.copy() == "10"
        self.hit("Clear all")
        x, y, _, _ = self.find("4 rows, 3 columns", table).bounds()
        self.click(x+210, y+51+2*27, "button3")
        self.find("Keep only this value", button).press()
        self.find("2 rows, 3 columns", table, focused)
        self.key("f", "ctrl")
        self.find("Find in loaded rows", field, focused)
        self.text("12")
        self.find("1 row, 3 columns", table)
        self.key("Escape")
        self.find("2 rows, 3 columns", table)
        self.command("filter loaded rows")
        self.find("Filter loaded rows", dialog)
        self.find("Choose Column", button).press()
        self.find("3 · amount", button).press()
        self.hit("Number range")
        self.find("Minimum", field, focused)
        self.text("5")
        self.snap("filter")
        self.hit("Add filter")
        self.find("1 row, 3 columns", table, focused)
        assert self.copy() == "13"
        self.snap("filtered")
        self.hit("Remove amount")
        self.find("2 rows, 3 columns", table)
        self.hit("Clear all")
        self.find("4 rows, 3 columns", table)

    def drill(self):
        for kind in ("Line", "Scatter"):
            self.command("quick charts")
            self.hit(kind)
            # The first point is the lower left one for either X axis.
            _, y, _, h = min(n.bounds() for n in self.tree() if n.name == "-6" and n.role == Atspi.Role.LABEL)
            left, _, _, _ = self.find("Choose X", button).bounds()
            self.click(left+111, y+h//2)
            self.find("Row 1, column 3", table, focused)
            assert self.copy() == "-6"
        self.command("quick charts")
        self.find("Quick charts", dialog)
        self.hit("Reveal row 4")
        self.find("Row 4, column 3", table, focused)
        assert self.copy() == "7"
        self.command("profile column")
        self.find("Show rows with SQL NULL", button).press()
        self.find("1 row, 3 columns", table, focused)
        assert self.copy() == "12"
        self.hit("Clear all")
        self.key("Home", "ctrl")
        self.key("Right")
        self.command("profile column")
        self.find("Show West", button).press()
        self.find("2 rows, 3 columns", table)
        self.hit("Clear all")
        self.key("Home", "ctrl")
        self.key("Right")
        self.key("Right")
        self.command("profile column")
        self.find("Show interval 8", button).press()
        self.find("2 rows, 3 columns", table)
        self.hit("Clear all")
        assert len(self.data("state")["history"]) == 1

    def newest(self, title):
        controls = [n for n in self.tree() if n.role == button and n.name == title]
        assert len(controls) == 2, controls
        min(controls, key=lambda n: n.bounds()[1]).press()

    def revisions(self):
        second = query.replace("ORDER BY", "WHERE amount > 0\nORDER BY")
        assert self.run_all(second, 2)["row_count"] == 2
        self.editor(second.replace("> 0", "< 0"))
        self.command("query timeline")
        self.newest("Compare with current")
        self.find("Compare SQL", dialog)
        self.find("1 changed")
        self.snap("diff")
        self.hit("Back to timeline")
        self.newest("Select for comparison")
        self.hit("Compare with run 2")
        self.find("1 removed")
        self.hit("Restore After")
        assert self.draft() == query
        self.find("Query 1", button).press()
        assert self.draft() == second.replace("> 0", "< 0")
        assert len(self.data("state")["history"]) == 2

    def view_sql(self):
        self.command("open table")
        self.text("orders")
        self.key("Return")
        self.find("4 rows, 3 columns", table, timeout=5)
        self.key("Home", "ctrl")
        self.key("Right")
        self.command("filter by this value")
        x, y, _, _ = self.find("1 row, 3 columns", table).bounds()
        self.click(x+315, y+16)
        self.find("1 row, 3 columns", table)
        self.click(x+90, y+16, "button3")
        self.find("Hide column", button).press()
        self.find("1 row, 2 columns", table)
        self.command("open as sql")
        sql = self.draft()
        assert sql.startswith('SELECT "notes", "amount"\n') and "North''s" in sql, sql
        assert '"amount" ASC, "__rowboat_source"."id"' in sql and "LIMIT 100 OFFSET 0" in sql, sql
        assert self.sql(sql) == [["North's", "-6"]]
        assert len(self.data("state")["history"]) == 2
        self.snap("view-sql")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE orders(id INTEGER PRIMARY KEY, notes TEXT, amount INTEGER);
                    INSERT INTO orders VALUES (10,'North''s',-6),(11,'East',7),
                    (12,'West',NULL),(13,'West',7);""")
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("orders", timeout=8)
            self.search()
            self.filters()
            self.drill()
            self.revisions()
            self.view_sql()
            self.quit()
        print("SQL search, filters, chart/profile drill-down, revisions and table SQL passed:",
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
