#!/usr/bin/env python3
"""Run, rerun and pin a parameterized statement in an isolated native editor."""
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, Atspi = stream["grid"], stream["Atspi"]


class Driver(stream["Driver"]):
    def blocked(self, command, reason):
        self.command(command)
        self.find("Command Palette", Atspi.Role.DIALOG)
        self.find(reason)
        self.key("Escape")
        self.history(2)

    def exercise(self):
        self.setup()
        first = "SELECT id, name FROM customers WHERE id=:chosen;"
        second = "SELECT id, name FROM customers WHERE id=2;"
        with self.window():
            self.editor(first + "\n" + second)
            self.key("Home", "ctrl")
            self.key("Return", "ctrl")
            self.find("Value for :chosen", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.find("Raw JSON").press()
            self.key("a", "ctrl")
            self.paste(r'{ "chosen": 2, "ch\u006fsen": 1, "unused": "private-canary", "cost": 1200.00E002 }')
            self.key("Return", "ctrl")
            self.find("Query parameters", Atspi.Role.DIALOG)
            assert not self.data("state").get("history")
            self.find("Run current statement", Atspi.Role.PUSH_BUTTON).press()
            assert self.entry(1)["sql"] == first and self.first_cell() == "1"
            # A round trip through the graphical form must preserve the exact
            # input snapshot if all the typed parameter values are unchanged.
            self.command("params")
            assert self.find("Value for :chosen", Atspi.Role.ENTRY).text() == "1"
            self.find("Raw JSON").press()
            raw = self.find("Query parameters · JSON object", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED).text()
            assert "1200.00e+002" in raw and raw.count('"chosen"') == 1
            self.find("Fields").press()
            self.find("Done").press()
            self.find("Query actions · Rerun this SELECT for editing")
            self.key("p", "ctrl", "shift")
            self.text("run all")
            self.key("Return", "ctrl")
            self.find("Command Palette", Atspi.Role.DIALOG)
            self.history(1)
            self.key("Escape")
            self.command("rerun for editing")
            assert self.entry(2)["sql"] == first
            self.find("Editable snapshot")
            assert self.first_cell() == "1"
            self.command("rerun select")
            self.find("Uses the same parameters. Values are hidden.")
            assert not any("private-canary" in node.name for node in self.tree())
            self.key("Escape")
            self.find("SQL editor", Atspi.Role.ENTRY).focus()
            self.key("End", "ctrl")
            self.blocked("rerun for editing", "No matching single-table SELECT")
            self.blocked("rerun select", "Query, parameters or session")
            self.key("Home", "ctrl")
            self.command("params")
            self.find("Value for :chosen", Atspi.Role.ENTRY).focus()
            self.key("a", "ctrl")
            self.text("2")
            self.find("Done").press()
            self.find("Parameters changed")
            self.blocked("rerun for editing", "No matching single-table SELECT")
            self.blocked("rerun select", "Query, parameters or session")
            # An existing grid still has its original identity and source.
            self.editor("DELETE FROM customers;")
            self.find("SQL changed")
            self.find("Editable snapshot")
            self.snap("original-selection")
            self.command("pin result")
            self.find("Pinned results", Atspi.Role.DIALOG)
            self.find("Source…").press()
            self.find("Copy exact execution source").press()
            assert self.run("wl-paste", "-n") == first.replace(":chosen", "'1'")
            self.snap("original-source")
            self.key("Escape")
            self.history(2)
            assert self.sql("SELECT count(*) FROM customers") == [["3"]]
        for name in ("state.json", "session.json"):
            assert "private-canary" not in (self.state / name).read_text()
        print("Native query sources: exact rerun, unchanged form, stale scope, changed parameters and pin passed")


if __name__ == "__main__":
    grid["run"](Driver)
