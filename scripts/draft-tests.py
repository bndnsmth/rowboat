#!/usr/bin/env python3
"""Native keyboard ownership and exact values inside the grid's cell editor."""
import json
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, wait, Atspi = stream["grid"], stream["wait"], stream["Atspi"]


class Driver(stream["Driver"]):
    def draft(self, name):
        return self.find("Cell value · " + name, Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)

    def changes(self):
        if not self.batches():
            return {}
        return dict(json.loads(self.batches()[0]["changes"])[0]["Update"]["values"])

    def exercise(self):
        self.setup()
        self.sql("ALTER TABLE customers ADD COLUMN stamp BLOB; UPDATE customers SET stamp=x'0001ff'")
        with self.window():
            self.editor("SELECT 734;")
            self.table()
            self.key("Right")
            self.key("Return", "ctrl")
            assert not self.batches()
            self.key("Return")
            assert self.draft("name").text() == "North Star"
            self.text("  first")
            self.key("Return")
            self.paste("second 雪")
            expected = "  first\nsecond 雪"
            assert self.draft("name").text() == expected
            self.key("Return", "ctrl", "shift")
            assert not self.batches()
            self.snap("inline-cell")
            self.find("Expand", Atspi.Role.PUSH_BUTTON).press()
            assert self.draft("name").text() == expected
            self.find("Return to grid editor").press()
            assert self.draft("name").text() == expected
            self.key("Tab")
            assert self.draft("region").text() == "West"
            wait(lambda: self.changes() == {"name": {"Text": expected}}, "Tab failed to stage one name")
            self.text("Atlantic")
            self.key("Tab", "shift")
            assert self.draft("name").text() == expected
            self.text("discard me")
            self.key("Escape")
            self.find("3 rows, 6 columns", state=Atspi.StateType.FOCUSED)
            wait(lambda: self.changes() == {"name": {"Text": expected}, "region": {"Text": "Atlantic"}},
                 "Cancel modified a staged value")
            self.key("End")
            self.key("Return")
            assert self.draft("stamp").text() == "0001ff"
            self.text("0x0")
            self.key("Return", "ctrl")
            self.find("pairs of hexadecimal digits")
            assert self.draft("stamp").text() == "0x0" and "stamp" not in self.changes()
            self.snap("inline-invalid")
            self.key("a", "ctrl")
            self.text("0x00fF")
            self.key("Return", "ctrl")
            wait(lambda: "stamp" in self.changes(), "Ctrl+Enter did not stage binary")
            assert len(self.batches()) == 1 and len(json.loads(self.batches()[0]["changes"])) == 1
            assert self.changes()["stamp"] == {"Binary": [0, 255]}, self.changes()
            self.key("Return")
            self.find("SQL NULL", Atspi.Role.PUSH_BUTTON).press()
            self.draft("stamp")
            self.key("Return", "ctrl")
            wait(lambda: self.changes()["stamp"] == "Null", "Explicit SQL NULL was lost")
            self.key("Return")
            self.draft("stamp")
            self.text("NULL")
            self.key("Return", "ctrl")
            wait(lambda: self.changes()["stamp"] == {"Text": "NULL"}, "Literal NULL was lost")
            self.key("Return")
            self.draft("stamp")
            self.key("BackSpace")
            self.key("Return", "ctrl")
            wait(lambda: self.changes()["stamp"] == {"Text": ""}, "Empty text was lost")
            assert not self.data("state").get("history"), "A grid shortcut submitted hidden SQL"
            assert self.sql("SELECT name,region,hex(stamp) FROM customers WHERE id=1") == [
                ["North Star", "West", "0001FF"]]
            self.command("review changes")
            self.find("Undo change").press()
            wait(lambda: not self.batches(), "Undo did not clear the batch")
        print("Inline drafts: Enter, Tab, Shift+Tab, Escape, Ctrl+Enter, Unicode, NULL, empty, binary, undo, no SQL passed")


if __name__ == "__main__":
    grid["run"](Driver)
