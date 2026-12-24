#!/usr/bin/env python3
"""Use real grid selection, inspector scroll, JSON, raw and hex actions on live and pinned rows."""
import argparse
import json
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
grid, Atspi, wait = stream["grid"], stream["Atspi"], stream["wait"]
dialog, button, field, table = Atspi.Role.DIALOG, Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY, Atspi.Role.TABLE
focused = Atspi.StateType.FOCUSED
RAW = r'{"a/~":[123456789012345678901234567890],"string":"\u96ea","note":"Studio ledger"}'


class Driver(stream["Driver"]):
    endpoint = ()

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return stream["desktop"]["Driver"].snap(self, f"record-{engine}-{name}")

    def hit(self, text):
        x, y, w, h = self.find(text, button).bounds()
        assert x >= 0 and y >= 0 and w > 10 and h >= 24, (text, x, y, w, h)
        self.click(x+w//2, y+h//2)

    def copied(self, action, value):
        self.hit(action)
        actual = self.run("wl-paste", "-n")
        assert actual == value, (action, actual, value)

    def selected(self, row, column):
        return self.find(f"Row {row}, column {column}", table, focused)

    def query_dock(self):
        """A blank editor inherits presentation, never the previous row or search."""
        def saved(opened, below):
            expected = dict(open=opened, bottom=below)
            wait(lambda: self.data()["workspaces"][0]["view"].get("query_inspector") == expected,
                 f"Query inspector did not persist {expected}")

        assert self.run_all("SELECT id, name FROM customers ORDER BY id", 1)["row_count"] == 3
        self.command("inspect record")
        self.selected(1, 1)
        self.key("Right")
        self.key("Down")
        self.selected(2, 2)
        self.hit("Dock below")
        self.find("Search fields and values", field).focus()
        self.paste("Saffron")
        self.copied("Copy value · original · column 2", "Saffron Press")
        saved(True, True)
        self.key("t", "ctrl")
        self.find("Ready")
        assert self.find("SQL editor", field).text() == ""
        assert not any(n.name == "Close inspector" for n in self.tree())
        assert self.run_all("SELECT 84 AS amount; SELECT 91 AS amount", 2)["row_count"] == 2
        self.find("Dock right", button)
        self.find("Select a cell to inspect")
        assert not self.find("Search fields and values", field).text()
        assert self.first_cell() == "84"
        self.key("Page_Down", "alt")
        self.find("Select a cell to inspect")
        assert self.first_cell() == "91"
        self.hit("Dock right")
        saved(True, False)
        self.find("Query 1", button).press()
        self.find("Dock below", button)
        self.find("Record 2")
        assert self.find("Search fields and values", field).text() == "Saffron"
        self.snap("sql-retained")
        self.find("Row 2, column 2", table).focus()
        self.key("Escape")
        saved(False, False)
        self.find("Query 2", button).press()
        self.find("2 of 2")
        assert not any(n.name == "Close inspector" for n in self.tree())
        self.command("inspect record")
        self.selected(1, 1)
        assert self.copy() == "91"
        self.hit("Dock below")
        saved(True, True)
        assert "Saffron" not in (self.state / "session.json").read_text()
        print("SQL inspector: shared dock and Escape across blank and existing tabs, independent selection and search")

    def inspect_pin(self):
        self.command("pin result")
        self.find("Pinned results", dialog)
        self.selected(1, 1)
        self.key("Right")
        self.hit("Inspect pinned record")
        self.selected(1, 2)
        self.find("Pinned row 1")
        self.copied("Copy value · original · column 2", "North Star")
        assert not any("staged · column" in n.name or "Draft value" in n.name for n in self.tree())
        self.find("Row 1, column 2", table).focus()
        for _ in range(4):
            self.key("Right")
        self.selected(1, 6)
        self.copied("Copy value · original · column 6", RAW)
        self.hit("Expand $")
        self.hit("Expand a/~")
        self.copied("Copy JSON value · 0", "123456789012345678901234567890")
        self.copied("Copy JSON Pointer · 0", "/5/a~1~0/0")
        self.snap("pin")
        self.find("Search fields and values", field).focus()
        self.paste("string 雪")
        self.copied("Copy JSON value · string", r'"\u96ea"')
        self.snap("decoded-search")
        self.hit("Raw…")
        self.find("Pinned · Original")
        self.key("a", "ctrl")
        assert self.copy() == RAW
        self.hit("Format JSON")
        self.key("a", "ctrl")
        formatted = self.copy()
        assert "\n" in formatted and json.loads(formatted) == json.loads(RAW)
        self.copied("Copy original", RAW)
        self.key("Escape")
        self.find("Pinned results", dialog)
        self.selected(1, 6)
        assert self.find("Search fields and values", field).text() == "string 雪"
        self.hit("Clear")
        self.find("Search fields and values", field).focus()
        self.paste("binary · 6 bytes")
        self.copied("Copy value · original · column 7", "0x0080ff524f57")
        self.hit("Clear")
        self.find("Search fields and values", field).focus()
        self.paste("scalar")
        self.copied("Copy JSON value · $", r'"\u96ea"')
        self.copied("Copy JSON Pointer · $", "/7")
        self.hit("Clear")
        self.find("Row 1, column 6", table).focus()
        self.key("Down")
        self.selected(2, 6)
        self.find("Pinned row 2")
        self.find("SQL NULL")
        self.copied("Copy value · original · column 6", "NULL")
        self.find("Row 2, column 6", table).focus()
        self.key("Up")
        self.key("Right")
        self.selected(1, 7)
        self.hit("Hex…")
        self.find("Pinned · Original · Binary")
        self.key("a", "ctrl")
        assert "00 80 ff 52 4f 57" in self.copy()
        self.copied("Copy original", "0x0080ff524f57")
        self.hit("Back to pin")
        self.selected(1, 7)
        self.hit("Dock below")
        self.find("Dock right", button)
        self.snap("pin-below")
        for key, mods in [("Delete", ()), ("v", ("ctrl",)), ("Return", ("ctrl",))]:
            self.key(key, *mods)
        self.selected(1, 7)
        self.key("Escape")
        self.selected(1, 2)
        assert self.copy() == "Draft value"
        assert len(self.batches()) == 1 and self.name() == "North Star"

    def compact(self):
        resize(self, 960, 640)
        self.key("Home", "ctrl")
        rect = self.selected(1, 1).bounds()
        x = rect[0]+rect[2]//2
        self.drag(x, rect[1]+rect[3]+2, x, 630)
        wait(lambda: self.data()["workspaces"][0]["view"]["panes"].get("inspector_height") == 124,
             "Inspector could not be resized to 124 points")
        close = self.find("Close inspector", button).bounds()
        dock = self.find("Keep below", button).bounds()
        search = self.find("Search fields and values", field).bounds()
        top = max(close[1]+close[3], dock[1]+dock[3])
        assert search[1] >= top and search[3] > 20, (close, dock, search)
        self.snap("compact")
        value = "Copy value · original · column 6"
        path = "Copy path · original · column 6"
        for _ in range(42):
            buttons = [self.find(n, button).bounds() for n in (value, path)]
            if all(y >= top and w > 20 and h >= 25 and y+h <= 602 for _, y, w, h in buttons):
                break
            self.scroll(x, search[1]+search[3]//2, 20)
        else:
            raise AssertionError(("Unreachable payload actions", top, search, buttons))
        self.copied(value, RAW)
        self.copied(path, "/5")
        self.snap("compact-scrolled")
        assert self.find("Close inspector", button).bounds() == close
        assert self.find("Keep below", button).bounds() == dock
        self.hit("Keep below")
        self.find("Right when wider", button)
        self.hit("Close inspector")
        self.selected(1, 1)
        resize(self, 1280, 800)

    def exercise(self):
        self.setup(*self.endpoint)
        binary = "bytea" if self.pg else "BLOB"
        value = "decode('0080ff524f57','hex')" if self.pg else "x'0080ff524f57'"
        self.sql(f"""ALTER TABLE customers ADD COLUMN payload TEXT;
             ALTER TABLE customers ADD COLUMN label {binary};
             ALTER TABLE customers ADD COLUMN scalar JSON;
             UPDATE customers SET payload='{RAW}', label={value}, scalar='"\\u96ea"' WHERE id=1;""")
        with self.window(close_action="Keep drafts & close"):
            self.query_dock()
            self.table()
            assert not any(n.name == "Close inspector" for n in self.tree())
            self.stage("Draft value", "Staged")
            self.command("inspect record")
            self.selected(1, 2)
            self.copied("Copy value · staged · column 2", "Draft value")
            self.copied("Copy value · original · column 2", "North Star")
            self.snap("original-and-staged")
            self.inspect_pin()
            self.compact()
            self.history(2)
        assert self.name() == "North Star" and len(self.batches()) == 1
        assert "Snapshot 1" not in (self.state / "session.json").read_text()
        print("Staged and original values, pinned NULL/JSON/binary, readonly return, clipboard and 124-point dock passed")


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
