#!/usr/bin/env python3
"""Lose PostgreSQL before Apply can begin and preserve a non-replayable edit."""
import json
from pathlib import Path
import runpy

handshake = runpy.run_path(str(Path(__file__).with_name("handshake-tests.py")))
grid, wait, Atspi = handshake["grid"], handshake["wait"], handshake["Atspi"]
button, dialog = handshake["button"], handshake["dialog"]


class Driver(handshake["Driver"]):
    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, "reconnect-edits-" + name)

    def exercise(self):
        self.setup(*self.endpoint)
        fault = handshake["ReplyFault"](self.endpoint[0])
        with fault.serve() as port, self.registry():
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            self.open("--connection", "Workshop")
            self.find("customers")
            draft = "DELETE FROM customers; -- never submit"
            self.editor(draft)
            self.table()
            self.stage("Pending name", "Staged")
            marker, = self.batches()
            original, = fault.clients
            fault.finish(original)
            self.find("Apply change", button).press()
            self.find("Session lost · Apply unavailable")
            self.find("No edits submitted")
            self.find("Staged value · Pending name")
            self.without("Apply change")
            self.snap("retained")
            expected = dict(marker, phase="Stale")
            wait(lambda: self.batches() == [expected], "Lost session left resumable evidence")
            self.find("Review reconnect", button).press()
            self.find("Reconnect", dialog)
            self.find("1 staged change will be saved for inspection only")
            self.key("Return", "ctrl")
            self.find("Acknowledge the unknown outcome", Atspi.Role.ALERT)
            self.find("I understand").press()
            self.snap("consent")
            archive = self.state / "session.json"
            retained = self.root / "preserved.json"
            archive.rename(retained)
            archive.mkdir()
            try:
                self.find("Replace session & reconnect", button).press()
                self.find("Recovery unavailable")
                self.find("1 staged change will be saved for inspection only")
                assert fault.accepted == 1
                self.snap("blocked")
            finally:
                archive.rmdir()
                retained.rename(archive)
            self.find("Replace session & reconnect", button).press()
            self.find("Saved edit batches: 1")
            self.find("3 rows, 5 columns", Atspi.Role.TABLE)
            self.without("Apply change", "Recovery unavailable", "Pending name")
            assert fault.accepted == 2 and self.batches() == [expected]
            self.find("Recover staged edits", button).press()
            self.find("Evidence only · original execution unavailable")
            self.find("Inspect", button).press()
            self.find("Compare current row", button).press()
            self.find("Recheck", button)
            self.find("Pending name")
            self.find("North Star")
            self.without("Validate & review", "Apply change", "Edit fresh row")
            self.snap("detached")
            self.key("Escape")
            self.request()
            self.find("1 saved edit draft")
            self.finish("Keep drafts & close")
            self.history(0)
            assert self.name() == "North Star" and self.batches() == [expected]
            assert self.data()["tabs"][0]["sql"] == draft
            self.open()
            self.find("Offline")
            self.find("Saved edit batches: 1")
            self.find("Recover staged edits", button).press()
            self.find("Evidence only · original execution unavailable")
            self.key("Escape")
            self.request()
            self.finish("Keep drafts & close")
            assert self.batches() == [expected] and self.data()["tabs"][0]["sql"] == draft
            self.history(0)
            print("Disconnected before BEGIN: blocked Apply, failed checkpoint, explicit replacement, "
                  "fresh comparison and offline restart retained the exact evidence and SQL without replay")


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
        Driver.endpoint = db
        grid["run"](Driver)
