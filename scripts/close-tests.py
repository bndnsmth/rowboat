#!/usr/bin/env python3
"""Exercise guarded shutdown, real disk failures and detached hosts in a private compositor."""
from contextlib import contextmanager
from pathlib import Path
import runpy
import time

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, wait, Atspi = stream["grid"], stream["wait"], stream["Atspi"]
field, dialog, button = Atspi.Role.ENTRY, Atspi.Role.DIALOG, Atspi.Role.PUSH_BUTTON
focused = Atspi.StateType.FOCUSED


class Driver(stream["Driver"]):
    def snap(self, name):
        return stream["desktop"]["Driver"].snap(self, "close-" + name)

    @contextmanager
    def registry(self):
        with stream["at"]["accessibility"](self.root, self.env) as registry:
            self.access = registry
            try:
                yield
            except Exception:
                if self.app and self.app.poll() is None and hasattr(self, "cache"):
                    self.dump()
                raise

    def open(self, *args):
        self.start(*args)
        self.observe(*self.access)

    def request(self, workspace=False):
        self.run("swaymsg", "[con_id=__focused__]", "kill")
        self.find("Close workspace?" if workspace else "Close Rowboat?", dialog)
        self.find("Cancel", button, focused)

    def without(self, *texts):
        for n in self.tree():
            assert not any(s in n.name or s in n.description for s in texts), n

    def finish(self, label):
        self.find(label, button).press()
        assert self.app.wait(10) == 0, self.log.read_text()
        self.app = None

    def parameters(self):
        sql = "SELECT :account AS account;"
        value = "private-parameter-94"
        self.editor(sql)
        self.key("Return", "ctrl")
        self.find("Value for :account", field, focused)
        self.paste(value)
        self.request()
        self.find("Unstaged input")
        self.find("Discard input & close", button)
        self.without("Keep drafts", "Confirm close", "Close without saving", value)
        self.key("Return", "ctrl")
        self.find("Cancel", button, focused)
        self.snap("parameters")
        self.key("Escape")
        assert self.find("Value for :account", field, focused).text() == value
        self.request()
        self.finish("Discard input & close")
        assert self.data()["tabs"][0]["sql"] == sql
        assert not self.data("state").get("history")
        assert all(value not in (self.state / f).read_text() for f in ("session.json", "state.json"))
        print("Parameter form: Cancel restored focus and input, Discard preserved SQL and no values or History")

    def satellite(self):
        self.open("--connection", "Workshop")
        self.find("customers")
        self.table()
        self.stage("Never submitted", "Staged")
        self.run("swaymsg", "output", "*", "mode", "2120x768")
        self.run("swaymsg", "focus_on_window_activation", "smart")
        self.command("move to separate window")
        wait(lambda: self.windows() == 2, "Missing second window")
        self.find("Connections", dialog)
        self.request(workspace=True)
        self.find("1 pending row edit")
        self.find("in the other Rowboat window")
        self.snap("satellite")
        self.key("Escape")
        self.find("Connections", dialog)
        self.run("swaymsg", '[title="^Rowboat$"]', "focus")
        self.request()
        self.find("1 pending row edit")
        self.find("in the other Rowboat window")
        self.run("swaymsg", '[title="^Rowboat — Workshop$"]', "kill")
        self.key("Return", "ctrl")
        self.find("Close Rowboat?", dialog)
        assert self.windows() == 2
        self.snap("main")
        self.find("Cancel", button).press()
        self.find("Connections", dialog)
        self.request()
        self.finish("Keep drafts & close")
        assert self.name() == "North Star"
        assert len(self.batches()) == 1 and self.batches()[0]["phase"] == "Staged"
        assert (self.state / "session.json").stat().st_mode & 0o777 == 0o600
        self.run("swaymsg", "output", "*", "mode", "1280x800")
        print("Satellite: only the owning window answered; main close included the satellite and kept the edit")

    def storage(self):
        self.open()
        self.find("Offline")
        self.find("Saved edit batches: 1")
        self.request()
        self.find("1 saved edit draft")
        self.without("pending row edit")
        self.snap("restored")
        archive = self.state / "session.json"
        retained = self.root / "original.json"
        archive.rename(retained)
        archive.mkdir()
        self.find("Discard edits & close", button).press()
        self.find("Close without saving", button)
        self.without("Discard edits", "Keep drafts")
        self.find("1 saved edit draft")
        self.snap("disk-error")
        self.key("Escape")
        self.find("Saved edit batches: 1")
        archive.rmdir()
        retained.rename(archive)
        self.request()
        self.find("1 saved edit draft")
        self.finish("Discard edits & close")
        assert not self.batches() and self.name() == "North Star"
        assert not self.data("state").get("history")
        self.open()
        self.find("Offline")
        self.without("Saved edit batches")
        self.quit()
        assert not self.batches()
        # An unreadable recovery file must be preserved even on explicit exit.
        archive.write_bytes(b'{"version":6,')
        self.open()
        self.find("Connections", dialog)
        self.request()
        self.without("Discard edits", "Keep drafts", "Confirm close")
        self.finish("Close without saving")
        assert archive.read_bytes() == b'{"version":6,'
        print("Recovery: failed Discard kept the draft, retry cleared it, corrupt input survived explicit exit")

    def exercise(self):
        self.setup()
        with self.registry():
            self.open("--connection", "Workshop")
            self.parameters()
            self.satellite()
            self.storage()


class PostgreSQL(Driver):
    endpoint = ()

    def exercise(self):
        self.setup(*self.endpoint)
        with self.registry():
            self.open("--connection", "Workshop")
            self.editor("BEGIN; UPDATE customers SET name='pending' WHERE id=1; SELECT pg_sleep(2);")
            self.key("Return", "ctrl", "shift")
            self.find("Stop", button)
            self.request()
            self.find("An operation is running")
            self.without("Confirm close", "Discard", "Keep drafts", "Roll back & close")
            self.snap("busy")
            self.find("Roll back & close", button)
            self.find("Cancel", button, focused)
            time.sleep(.3)
            assert self.app.poll() is None, "Completion must not grant permission to close"
            self.snap("transaction")
            self.finish("Roll back & close")
            assert self.name() == "North Star"
            assert len(self.data("state")["history"]) == 1
            print("PostgreSQL: completion required fresh consent, rollback left the original row intact")


if __name__ == "__main__":
    grid["run"](Driver)
    with grid["edit"]["fixtures"]["postgres"]() as db:
        PostgreSQL.endpoint = db
        grid["run"](PostgreSQL)
