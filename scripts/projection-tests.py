#!/usr/bin/env python3
"""Check per-result display order, parked tables and evidence on Back/Forward."""
import argparse
import json
from pathlib import Path
import runpy

clip = runpy.run_path(str(Path(__file__).with_name("clipboard-tests.py")))
grid, record = clip["grid"], clip["record"]
wait, table, dialog = record["wait"], record["table"], record["dialog"]
focused, selected = record["focused"], record["Atspi"].StateType.SELECTED
SQL = ("SELECT 3 AS id,2 AS n,0 AS n UNION ALL SELECT 2,1,5 UNION ALL SELECT 1,1,4;"
       "SELECT 7 AS id,8 AS n,9 AS n")
DRAFT = "DELETE FROM child; -- unsubmitted"
ORDER = [["p", True], ["note", True]]


class Driver(clip["Driver"]):
    def snap(self, name):
        return record["Driver"].snap(self, "projection-" + name)

    def column(self, query, choice):
        self.command("columns")
        self.find("Columns", dialog)
        self.paste(query)
        self.find(choice, state=selected)
        self.key("Return")

    def exact(self, expected):
        self.key("a", "ctrl")
        value = self.shortcut()
        assert value == expected, (value, expected)
        self.key("Home", "ctrl")
        return self.selected(1, 1).bounds()[:2]

    def local(self):
        assert not self.run_all(SQL, 1).get("error")
        self.find("Choose query result · 1 of 2")
        self.key("Page_Down", "alt")
        self.find("2 of 2")
        self.key("F6")
        self.exact("7\t8\t9")
        self.key("Page_Up", "alt")
        self.find("1 of 2")
        x, y = self.exact("3\t2\t0\n2\t1\t5\n1\t1\t4")
        self.click(x+205, y+16)
        self.modified_click("shift", x+317, y+16)
        self.exact("1\t1\t4\n2\t1\t5\n3\t2\t0")
        self.column("hide n", "Hide n · Column 2")
        self.find("3 rows, 2 columns", table, focused)
        self.exact("1\t4\n2\t5\n3\t0")
        self.key("Right", "shift")
        assert self.shortcut() == "1\t4"
        self.key("Page_Down", "alt")
        self.find("1 row, 3 columns", table, focused)
        self.exact("7\t8\t9")
        self.key("Page_Up", "alt")
        self.selected(1, 2)
        assert self.shortcut() == "1\t4"
        self.snap("local")
        self.modified_click("ctrl", x+205, y+16)
        self.exact("3\t0\n2\t5\n1\t4")
        self.column("show all", "Show all columns")
        self.exact("3\t2\t0\n2\t1\t5\n1\t1\t4")
        self.editor(DRAFT)
        self.history(1)
        print("Duplicate headings: local multi-sort, hidden-column copy, independent selection and original order passed")

    def view(self):
        return self.data()["workspaces"][0]["view"]

    def open_table(self, name, preview, names, slot):
        self.command("open table")
        self.text(name)
        self.key("Return", *(["alt"] if preview else []))

        def ready():
            v = self.view()
            return (v["on_table"] and [t["table"]["name"] for t in v["tables"]] == names and
                    v.get("preview") == slot and v["tables"][v["selected"]]["table"]["name"] == name)

        wait(ready, f"Expected {name} in {names}, preview {slot}")
        self.find("rows,", table, focused)

    def child(self):
        self.selected(3, 2)
        assert self.shortcut() == "note"
        self.find("Record 3")
        self.hit("Copy value · original · column 3")
        assert self.contents() == "7"
        self.find("Row 3, column 2", table).focus()
        assert self.shortcut() == "note"

    def park(self):
        self.open_table("parent", True, ["parent"], 0)
        self.open_table("child", True, ["child"], 0)
        self.open_table("child", False, ["child"], None)
        x, y = self.exact("2\taaa\t3\n1\tother\t6\n2\tnote\t7\n2\tnote\t9")
        self.click(x+90, y+17)
        wait(lambda: self.layout().get("order") == ORDER[:1], "Missing first server sort")
        self.modified_click("shift", x+205, y+17)
        wait(lambda: self.layout().get("order") == ORDER, "Missing secondary server sort")
        self.exact("1\tother\t6\n2\taaa\t3\n2\tnote\t7\n2\tnote\t9")
        self.drag(x+272, y+17, x+332, y+17)
        wait(lambda: self.layout()["widths"][1] > 140, "Column width did not change")
        self.column("freeze", "Freeze primary keys")
        self.exact("6\t1\tother\n3\t2\taaa\n7\t2\tnote\n9\t2\tnote")
        self.column("hide p", "Hide p · Column 1")
        self.exact("6\tother\n3\taaa\n7\tnote\n9\tnote")
        self.key("Down")
        self.key("Down")
        self.key("Right")
        self.command("inspect record")
        self.child()
        wait(lambda: (self.layout().get("inspector") or {}).get("open"), "Inspector not stored")
        self.original = self.layout()
        assert self.original["freeze"] and self.original["hidden"] == [0]
        both = ["child", "parent"]
        self.open_table("parent", True, both, 1)
        self.open_table("child", False, both, 1)
        self.open_table("child", True, both, 1)
        self.open_table("parent", False, both, None)
        self.open_table("child", False, both, None)
        assert self.layout() == self.original
        self.child()
        self.snap("restored")
        print("Preview reuse, Keep, multi-key browse, resizing, freeze, hidden FK and inspector survived a table switch")

    def follow(self, dimensions):
        self.command("related rows")
        self.find("Related rows", dialog)
        self.find("Foreign key 1 ·", state=selected)
        self.key("Return")
        self.find(dimensions, table, focused)

    def back(self, dimensions):
        self.key("Left", "alt")
        self.find(dimensions, table, focused)

    def travel(self):
        self.follow("1 row, 2 columns")
        assert self.shortcut() == "2"
        self.key("Right")
        assert self.shortcut() == "two"
        self.follow("3 rows, 3 columns")
        matching = "2\taaa\t3\n2\tnote\t7\n2\tnote\t9"
        self.exact(matching)
        self.back("1 row, 2 columns")
        assert self.shortcut() == "two"
        self.back("4 rows, 2 columns")
        self.child()
        wait(lambda: self.layout() == self.original, "Layout changed on Back")
        self.key("Right", "alt")
        self.find("1 row, 2 columns", table, focused)
        self.key("Right", "alt")
        self.find("3 rows, 3 columns", table, focused)
        self.exact(matching)
        self.sql("UPDATE parent SET label='changed' WHERE id=2;DELETE FROM child WHERE id=7")
        for dimensions in ("1 row, 2 columns", "3 rows, 2 columns"):
            self.back(dimensions)
            self.find("original row changed, missing or unverified · selection cleared")
            assert "Row " not in self.find(dimensions, table, focused).name
            self.run("wl-copy", "unchanged")
            assert self.shortcut() == "unchanged"
        self.find("Select a cell to inspect")
        self.snap("withdrawn")
        self.exact("6\tother\n3\taaa\n9\tnote")
        self.command("show sql editor")
        assert self.find("SQL editor", record["field"], focused).text() == DRAFT
        assert self.entry(1)["sql"] == SQL and self.sql("SELECT count(*) FROM child") == [["3"]]
        assert "changed" not in json.dumps(self.view())
        print("Back/Forward restored the exact row, rejected updated and deleted rows and never ran the draft")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE parent(id INTEGER PRIMARY KEY,label TEXT);
        CREATE TABLE child(p INTEGER REFERENCES parent(id),note TEXT,id INTEGER PRIMARY KEY);
        INSERT INTO parent VALUES (1,'one'),(2,'two');
        INSERT INTO child VALUES(2,'note',7),(1,'other',6),(2,'note',9),(2,'aaa',3)""")
        with self.window():
            self.local()
            self.park()
            self.travel()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Driver)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
