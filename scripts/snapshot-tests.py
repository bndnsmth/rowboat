#!/usr/bin/env python3
"""Compare immutable copies of actual, changing SQLite results in a private desktop."""
import json
from pathlib import Path
import runpy
import time

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, desktop, Atspi = stream["grid"], stream["desktop"], stream["Atspi"]


class SnapshotDriver(grid["GridDriver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "pins-" + name)

    def exercise(self):
        self.setup()
        self.start("--connection", "Workshop")
        self.table()
        self.command("pin result")
        self.snap("first")
        assert self.copy() == "1"
        self.key("Right")
        assert self.copy() == "North Star"
        self.key("Escape")
        self.sql("""UPDATE customers SET name='North Star Studio' WHERE id=1;
            DELETE FROM customers WHERE id=3;
            INSERT INTO customers(id,name,region) VALUES (5,'Pine House','West');""")
        self.command("refresh table")
        time.sleep(.35)
        self.command("pin result")
        self.snap("second")
        self.key("Escape")
        self.command("compare snapshots")
        self.snap("mapping")
        self.key("Return", "ctrl")
        time.sleep(.4)
        self.snap("changes")
        self.key("Right")
        assert self.copy() == "North Star", "Wrong original snapshot value"
        self.key("Down")
        assert self.copy() == "Cobalt Studio", "Missing removed row"
        for key, mods in [("c", ("ctrl", "shift")), ("v", ("ctrl",)), ("Delete", ()), ("Return", ("ctrl",))]:
            self.key(key, *mods)
            assert self.run("wl-paste", "-n") == "Cobalt Studio", "Hidden live selection reached the clipboard"
        assert self.copy() == "Cobalt Studio"
        self.key("Escape")
        self.command("pinned snapshots")
        self.snap("reopened")
        self.key("Escape")
        self.quit()
        state = (self.state / "session.json").read_text()
        assert "North Star" not in state and "Cobalt Studio" not in state and "Snapshot 1" not in state
        print("Native snapshots: pin, change, compare, copy original, navigate and privacy passed")


class EvidenceDriver(stream["Driver"]):
    def exercise(self):
        self.setup()
        # No real agent is available in this fixture. Opening Ask AI and
        # previewing a pin must stay local, even after the user enables AI.
        agent = self.root / "unexpected-agent"
        sentinel = self.root / "invoked"
        agent.write_text('#!/bin/sh\ntouch "$(dirname "$0")/invoked"\nexit 1\n')
        agent.chmod(0o700)
        state = self.data("state")
        state["preferences"] = {"ai": {"enabled": False, "executable": str(agent), "provider": "codex"}}
        (self.state / "state.json").write_text(json.dumps(state))
        with self.window():
            self.find("customers")
            self.table()
            self.command("pin result")
            self.key("Right")
            assert self.copy() == "North Star"
            self.key("Escape")
            self.sql("UPDATE customers SET name='Visible only on live table' WHERE id=1")
            self.command("refresh table")
            stream["wait"](lambda: self.find("customers"), "Table failed to refresh")
            self.key("Home", "ctrl")
            self.key("Right")
            assert self.copy() == "Visible only on live table"
            self.command("pinned snapshots")
            self.find("Pinned results", Atspi.Role.DIALOG)
            assert self.copy() == "North Star"
            self.find("Ask AI", Atspi.Role.PUSH_BUTTON).press()
            self.find("AI assistance is off")
            self.find("Enable AI assistance", Atspi.Role.PUSH_BUTTON).press()
            self.find("Snapshot 1", Atspi.Role.LABEL)
            self.find("Your question")
            self.paste("Review this pinned result.")
            self.key("Return", "ctrl")
            self.find("Review shared context", Atspi.Role.DIALOG)
            self.key("a", "ctrl")
            first = json.loads(self.copy())
            assert first["destination"] == "Pinned snapshot" and not first["result"]["selected_cells"]
            self.key("Escape")
            self.find("Discard pinned context", Atspi.Role.PUSH_BUTTON).press()
            self.find("Selected cells", Atspi.Role.CHECK_BOX).press()
            self.find("Review context", Atspi.Role.PUSH_BUTTON).press()
            self.find("Review shared context", Atspi.Role.DIALOG)
            self.key("a", "ctrl")
            payload = self.copy()
            result = json.loads(payload)["result"]
            assert result["kind"] == "pinned" and "Visible only on live table" not in payload
            assert result["selected_cells"] == [{"row": 0, "column": 1, "value": {"Text": "North Star"}}]
            desktop["Driver"].snap(self, "pins-review")
            self.key("Escape")
            self.key("Escape")
            assert not self.data("state").get("history") and not sentinel.exists()
        for filename in ("session.json", "state.json"):
            text = (self.state / filename).read_text()
            assert "North Star" not in text and "Review this pinned result" not in text
        print("Native snapshot evidence: Ask AI, local review, opt-in original values and no agent invocation passed")


if __name__ == "__main__":
    grid["run"](SnapshotDriver)
    grid["run"](EvidenceDriver)
