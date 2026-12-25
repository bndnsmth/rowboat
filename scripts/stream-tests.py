#!/usr/bin/env python3
"""Exercise real result delivery, execution evidence and timing in isolated native windows."""
import argparse
from contextlib import contextmanager
import json
from pathlib import Path
import re
import runpy
import subprocess as sp
import threading
import time

at = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
tx = runpy.run_path(str(Path(__file__).with_name("transaction-tests.py")))
grid, desktop, wait = at["grid"], at["desktop"], at["wait"]
Atspi = at["Atspi"]


class Driver(at["Driver"]):
    def snap(self, name):
        if name == "failure":
            name += "-pg" if self.pg else "-sqlite"
        return desktop["Driver"].snap(self, "stream-" + name)

    @contextmanager
    def window(self, *, close_action=None):
        with at["accessibility"](self.root, self.env) as registry:
            self.start("--connection", "Workshop")
            self.observe(*registry)
            try:
                yield
                if close_action:
                    self.run("swaymsg", "[con_id=__focused__]", "kill")
                    self.find("Close Rowboat?", Atspi.Role.DIALOG)
                    self.find(close_action, Atspi.Role.PUSH_BUTTON).press()
                    assert self.app.wait(10) == 0, self.log.read_text()
                    self.app = None
                else:
                    self.quit()
            except Exception:
                if self.app and self.app.poll() is None:
                    self.dump()
                raise

    def hover(self, name):
        # The private Sway seat normally hides its cursor (and sends leave)
        # after 500 ms. Keep hover active during a delayed tip and capture.
        self.run("swaymsg", "seat", "seat0", "hide_cursor", "0")
        x, y, w, h = self.find(name).bounds()
        assert w > 0 and h > 0
        screen = json.loads(self.run("swaymsg", "-rt", "get_outputs"))[0]["rect"]
        sp.run([self.root / "mouse", "move"], env=self.env, text=True, timeout=5, check=True,
               input=f"{x+w//2} {y+h//2} {screen['width']} {screen['height']}\n")
        time.sleep(.48)

    def editor(self, text):
        self.find("SQL editor", Atspi.Role.ENTRY).focus()
        self.key("a", "ctrl")
        self.paste(text)
        assert self.find("SQL editor", Atspi.Role.ENTRY).text() == text

    def entry(self, number):
        self.history(number)
        return self.data("state")["history"][-1]

    def run_all(self, text, number):
        self.editor(text)
        self.key("Return", "ctrl", "shift")
        entry = self.entry(number)
        assert entry["sql"] == text
        return entry

    def details(self, name=None):
        self.find("Query details", Atspi.Role.DIALOG)
        if name:
            self.snap(name)
        self.find("Copy details").press()
        note = self.run("wl-paste", "-n")
        self.key("Escape")
        assert "Milestones overlap" in note, note
        return note

    def first_cell(self):
        self.find("SQL editor", Atspi.Role.ENTRY).focus()
        self.key("F6")
        self.key("Home", "ctrl")
        result = self.copy()
        self.key("F6")
        return result

    def proof(self, entries):
        self.editor("SELECT id, name AS customer, region FROM customers ORDER BY id")
        self.command("run for editing")
        assert self.entry(entries+1)["row_count"] >= 2
        self.find("Editable snapshot")
        self.editor("SELECT name FROM customers")
        self.command("run for editing")
        self.find("Previous result kept · read-only")
        self.find("SQL not submitted")
        assert not any("Editable snapshot" in n.name for n in self.tree())
        self.snap("previous-" + ("pg" if self.pg else "sqlite"))
        assert self.first_cell() == "1"
        self.history(entries+1)
        bad = "SELECT id FROM customers WHERE missing = 1"
        self.editor(bad)
        self.command("run for editing")
        failed = self.entry(entries+2)
        assert failed["sql"] == bad and failed["row_count"] == 0 and failed["error"]
        self.find("Previous result kept · read-only")
        assert self.first_cell() == "1"
        self.key("t", "ctrl")
        self.find("Ready")
        self.editor("SELECT 1")
        self.command("run for editing")
        self.find("SQL not submitted")
        assert not any("Previous result" in n.name for n in self.tree())
        self.history(entries+2)


