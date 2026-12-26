#!/usr/bin/env python3
"""Check visible session controls with long labels and the largest interface font."""
import json
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
grid, Atspi = stream["grid"], stream["Atspi"]
button, field = Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY
GROUP = "WWWWW Worldwide Warehouses · Montréal 雪"
SCHEMA = "WWWWW Worldwide Warehouses · West"


class Driver(stream["Driver"]):
    def check(self, label, *actions):
        stream["desktop"]["Driver"].snap(self, "bars-" + label)
        profile = self.find(GROUP, button, Atspi.StateType.SELECTED)
        assert "Workshop" in profile.name and profile.bounds()[2] >= 98, profile
        outside = []
        for name in actions:
            node = self.find(name, button)
            x, y, w, h = node.bounds()
            if x < 0 or x+w > self.width or y < 0 or y+h > self.height or w < 22 or h < 22:
                outside.append((name, (x, y, w, h)))
        assert not outside, (label, self.width, self.height, outside)
        for item in self.tree():
            if item.role != Atspi.Role.LABEL:
                continue
            x, y, w, h = item.bounds()
            # AT-SPI also lists scrolled inspector text below the window.
            if self.height-36 <= y < self.height or "127.0.0.1:" in item.name or item.name.startswith("PostgreSQL: column"):
                assert h <= 26 and y+h <= self.height, (label, item, (x, y, w, h))

    def hit(self, name):
        x, y, w, h = self.find(name, button).bounds()
        self.click(x+w//2, y+h//2)

    def size(self, width, height):
        resize(self, width, height)
        self.width, self.height = width, height

    def explorer(self):
        focus = Atspi.StateType.FOCUSED
        self.size(1280, 800)
        x, y, _, h = self.find("SQL editor", field).bounds()
        self.drag(x - 2, y + h // 2, x + 65, y + h // 2)
        wide = self.find("SQL editor", field).bounds()
        assert wide[0] > x + 40, (x, wide)
        self.command("search explorer")
        self.find("Filter objects", field, focus)
        self.text("cust")
        self.hit("Hide Explorer")
        self.find("Show Explorer", button)
        full = self.find("SQL editor", field, focus).bounds()
        assert full[0] < 5 and full[2] > wide[2] + 280, (wide, full)
        assert not any("Filter objects" in n.name for n in self.tree())
        self.key("b", "ctrl")
        self.find("Hide Explorer", button)
        assert self.find("Filter objects", field).text() == "cust"
        assert self.find("SQL editor", field, focus).bounds() == wide
        self.command("hide explorer")
        self.find("Show Explorer", button)
        self.command("search explorer")
        assert self.find("Filter objects", field, focus).text() == "cust"
        self.key("a", "ctrl")
        self.key("BackSpace")
        self.hover(GROUP)
        self.check("identity", "Hide Explorer")
        self.hit(GROUP)
        x, _, _, _ = self.find("New workspace", button).bounds()
        assert x < 100, x
        self.key("Escape")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql(f'CREATE SCHEMA "{SCHEMA}"')
        settings = self.data("state")
        settings["preferences"] = {"interface_font_size": 16.0, "query_row_limit": 2}
        settings["connections"][0]["group"] = GROUP
        (self.state / "state.json").write_text(json.dumps(settings))
        header = ("Connections", "1 open workspace", "Tools", "Query actions")
        selectors = ("Switch database · workbench", "Choose Explorer namespace · public")
        with self.window():
            self.find("customers")
            self.explorer()
            self.size(760, 540)
            self.find(GROUP, button, Atspi.StateType.SELECTED)
            self.find("customers")
            self.check("start", *header, *selectors, "Run options", "Begin")
            for name in ("Run current statement", "Explain"):
                control = self.find(name + " · Enter SQL")
                assert not control.has(Atspi.StateType.ENABLED) and not control.has(Atspi.StateType.FOCUSABLE)
                assert control.bounds()[2] >= 22
            self.hit("Begin")
            self.find("Commit", button)
            self.check("active", *header, "Commit", "Rollback")
            self.run_all('SELECT id FROM customers ORDER BY id; SELECT 91 AS total;', 1)
            self.find("Choose query result · 1 of 2")
            self.hit("Find")
            self.find("Find in loaded rows", field).focus()
            self.paste("1")
            self.find("1 of 2 · Query details")
            self.check("find", *header, "Previous result", "Next result", "Inspect", "Clipboard actions",
                       "Clear Find", "Commit", "Rollback")
            for name, minimum in (("Inspect", 30), ("Clipboard actions", 30)):
                control = self.find(name, button)
                assert control.bounds()[2] >= minimum, (name, control.bounds())
            self.hit("Inspect")
            self.find("Record 1")
            self.check("record", *header, "Close inspector", "Clipboard actions", "Clear Find", "Rollback")
            self.hit("Clipboard actions")
            self.find("TSV with headers")
            self.key("Return")
            assert self.run("wl-paste", "-n") == "1"
            self.hit("Close inspector")
            self.hit("Clear Find")
            self.find("SQL editor", field).focus()
            self.key("End", "ctrl")
            self.paste(" -- changed")
            self.key("F6")
            self.key("f", "ctrl")
            search = self.find("Find in loaded rows", field, Atspi.StateType.FOCUSED)
            x, y, w, h = self.find("SQL changed", Atspi.Role.LABEL).bounds()
            assert w > 60 and x + w <= search.bounds()[0] and h <= 26, (x, y, w, h)
            self.check("changed", *header, "Inspect", "Clipboard actions", "Clear Find", "Rollback")
            self.key("Escape")
            self.hit("Next result")
            assert self.first_cell() == "91"
            self.hit("Rollback")
            self.find("Autocommit")
            # The footer and document status must accommodate both a long
            # schema and a separate transaction failure in the same window.
            self.run_all(f'SET search_path = "{SCHEMA}", public', 2)
            self.hit("Begin")
            self.find("Commit", button)
            failed = self.run_all("SELECT WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW", 3)
            assert failed.get("error")
            self.find("Failed transaction")
            for size in ((760, 540), (988, 610), (1280, 800)):
                self.size(*size)
                self.check(f"failed-{self.width}", *header, "Rollback", "Go to error", "Details")
            self.size(760, 540)
            self.hit("Rollback")
            self.find("Begin", button)
            self.run_all("SELECT current_schema(),id FROM customers ORDER BY id", 4)
            assert self.first_cell() == SCHEMA
            self.hit("1 open workspace")
            self.find("Workspaces and windows", state=Atspi.StateType.EXPANDED)
            self.key("Escape")
            self.hit("Connections")
            self.find("Connections", Atspi.Role.DIALOG)
            self.key("Escape")
            self.find("SQL editor", field)
            self.history(4)
            print("Rendered profile, database, filter, result, rollback and window controls at 16 px passed")


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"]() as db:
        Driver.endpoint = db
        grid["run"](Driver)
