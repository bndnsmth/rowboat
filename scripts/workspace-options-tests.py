#!/usr/bin/env python3
"""Exercise document and column gestures, hover and guarded writes on private databases."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp

record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
grid, Atspi, wait = record["grid"], record["Atspi"], record["wait"]
button, dialog, field = record["button"], record["dialog"], record["field"]
selected = Atspi.StateType.SELECTED


class Driver(close["Driver"]):
    endpoint = ()
    hit = record["Driver"].hit

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return grid["desktop"]["Driver"].snap(self, f"workspace-{engine}-{name}")

    def point(self, x, y):
        self.run("swaymsg", "seat", "seat0", "hide_cursor", "0")
        screen = json.loads(self.run("swaymsg", "-rt", "get_outputs"))[0]["rect"]
        sp.run([self.root / "mouse", "move"], env=self.env, text=True, timeout=5, check=True,
               input=f"{x} {y} {screen['width']} {screen['height']}\n")

    def insight(self, sql, column, expected, capture):
        self.editor(sql)
        self.key("Escape")
        x, y, _, _ = self.find("SQL editor", field).bounds()
        self.point(x+58+int((column+.5)*9), y+22)
        self.find(expected, Atspi.Role.LABEL, timeout=5)
        self.snap(capture)

    def view(self):
        return self.data()["workspaces"][0]["view"]

    def production(self):
        self.command("connection settings")
        self.find("Connection settings", dialog)
        self.find("Production").press()
        self.find("Confirm writes in the desktop app", state=Atspi.StateType.CHECKED)
        self.snap("settings")
        next(n for n in self.tree() if n.name == "Save" and n.role == button).press()
        self.find("Connections", dialog)
        self.key("Escape")
        self.find("Confirm writes", Atspi.Role.LABEL)
        self.find("Production", button)
        assert self.data("state")["connections"][0]["safety"] == {"environment": "Production", "confirm_writes": True}

    def gestures(self):
        self.command("search explorer")
        self.key("d", "ctrl")
        self.find("Remove from Favorites", button)
        assert self.data("state")["favorites"][0]["table"]["name"] == "customers"
        self.hit("Remove from Favorites")
        wait(lambda: not self.data("state").get("favorites"), "Bookmark click did not remove the favorite")
        self.find("Query 1", button, selected)
        self.hit("Add to Favorites")
        self.find("Remove from Favorites", button)
        self.find("Query 1", button, selected)
        self.find("SQL editor", field).focus()
        self.table()
        table = self.find("customers", button, selected)
        tx, ty, tw, th = table.bounds()
        x, y, w, h = self.find("Query 1", button).bounds()
        assert tx > x
        self.drag(tx+tw//2, ty+th//2, x+w//2, y+h//2)
        wait(lambda: self.view().get("table_slots") == [0], "Table drag did not reorder the strip")
        tx, ty, tw, th = self.find("customers", button, selected).bounds()
        self.click(tx+tw//2, ty+th//2, "button3")
        self.find("Unpin tab", button)
        self.key("w", "ctrl")
        self.find("customers", button, selected)
        x, y, _, _ = self.find("3 rows, 5 columns", Atspi.Role.TABLE).bounds()
        self.drag(x+82, y+17, x+330, y+17)
        wait(lambda: self.layout().get("column_order") == [1, 2, 0, 3, 4], "Header drag lost column order")
        assert not self.layout()["order"]
        self.click(x+218, y+17, "button3")
        self.find("Freeze column").press()
        wait(lambda: self.layout().get("frozen") == [2], "Column did not freeze")
        self.click(x+85, y+56)
        assert self.copy() == "West"
        self.command("grid layouts")
        self.find("Grid layouts", dialog)
        self.find("Layout name", field).focus()
        self.text("Region first")
        self.snap("save")
        self.hit("Save current layout")
        self.find("Saved layout")
        assert self.data("state")["layouts"][0]["frozen"] == [2]
        self.command("grid layouts")
        self.hit("Reset columns")
        wait(lambda: not self.layout().get("frozen"), "Layout did not reset")
        self.command("grid layouts")
        self.find("Region first")
        self.hit("Apply")
        wait(lambda: self.layout().get("frozen") == [2], "Layout did not apply")
        self.snap("arranged")
        assert self.view()["pinned"] == 1
        self.find("Query 1", button).press()

    def guarded(self):
        record["resize"](self, 760, 540)
        sql = "UPDATE customers SET name='Reviewed' WHERE id=1"
        self.editor(sql)
        self.key("Return", "ctrl")
        self.find("Production · Confirm write", dialog)
        self.find("Cancel", button, Atspi.StateType.FOCUSED)
        self.snap("write-small")
        self.key("Return", "ctrl")
        self.find("Production · Confirm write", dialog)
        self.key("Escape")
        self.find("SQL editor", field)
        assert self.name() == "North Star" and not self.data("state").get("history")
        record["resize"](self, 1280, 800)
        self.hit("Begin")
        self.find("Commit", button)
        self.find("SQL editor", field).focus()
        self.key("Return", "ctrl")
        self.find("Production · Confirm write", dialog)
        self.hit("Run SQL")
        assert not self.entry(1).get("error")
        assert self.name() == "North Star"
        self.hit("Commit")
        self.find("Production · Confirm write", dialog)
        self.snap("commit")
        self.hit("Commit")
        self.find("Begin", button)
        assert self.name() == "Reviewed"

    def restored(self):
        self.open("--connection", "Workshop")
        self.find("Remove from Favorites", button, timeout=8)
        self.find("Unpin tab", button)
        self.find("Confirm writes", Atspi.Role.LABEL)
        query = self.find("Query 1", button, selected)
        assert self.find("Unpin tab", button).bounds()[0] < query.bounds()[0]
        assert self.find("SQL editor", field).text().startswith("UPDATE customers")
        self.table()
        assert self.copy() == "West"
        self.stage("After restart", "Staged")
        self.find("Apply change", button).press()
        self.find("Production · Confirm write", dialog)
        self.key("Escape")
        self.find("Review 1 change", dialog)
        assert self.name() == "Reviewed" and self.batches()[0]["phase"] == "Staged"
        self.find("Apply change", button).press()
        self.find("Production · Confirm write", dialog)
        self.snap("apply")
        self.hit("Apply changes")
        wait(lambda: not self.batches(), "The confirmed batch did not finish")
        assert self.name() == "After restart" and len(self.data("state")["history"]) == 1
        self.quit()

    def exercise(self):
        self.setup(*self.endpoint)
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("customers", timeout=8)
            self.production()
            self.insight("SELECT c.name FROM customers AS c", 10, "c.name  ·", "hover")
            self.insight("SELECT c.typo FROM customers AS c", 10, "Unknown column", "diagnostic")
            assert not self.data("state").get("history")
            self.gestures()
            self.guarded()
            self.quit()
            assert self.view()["pinned"] == 1 and self.view()["table_slots"] == [0]
            assert self.layout()["frozen"] == [2]
            self.restored()
        print("Native workspace options passed:", "PostgreSQL" if self.pg else "SQLite")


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