class SQLite(Driver):
    def exercise(self):
        self.setup()
        settings = self.data("state")
        settings["preferences"] = {"query_row_limit": 2}
        (self.state / "state.json").write_text(json.dumps(settings))
        self.run("swaymsg", "output", "*", "mode", "960x640")
        with self.window(close_action="Confirm close"):
            batch = ("CREATE TABLE items(id INTEGER);\nINSERT INTO items VALUES (1),(2),(3);\n"
                     "SELECT id FROM items WHERE 0;\nSELECT id FROM items ORDER BY id;\n"
                     "SELECT * FROM missing")
            failed = self.run_all(batch, 1)
            assert "missing" in failed["error"] and failed["row_count"] == 0
            self.find("Query failed · 4 complete results")
            self.find("Choose query result").press()
            self.find("3 rows affected")
            self.find("0 rows")
            self.find("2 retained · partial")
            self.snap("picker")
            for key in ["Home", "Down", "Down", "Return"]:
                self.key(key)
            self.find("3 of 4")
            self.find("No rows returned")
            self.snap("empty")
            self.find("Choose query result").press()
            self.key("End")
            self.key("Return")
            self.find("Partial display")
            self.snap("truncated")
            assert self.first_cell() == "1"
            assert self.sql("SELECT count(*) FROM items") == [["3"]]
            self.command("query details")
            details = self.details("failure-details")
            assert "Query failed · 4 complete results" in details and "Result 4 of 4" in details, details
            assert "2 retained of 3 rows read" in details and "first row batch" in details, details
            assert self.run_all("UPDATE items SET id=id; SELECT 42", 2)["row_count"] == 4
            self.find("2 results · 1 retained · 3 affected")
            self.find("Choose query result · 1 of 2")
            self.find("3 rows affected")
            self.key("Page_Down", "alt")
            self.find("Choose query result · 2 of 2")
            self.find("Query timing").press()
            details = self.details()
            assert "L1:1–L1:34" in details and "Result 2 of 2" in details, details
            assert self.first_cell() == "42"
            self.run("swaymsg", "output", "*", "mode", "1280x800")
            selected = "SELECT '雪' AS city, 7 AS visits;"
            self.editor("-- Café 🛶\n" + selected)
            self.key("Home", "shift")
            self.hover("Run selection")
            self.snap("scope")
            self.key("Return", "ctrl")
            assert self.entry(3)["sql"] == selected
            self.hover("Query timing")
            self.snap("timing")
            self.find("ms to first row")
            assert not any("ms to first result schema" in n.name for n in self.tree())
            self.hover("Run options")
            assert not any("ms to first row" in n.name for n in self.tree())
            self.find("Query timing").press()
            details = self.details()
            assert f"L2:1–L2:{len(selected)+1}" in details and "ms to first result schema" in details
            self.proof(3)
            assert self.sql("SELECT count(*) FROM items") == [["3"]]
        print("SQLite: affected/empty/partial results, hover, selection, timing and editing failures passed")


class StreamFault(tx["ReplyFault"]):
    """Leave the third SELECT open after the first two results reach the UI."""

    def __init__(self, endpoint):
        super().__init__(endpoint)
        self.delivered = threading.Event()
        self.resume = threading.Event()
        self.second_row = threading.Event()
        self.release_rows = threading.Event()

    def data_row(self, body):
        if b"sorted-probe-2" in body:
            self.second_row.set()
            if not self.release_rows.wait(20):
                raise TimeoutError("Sorted stream was never released")

    def command_tag(self, body):
        if body == b"SELECT 200\0":
            self.delivered.set()
            if not self.resume.wait(40):
                return None
        return body


