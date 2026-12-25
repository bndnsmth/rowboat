#!/usr/bin/env python3
"""Navigate live, parked and recovered SQL and table tabs in an isolated native window."""
import json
from pathlib import Path
import runpy
import time

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
field, dialog, button, focused = close["field"], close["dialog"], close["button"], close["focused"]
selected = Atspi.StateType.SELECTED


class Driver(close["Driver"]):
    def snap(self, name):
        return close["stream"]["desktop"]["Driver"].snap(self, "navigation-" + name)

    def active(self, label, width=960):
        item = self.find(label, button, selected)
        x, y, w, h = item.bounds()
        assert 0 < x < x+w <= width and 0 < y < y+h <= 640, item.bounds()
        return item

    def check_sql(self, sql):
        assert self.find("SQL editor", field, focused).text() == sql

    def destinations(self):
        self.find("customers")
        self.command("show database")
        self.find("Filter objects", field, focused)
        self.command("show sql editor")
        self.check_sql("")
        self.query = "SELECT name, region FROM customers ORDER BY id;"
        self.run_all(self.query, 1)
        assert self.first_cell() == "North Star"
        self.table()
        self.key("Right")
        assert self.copy() == "North Star"
        self.command("show sql editor")
        self.check_sql(self.query)
        self.sql("UPDATE customers SET name='New name' WHERE id=1")
        self.command("show database")
        self.active('"main"."customers"')
        assert self.copy() == "North Star", "The suspended table lost its selection or reloaded"
        self.command("show sql editor")
        self.check_sql(self.query)
        assert self.first_cell() == "North Star"
        self.find("Saved queries", button).press()
        self.find("Saved queries", dialog)
        self.find("History", button).press()
        self.find("Query history", dialog)
        self.find("History connection · Local / Workshop").press()
        self.key("Home")
        self.key("Return")
        self.find("History connection · All connections", state=focused)
        self.find("Saved queries", button).press()
        self.find("History", button).press()
        self.find("History connection · Local / Workshop")
        self.find("Open history query", button).press()
        self.active("History query")
        self.check_sql(self.query)
        self.find("Saved queries", button).press()
        self.find("Open saved query · Draft order", button).press()
        self.active("Draft order")
        self.check_sql(self.draft)
        self.key("w", "ctrl")
        self.check_sql(self.query)
        assert self.first_cell() == "North Star"
        self.key("t", "ctrl", "shift")
        self.check_sql(self.draft)
        self.active("Draft order")
        self.snap("saved")
        assert self.name() == "New name" and len(self.data("state")["history"]) == 1
        print("SQL, table, Saved and History: retained both original results and cell focus; no replay")

    def strip(self):
        for _ in range(10):
            self.key("t", "ctrl")
        self.editor(self.draft)
        item = self.active("Query 15")
        self.find("All documents · 14", button)
        self.snap("narrow")
        x, y, w, h = item.bounds()
        self.scroll(x+w//2, y+h//2, -120)
        time.sleep(.6)
        self.check_sql(self.draft)
        self.without("Query 15")
        self.snap("wheel")
        self.find("All documents · 14", button).press()
        self.find("All documents", dialog)
        self.find("Query 15 · SQL", state=selected)
        self.key("Home")
        self.find("Query 1 · SQL", state=selected)
        self.snap("all")
        self.key("Return")
        self.active("Query 1")
        self.check_sql(self.query)
        assert self.first_cell() == "North Star"
        self.command("all documents")
        self.find("All documents", dialog)
        self.key("End")
        self.key("Return")
        self.check_sql(self.draft)
        self.active("Query 15")
        self.run("swaymsg", "output", "*", "mode", "1440x940")
        time.sleep(.3)
        self.active("Query 15", 1440)
        self.run("swaymsg", "output", "*", "mode", "960x640")
        time.sleep(.3)
        self.active("Query 15")
        self.quit()
        assert self.data()["tabs"][-1]["sql"] == self.draft
        assert len(self.data("state")["history"]) == 1
        self.open()
        self.find("Offline")
        self.active("Query 15")
        self.check_sql(self.draft)
        self.snap("restored")
        self.command("show database")
        self.find("RESTORED OFFLINE")
        self.active('"main"."customers"')
        self.command("show sql editor")
        self.check_sql(self.draft)
        self.quit()
        assert self.name() == "New name" and len(self.data("state")["history"]) == 1
        print("14 documents: active reveal, manual wheel, document picker, resize and offline restore passed")

    def exercise(self):
        self.setup()
        state = self.data("state")
        self.draft = "UPDATE customers SET name = 'Never submitted';"
        state.update(snippets=[dict(id="draft", name="Draft order", sql=self.draft)])
        (self.state / "state.json").write_text(json.dumps(state))
        self.run("swaymsg", "output", "*", "mode", "960x640")
        with self.registry():
            self.open("--connection", "Workshop")
            self.destinations()
            self.strip()


class Pointer(Driver):
    def check_cell_focus(self, label, destination):
        # The table keeps its accessible selection when the footer switches
        # back to the editor or Explorer. Only the status label should vanish.
        self.find(label, Atspi.Role.TABLE, focused)
        self.find(label, Atspi.Role.LABEL)
        self.find(destination, field).focus()
        self.find(destination, field, focused)
        assert not self.find(label, Atspi.Role.TABLE).has(focused)
        assert not any(n.role == Atspi.Role.LABEL and n.name == label for n in self.tree())

    def exercise(self):
        self.setup()
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("customers")
            self.key("t", "ctrl")
            self.key("t", "ctrl")
            self.editor("SELECT 'draft';")
            self.hover("Query 1")
            x, y, w, h = self.find("Close document · Query 1", button).bounds()
            self.click(x + w // 2, y + h // 2)
            self.without("Query 1")
            self.check_sql("SELECT 'draft';")
            self.active("Query 3", 1280)
            x, y, w, h = self.find("Query 2", button).bounds()
            self.click(x + w // 2, y + h // 2, "button2")
            self.without("Query 2")
            self.check_sql("SELECT 'draft';")
            self.key("t", "ctrl")
            x, y, w, h = self.find("Query 3 · Unsaved", button).bounds()
            self.click(x + w // 2, y + h // 2, "button2")
            self.active("Query 3", 1280)
            self.find("Close this SQL draft without saving?")
            self.find("Cancel", button, focused)
            self.snap("guard")
            self.key("Escape")
            self.check_sql("SELECT 'draft';")
            self.find("Query 4", button)
            assert not self.data("state").get("history")
            self.run_all("SELECT name FROM customers ORDER BY id", 1)
            self.key("F6")
            self.key("Home", "ctrl")
            self.check_cell_focus("Read-only cell", "SQL editor")
            self.table()
            self.key("Right")
            self.check_cell_focus("Editable cell", "Filter objects")
            self.quit()
            print("Pointer close, guarded dirty draft, grid focus and read-only versus editable cells passed")


if __name__ == "__main__":
    grid["run"](Pointer)
    grid["run"](Driver)
