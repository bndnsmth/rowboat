#!/usr/bin/env python3
"""Pause real saved-table verification and count page SELECTs on the private connection."""
import json
from pathlib import Path
import runpy

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
latency = runpy.run_path(str(Path(__file__).with_name("edit-latency-tests.py")))
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
button, field = close["button"], close["field"]
SCHEMA = "Été 雪"
TABLE = f'"{SCHEMA}"."invoices"'
DRAFT = "DELETE FROM invoices; -- recovered, never run"


class Probe(latency["Delay"]):
    explorers = 0

    def classify(self, tag, body):
        if tag in (b"P", b"Q"):
            sql = body.split(b"\0", 2)[int(tag == b"P")].strip().lower()
            if sql.startswith(b"with visible_names as ("):
                with self.mutex:
                    self.explorers += 1
            if sql.startswith(b"select a.attname, pg_catalog.format_type"):
                return "columns"
            if b' as "__rowboat_source"' in sql:
                return "user"
        return latency["Delay"].classify(tag, body)

    def pause(self):
        self.column_reply.clear()
        self.release_column.clear()
        self.hold_columns = True


class Driver(close["Driver"]):
    endpoint = ()

    def snap(self, name):
        return latency["desktop"]["Driver"].snap(self, "resume-" + name)

    def sql(self, text):
        return latency["tx"]["Driver"].sql(self, text)

    def seed(self):
        self.open("--connection", "Workshop")
        self.find("customers")
        self.editor(DRAFT)
        self.key("p", "ctrl")
        self.find("Quick Open", Atspi.Role.DIALOG)
        self.paste(f"{SCHEMA}.invoices")
        self.find(f"{SCHEMA}.invoices · Table", state=Atspi.StateType.SELECTED)
        self.key("Return")
        self.find("3 rows, 2 columns", Atspi.Role.TABLE)
        self.quit()
        layout = self.layout()
        assert layout["table"] == {"name": "invoices", "schema": SCHEMA}
        self.initial = self.data()
        self.saved = dict(id="recent", connection_id="workshop-test", table=layout["table"],
                          name="Overdue invoices",
                          expression=dict(Leaf=dict(column="id", op="Eq", value={"Text": "72"})))

    def start_view(self, *, structure=False, saved=True):
        archive = self.initial
        layout, = archive["workspaces"][0]["view"]["tables"]
        layout.update(structure=structure, filter={"Saved": "recent"})
        state = self.data("state")
        state["saved_filters"] = [self.saved] if saved else []
        assert not state.get("history")
        for name, value in (("session", archive), ("state", state)):
            (self.state / (name + ".json")).write_text(json.dumps(value))
        self.open("--connection", "Workshop")

    def switch(self, probe):
        self.fault.pause()
        self.start_view()
        wait(self.fault.column_reply.is_set, "Missing structure read")
        self.find("Checking database and table")
        self.find("Saved filter: Overdue invoices")
        self.snap("checking")
        self.find("Query 1", button).press()
        assert self.find("SQL editor", field).text() == DRAFT
        self.fault.release_column.set()
        self.find("Ready")
        self.find("Choose Explorer namespace · public")
        self.without("Open without filter")
        assert probe.user_executions == 0 and not self.data("state").get("history")
        self.snap("abandoned")

        self.fault.pause()
        self.find(TABLE, button).press()
        wait(self.fault.column_reply.is_set, "Missing retry verification")
        self.find("Stop", button).press()
        self.fault.release_column.set()
        self.find("Verify and load", button)
        self.without("Open without filter")
        assert probe.user_executions == 0
        self.find("Verify and load", button).press()
        self.find("1 row, 2 columns", Atspi.Role.TABLE).focus()
        self.key("Home", "ctrl")
        assert self.copy() == "72"
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.find("SQL schema: public")
        self.snap("filtered")
        self.find("Query 1", button).press()
        assert self.find("SQL editor", field).text() == DRAFT
        query = "SELECT current_schema(),(SELECT id FROM invoices)"
        assert not self.run_all(query, 1).get("error")
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        assert self.first_cell() == "public"
        self.quit()
        assert probe.user_executions == probe.user_sql == 1
        state = self.data("state")
        assert [r["sql"] for r in state.pop("history")] == [query]
        (self.state / "state.json").write_text(json.dumps(state))
        print("Switch and Stop: no row reads. Retry: one filtered row SELECT, Explorer followed the "
              "recovered schema and PostgreSQL retained its own search path.")

    def structure(self, probe):
        self.start_view(structure=True)
        self.find("Restored structure")
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.snap("structure")
        assert probe.user_executions == 0
        self.find("Data", button).press()
        self.find("1 row, 2 columns", Atspi.Role.TABLE).focus()
        self.key("Home", "ctrl")
        assert self.copy() == "72"
        self.quit()
        assert probe.user_sql == probe.user_executions == 1
        print("Structure read no rows. Data executed exactly one SELECT with the saved filter.")

    def covered(self, probe):
        self.fault.pause()
        self.start_view()
        wait(self.fault.column_reply.is_set, "Missing structure read")
        self.find("Connections", button).press()
        self.find("Connections", Atspi.Role.DIALOG)
        # Initial Explorer discovery can run only once the foreground slot
        # has been retired. Wait for that request before uncovering the tab.
        catalogs = self.fault.explorers
        self.fault.release_column.set()
        wait(lambda: self.fault.explorers > catalogs, "The covered workspace did not finish verification")
        self.find("Local / Workshop", button).press()
        self.find("Switch to workspace", button).press()
        self.find("Verify and load", button)
        self.find("Saved filter: Overdue invoices")
        assert not probe.user_executions and not self.data("state").get("history")
        self.fault.pause()
        self.find("Verify and load", button).press()
        wait(self.fault.column_reply.is_set, "Retry never reached the catalog")
        self.find("Filter objects", field).focus()
        self.paste("invoice")
        self.fault.release_column.set()
        self.find("1 row, 2 columns", Atspi.Role.TABLE)
        assert self.find("Filter objects", field, Atspi.StateType.FOCUSED).text() == "invoice"
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.snap("focused")
        self.quit()
        assert probe.user_executions == probe.user_sql == 1 and not self.data("state").get("history")
        print("Connections prevented a covered read. A fresh retry kept Explorer focus and its new search.")

    def isolated(self, probe):
        """An unresolved table must never inherit the last valid SQL grid."""
        self.start_view(saved=False)
        self.find("The saved filter is unavailable")
        self.key("t", "ctrl")
        query = "SELECT 962348 AS retained"
        assert self.run_all(query, 1)["row_count"] == 1 and self.first_cell() == "962348"
        self.find(TABLE, button).press()
        self.find("The saved filter is unavailable")
        self.find("Open without filter", button)
        assert not any(n.role == Atspi.Role.TABLE for n in self.tree())
        for action, reason in (("Pin result", "Open a result grid to pin it"),
                               ("Edit row", "Load a fresh result"),
                               ("Export loaded rows", "Load a result grid"),
                               ("Export selection", "Load a result grid"),
                               ("Export all matching", "Load a result grid"),
                               ("Export entire table", "Load a result grid"),
                               ("Export by rerunning SELECT", "Load a result grid"),
                               ("Import rows", "Load a result grid")):
            self.key("p", "ctrl", "shift")
            self.find("Command Palette", Atspi.Role.DIALOG)
            self.paste(action)
            item = self.find(action, Atspi.Role.LIST_ITEM)
            assert reason in item.name and not item.has(Atspi.StateType.ENABLED), (action, item)
            if action == "Export loaded rows":
                self.snap("isolated")
            self.key("Escape")
            self.find("The saved filter is unavailable")
        assert probe.user_executions == probe.user_sql == 0
        self.find("Query 3", button).press()
        assert self.first_cell() == "962348"
        self.quit()
        state = self.data("state")
        assert [entry["sql"] for entry in state.pop("history")] == [query]
        (self.state / "state.json").write_text(json.dumps(state))
        print("Unresolved table: Pin, Edit, five export scopes and Import stayed disabled over an intact SQL grid.")

    def review(self, probe):
        self.run("swaymsg", "output", "*", "mode", "800x480")
        state = self.data("state")
        state["preferences"] = {"interface_font_size": 16.0}
        (self.state / "state.json").write_text(json.dumps(state))
        self.start_view(saved=False)
        self.find("The saved filter is unavailable")
        self.find("Open without filter", button)
        self.snap("missing-filter")
        self.sql(f"ALTER TABLE {TABLE} ADD COLUMN total int")
        self.find("Open without filter", button).press()
        self.find("Table definition changed")
        self.snap("changed")
        assert probe.user_executions == 0
        self.sql(f"ALTER TABLE {TABLE} ADD COLUMN currency text")
        self.find("Open without filter", button).press()
        self.find("Table definition changed")
        self.find("Open without filter", button)
        assert probe.user_executions == 0
        self.find("Open without filter", button).press()
        self.find("3 rows, 4 columns", Atspi.Role.TABLE)
        wait(lambda: self.layout()["column_count"] == 4, "New shape was not persisted")
        assert self.layout()["filter"] == "None" and probe.user_executions == probe.user_sql == 1
        self.quit()
        assert not self.data("state").get("history")
        self.sql(f"DROP TABLE {TABLE}")
        self.start_view()
        self.find("missing or no longer accessible")
        self.without("Open without filter")
        self.snap("missing-table")
        assert probe.user_executions == 1
        self.request()
        self.finish("Confirm close")
        print("Missing filter and two schema changes each required a fresh decision. "
              "A missing table never offered a reset or executed SQL.")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql(f"""CREATE SCHEMA "{SCHEMA}";
                   CREATE TABLE public.invoices(id int PRIMARY KEY);
                   INSERT INTO public.invoices VALUES (4);
                   CREATE TABLE {TABLE}(id int PRIMARY KEY, client text);
                   INSERT INTO {TABLE} VALUES (71, 'Saffron Press'),(72, 'North Star'),(73, 'Cobalt Studio')""")
        self.fault = Probe(self.endpoint[0])
        with self.fault.serve() as port, self.registry():
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            self.seed()
            for scenario in (self.switch, self.structure, self.covered, self.isolated, self.review):
                with self.fault.measure() as probe:
                    scenario(probe)
            assert self.sql("SELECT id FROM invoices") == [["4"]]


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as endpoint:
        Driver.endpoint = endpoint
        grid["run"](Driver)