class PostgreSQL(Driver):
    endpoint = ()

    def live_inspection(self, fault):
        wait(fault.delivered.is_set, "Expected an incomplete third result")
        self.find("Result complete · query still running")
        self.find("SQL editor", Atspi.Role.ENTRY).focus()
        self.key("F6")
        self.key("Home", "ctrl")
        table = self.find("Row 1, column 1", Atspi.Role.TABLE)
        assert self.copy() == "20"
        self.command("copy row")
        assert self.run("wl-paste", "-n") == "20\t雪"
        self.command("copy cell")
        assert self.run("wl-paste", "-n") == "20"
        table = self.find("Row 1, column 1", Atspi.Role.TABLE)
        x, y, _, _ = table.bounds()
        self.click(x + 180, y + 52, "button3")
        self.find("Grid actions", state=Atspi.StateType.EXPANDED)
        self.find("Copy row", Atspi.Role.PUSH_BUTTON)
        assert not any(n.name.startswith(("Copy as CSV", "Edit / fill", "Paste cells", "Export selection"))
                       for n in self.tree())
        self.snap("live")
        self.find("Inspect cell", Atspi.Role.PUSH_BUTTON).press()
        self.find("Read only")
        self.find("Copy original", Atspi.Role.PUSH_BUTTON).press()
        assert self.run("wl-paste", "-n") == "雪"
        self.key("Escape")
        self.find("Row 1, column 2", Atspi.Role.TABLE).focus()
        self.key("space", "shift")
        assert self.copy() == "雪"
        self.key("F10", "shift")
        self.find("Copy selection", Atspi.Role.PUSH_BUTTON).press()
        assert self.run("wl-paste", "-n") == "雪"
        self.command("inspect cell")
        self.find("Read only")
        self.key("Escape")
        for action, reason in (("Copy as CSV", "Operation in progress"),
                               ("Select whole row", "Operation in progress"),
                               ("Edit row", "Operation in progress"),
                               ("Export selection", "Wait for this operation")):
            self.key("p", "ctrl", "shift")
            self.find("Command Palette", Atspi.Role.DIALOG)
            self.paste(action)
            item = self.find(action, Atspi.Role.LIST_ITEM)
            assert reason in item.name and not item.has(Atspi.StateType.ENABLED), item
            self.key("Escape")
        self.command("find in results")
        self.find("Find in loaded rows", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        self.paste("雪")
        self.find("1 of 1 · Query details")
        self.key("Escape")
        self.find("1 row · Query details")
        self.find("Stop", Atspi.Role.PUSH_BUTTON)
        self.history(1)
        assert fault.accepted == 1
        print("Streaming: exact clipboard values, Find, inspection and idle-only selection, format, edit and export actions passed")

    @contextmanager
    def held_sort(self, fault, number):
        # Hold the second DataRow until the first row is selected and the
        # inspector is open. Sorting moves that row to the bottom on release.
        fault.second_row.clear()
        fault.release_rows.clear()
        query = ("SELECT 4-i AS position, 'sorted-probe-'||i AS label, nextval('sorted_calls') AS tick "
                 "FROM generate_series(1,3) AS i ORDER BY i")
        self.editor(query)
        self.key("Return", "ctrl", "shift")
        try:
            wait(fault.second_row.is_set, "Second PostgreSQL DataRow did not reach the relay")
            x, y, _, _ = self.find("1 row, 3 columns", Atspi.Role.TABLE).bounds()
            self.click(x+90, y+16)
            self.click(x+182, y+52)
            self.find("Row 1, column 2", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
            yield
        finally:
            fault.release_rows.set()
        entry = self.entry(number)
        assert entry["sql"] == query and entry["row_count"] == 3 and not entry.get("error")

    def sorted_inspection(self, fault):
        tx["Driver"].sql(self, "CREATE SEQUENCE sorted_calls")
        with self.held_sort(fault, 9):
            self.key("Return")
            self.find("Read only")
            self.find("Copy original", Atspi.Role.PUSH_BUTTON).press()
            assert self.run("wl-paste", "-n") == "sorted-probe-1"
        self.find("Copy original", Atspi.Role.PUSH_BUTTON).press()
        assert self.run("wl-paste", "-n") == "sorted-probe-1"
        self.snap("sorted-cell")
        self.key("Escape")
        self.find("Row 3, column 2", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
        assert self.copy() == "sorted-probe-1"
        assert tx["Driver"].sql(self, "SELECT last_value FROM sorted_calls") == [["3"]]
        assert self.first_cell() == "1"
        self.history(9)
        print("Sorted streaming: open value and physical selection survived two earlier rows; one execution confirmed")

        role, focus = Atspi.Role, Atspi.StateType.FOCUSED
        with self.held_sort(fault, 10):
            self.command("inspect record")
            self.find("Search fields and values", role.ENTRY).focus()
            self.text("lab")
            assert self.find("Search fields and values", role.ENTRY, focus).text() == "lab"
        self.find("Row 3, column 2", role.TABLE)
        self.find("Search fields and values", role.ENTRY, focus)
        self.text("el")
        assert self.find("Search fields and values", role.ENTRY, focus).text() == "label"
        self.snap("inspector-moved")
        self.key("F6")
        self.find("Row 3, column 2", role.TABLE, focus)
        assert self.copy() == "sorted-probe-1"
        assert tx["Driver"].sql(self, "SELECT last_value FROM sorted_calls") == [["6"]]
        self.history(10)
        print("Sorted streaming: inspector kept the keyboard as row 1 moved to row 3; F6 returned to the same record")

    def exercise(self):
        self.setup(*self.endpoint)
        fault = StreamFault(self.endpoint[0])
        with fault.serve() as port:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            fault.hold_catalog.set()
            with self.window(close_action="Confirm close"):
                wait(fault.catalog_seen.is_set, "Expected a delayed Explorer read")
                self.editor("SELECT 42 AS queued;")
                self.key("Return", "ctrl")
                self.find("Stop")
                time.sleep(.25)
                assert fault.accepted == 1 and not self.data("state").get("history")
                fault.release_catalog.set()
                assert self.entry(1)["row_count"] == 1
                self.find("Query timing").press()
                note = self.details()
                queue = int(re.search(r"(\d+) ms queue", note)[1])
                schema = int(re.search(r"(\d+) ms to first result schema", note)[1])
                assert schema >= queue >= 200, note
                fault.catalog_seen.clear()
                fault.release_catalog.clear()
                fault.hold_catalog.set()
                batch = ("SELECT 10 AS first;\nSELECT 20 AS chosen, '雪' AS city;\n"
                         "SELECT i, repeat('x', 128) FROM generate_series(1,200) i;\n"
                         "SELECT pg_sleep(2);\nSELECT 50 AS last;")
                self.editor(batch)
                self.key("Return", "ctrl", "shift")
                self.find("Choose query result").press()
                self.key("Home")
                self.key("Down")
                self.key("Return")
                self.find("Choose query result · 2 of")
                self.snap("manual")
                try:
                    self.live_inspection(fault)
                finally:
                    fault.resume.set()
                wait(fault.catalog_seen.is_set, "Expected the terminal namespace check")
                self.find("Verifying session")
                self.key("Escape")
                self.find("Verifying session")
                assert not any(n.name == "Stop" for n in self.tree())
                self.snap("verifying")
                fault.release_catalog.set()
                assert self.entry(2)["row_count"] == 204
                self.find("Choose query result · 2 of 5")
                assert self.first_cell() == "20"
                self.hover("Query timing")
                self.snap("postgres-timing")
                self.find("ms execution")
                assert not any("ms namespace verification" in n.name for n in self.tree())
                self.find("Query timing").press()
                note = self.details("details")
                assert "Result 2 of 5" in note
                assert int(re.search(r"(\d+) ms namespace verification", note)[1]) >= 100, note
                assert int(re.search(r"(\d+) ms execution / streaming", note)[1]) >= 1900, note
                assert not self.run_all("SET statement_timeout = '150ms'", 3).get("error")
                assert "timeout" in self.run_all("SELECT pg_sleep(2)", 4)["error"]
                self.find("Query timed out")
                assert not self.run_all("SET statement_timeout = 0", 5).get("error")
                self.run_all("SELECT '五月', missing;", 6)
                self.command("go to error")
                # Both CJK characters take two cells. Prove the actual UTF-8
                # boundary independently of the display-column indicator.
                self.find("Col 16")
                self.key("Home", "shift")
                assert self.copy() == "SELECT '五月', "
                self.history(6)
                self.proof(6)
                self.sorted_inspection(fault)
                assert fault.accepted == 1
        print("PostgreSQL: queue, mid-stream picker, verification, timing, timeout, Unicode and editing failures passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=("sqlite", "postgres", "all"), default="all")
    selected = parser.parse_args().case
    if selected in ("sqlite", "all"):
        grid["run"](SQLite)
    if selected in ("postgres", "all"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            PostgreSQL.endpoint = db
            grid["run"](PostgreSQL)
