#!/usr/bin/env python3
"""Check foreign-key actions, clipped selections and cancelled catalog reads in real windows."""
import argparse
import json
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
grid, Atspi, wait = stream["grid"], stream["Atspi"], stream["wait"]
dialog, button, field = Atspi.Role.DIALOG, Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY


class Driver(stream["Driver"]):
    endpoint = ()

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return stream["desktop"]["Driver"].snap(self, f"diagram-{engine}-{name}")

    def sql(self, text):
        if self.pg:
            return stream["tx"]["Driver"].sql(self, text)
        return super().sql(text)

    def arrive(self, name):
        def current():
            view = self.data()["workspaces"][0]["view"]
            return view["tables"][view["selected"]]["table"]["name"] == name
        wait(current, f"Did not reach {name}")

    def selected(self, n):
        self.find(f"{n} of 12 foreign keys")
        card = self.find(f"Foreign key {n} ·", state=Atspi.StateType.SELECTED)
        x, y, w, h = card.bounds()
        assert x > 0 and y >= 80 and w > 300 and h > 85 and y+h <= 540-62, (x, y, w, h)
        return card

    def cards(self):
        self.command("related rows")
        self.find("Related rows", dialog)
        self.selected(1)
        self.key("End")
        self.selected(12)
        self.key("Home")
        self.key("Page_Down")
        self.selected(6)
        self.find("Previous", button).press()
        self.selected(1)
        for _ in range(4):
            self.key("Down")
        visible = self.selected(5).bounds()
        self.snap("selection")
        self.scroll(450, 305, -1200)
        first = self.find("audit_00", button)
        assert 120 < first.bounds()[1] < 410, first.bounds()
        offscreen = self.find("audit_04", button).bounds()
        assert offscreen[3] == 0 or offscreen[1] > 420, offscreen
        self.key("Return")
        assert self.selected(5).bounds() == visible, "The first Enter must reveal a hidden target"
        self.key("Return")
        self.arrive("audit_04")
        assert self.copy() == "104"
        self.key("Left", "alt")
        self.arrive("customers")
        assert self.copy() == "1"
        print("12 relationships: page, Home/End, arrow reveal, wheel, explicit Enter and Back passed")

    def recovery(self):
        resize(self, 960, 640)
        self.command("relationship diagram")
        self.find("Table relationships", dialog)
        self.find("13 tables")
        self.find("Expanded")
        self.sql("DROP TABLE gone")
        self.find("Find a table", field).focus()
        self.paste("gone")
        self.find("Expand  ·", button)
        self.key("Return")
        self.find("does not exist", Atspi.Role.ALERT)
        self.find("Expand", button)
        self.snap("dropped")
        self.key("Page_Up")
        self.key("Return")
        self.find("Expanded")
        assert not any(n.role == Atspi.Role.ALERT for n in self.tree())
        self.key("Home")
        self.key("minus")
        self.find("83%")
        self.key("plus")
        self.find("100%")
        self.key("equal")
        self.find("120%")
        self.key("Right")
        self.key("Home")
        self.find("100%")
        self.snap("recovered")
        self.key("Escape")
        self.find("Autocommit")
        self.arrive("customers")
        assert self.copy() == "1"
        self.history(0)
        print("Dropped catalog entry: visible error, expand a valid node, zoom/reset, Escape, no history")

    def cancel_read(self):
        resize(self, 1280, 800)
        backend = ("SELECT pid,state,query FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
                   "AND datname=current_database() AND backend_type='client backend'")
        (pid, _, _), = self.sql(backend)
        self.find("Begin", button).press()
        self.find("Commit", button)
        assert self.sql(backend)[0][:2] == [pid, "idle in transaction"]
        connections = self.fault.accepted
        self.fault.hold_catalog.set()
        try:
            self.command("relationship diagram")
            wait(self.fault.catalog_seen.is_set, "Relationship reply did not reach the fixture")
            self.find("Reading", Atspi.Role.ALERT)
            self.key("Escape")
            self.find("Cancelling operation")
            wait(lambda: self.fault.accepted > connections, "Missing PostgreSQL cancel connection", timeout=1)
            assert not any(n.role == dialog or n.role == button and n.name == "Cancel" for n in self.tree())
            self.snap("draining")
        finally:
            self.fault.release_catalog.set()
        self.find("Commit", button)
        (same, status, query), = self.sql(backend)
        assert (same, status) == (pid, "idle in transaction"), (same, status, query)
        assert query.startswith('RELEASE SAVEPOINT "rowboat_relationships"'), query
        self.command("relationship diagram")
        self.find("13 tables")
        self.find("Expanded")
        self.key("Escape")
        self.find("Rollback", button).press()
        self.find("Autocommit")
        assert self.sql(backend)[0][:2] == [pid, "idle"]
        self.history(0)
        print("Dismissed metadata drained; caller transaction, savepoint cleanup, PID and retry verified")

    def check_window(self):
        with self.window():
            self.table()
            assert self.copy() == "1"
            resize(self, 960, 540)
            self.cards()
            self.recovery()
            if self.pg:
                self.cancel_read()

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE TABLE gone(id INTEGER PRIMARY KEY);" + "".join(
            f"CREATE TABLE audit_{i:02d}(id INTEGER PRIMARY KEY,customer_id INTEGER REFERENCES customers(id));"
            f"INSERT INTO audit_{i:02d} VALUES({100+i},1);" for i in range(12)))
        if self.pg:
            self.fault = stream["tx"]["ReplyFault"](self.endpoint[0])
            with self.fault.serve() as port:
                state = self.data("state")
                state["connections"][0]["port"] = port
                (self.state / "state.json").write_text(json.dumps(state))
                self.check_window()
        else:
            self.check_window()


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
