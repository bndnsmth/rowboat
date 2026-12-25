#!/usr/bin/env python3
"""Exercise local storage failures in a disposable native window and profile directory."""
import fcntl
from pathlib import Path
import runpy
import sqlite3
import subprocess as sp

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
grid, wait = close["grid"], close["wait"]
field, button, dialog = close["field"], close["button"], close["dialog"]
Atspi = close["Atspi"]


class Storage(close["Driver"]):
    def snap(self, name):
        return close["stream"]["desktop"]["Driver"].snap(self, "storage-" + name)

    def loss(self):
        self.request()
        self.without("Discard edits", "Keep drafts", "Confirm close")
        self.finish("Close without saving")

    def check_files(self, original, archive):
        assert self.state_file.read_bytes() == original
        assert self.session_file.read_bytes() == archive
        with sqlite3.connect(self.root / "test.sqlite") as db:
            assert db.execute("SELECT name FROM customers WHERE id=1").fetchone() == ("North Star",)

    def locked_browser(self):
        def disabled(*labels):
            for label in labels:
                target = self.find(label)
                assert not target.has(Atspi.StateType.ENABLED), target
                assert not target.has(Atspi.StateType.FOCUSABLE), target
        self.find("Profile storage is read-only or unavailable.")
        disabled("Import…", "Export…")
        self.without("New connection", "Open SQLite file", "PostgreSQL…", "Connection URL…")
        self.key("n", "ctrl")
        self.find("Connections", dialog)
        self.find("Find a connection", field, close["focused"])
        self.key("Down")
        self.find("Workshop", button, Atspi.StateType.SELECTED)
        self.key("Return")
        self.find("Workshop", dialog)
        disabled("Edit ·", "Remove…", "Export…")
        self.find("Open workspace", button, close["focused"])
        self.snap("locked-detail")
        self.key("Return")
        self.find("customers")
        self.find("SQL editor", field)
        self.find("State not saved")
        self.without("recovered safely")
        self.editor("CREATE TEMP TABLE still_here AS SELECT 923 AS n;")
        self.key("Return", "ctrl")
        self.find("Finished")
        self.editor("SELECT n FROM still_here;")
        self.find("Connections", button).press()
        self.find("Local / Workshop", button).press()
        self.find("Switch to workspace", button, close["focused"])
        disabled("Remove… · Close the workspace first")
        self.key("Return")
        assert self.find("SQL editor", field, close["focused"]).text() == "SELECT n FROM still_here;"
        self.key("Return", "ctrl")
        self.find("Query details", button)
        assert self.first_cell() == "923"
        self.find("Connections", button).press()
        self.find("Write SQL offline", button).press()
        self.find("No active connection")
        self.editor("-- local draft")
        assert self.find("SQL editor", field).text() == "-- local draft"
        print("Restricted Connections: keyboard review, retained temporary table and offline draft; profile and file actions disabled")

    def restricted(self):
        sql = "UPDATE customers SET name='must not run' WHERE id=1;"
        source = self.root / "launch.sql"
        source.write_text(sql)
        self.open("--connection", "Workshop")
        self.find("customers")
        draft = "SELECT 'recovered safely' AS note;"
        self.editor(draft)
        self.quit()
        original = self.state_file.read_bytes()
        archive = self.session_file.read_bytes()
        assert self.data()["tabs"][0]["sql"] == draft

        corrupt = b'{"connections":['
        self.state_file.write_bytes(corrupt)
        self.open()
        self.find("Unavailable connection")
        assert self.find("SQL editor", field).text() == draft
        self.find("Recovery unavailable")
        self.find("Local saves disabled")
        self.without("Connect workspace")
        self.snap("offline")
        self.editor("SELECT 'ephemeral text';")
        self.find("Save SQL to file", button).press()
        self.find("SQL file path", field, close["focused"])
        copy = self.root / "recovered.sql"
        self.paste(str(copy))
        self.find("Save to new file", button).press()
        wait(copy.exists, "Could not rescue SQL from a restricted workspace")
        assert copy.read_text() == "SELECT 'ephemeral text';" and copy.stat().st_mode & 0o777 == 0o600
        self.find("Connections", button).press()
        self.find("Preferences", button).press()
        self.find("Preferences are read-only")
        self.key("Escape")
        self.loss()
        self.check_files(corrupt, archive)

        self.open("--connection", "Workshop", "--query", source)
        self.find("Saved connection not found")
        assert self.find("SQL editor", field).text() == sql
        self.snap("missing")
        self.loss()
        self.check_files(corrupt, archive)

        self.state_file.write_bytes(original)
        with (self.state / "session.lock").open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.open()
            self.find("This data directory is open")
            self.find("Workshop")
            self.without(draft, "SQL editor")
            self.snap("locked")
            self.locked_browser()
            self.loss()
        self.check_files(original, archive)
        self.open("--connection", "Removed", "--query", source)
        self.find("Saved connection not found")
        assert self.find("SQL editor", field).text() == sql
        self.request()
        self.finish("Confirm close")
        assert [t["sql"] for t in self.data()["tabs"]] == [draft, sql]
        assert not self.data("state").get("history")
        assert self.name() == "North Star"
        print("Invalid state, lock contention and missing startup profile: drafts survived, no SQL submitted")

    def exercise(self):
        self.setup()
        self.state_file = self.state / "state.json"
        self.session_file = self.state / "session.json"
        with self.registry():
            self.restricted()


class Delayed(Storage):
    def app_env(self):
        return dict(super().app_env(), LD_PRELOAD=str(self.fixture))

    def exercise(self):
        self.setup()
        self.fixture = self.root / "hold-state.so"
        sp.run(["cc", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC",
                Path(__file__).with_name("hold-state.c"), "-o", self.fixture], check=True)
        with self.registry():
            hold, waiting, reject = (self.state / name for name in ("hold", "waiting", "reject"))
            hold.touch()
            try:
                self.open("--connection", "Workshop")
                wait(waiting.exists, "The fixture never received a state.json publication")
                self.find("customers")
                assert not self.data("state").get("last_connection_id")
                for number in (11, 22, 33):
                    self.editor(f"SELECT {number} AS n;")
                    self.key("Return", "ctrl")
                    self.find("Query details", button)
                    assert self.first_cell() == str(number)
                wait(lambda: self.data().get("tabs", [{}])[0].get("sql") == "SELECT 33 AS n;",
                     "SQL recovery stopped while state.json was busy")
                assert not self.data("state").get("history")
                self.snap("pending")
            finally:
                hold.unlink(missing_ok=True)
            self.history(3)
            state = self.data("state")
            assert state["last_connection_id"] == "workshop-test"
            assert [r["sql"] for r in state["history"]] == [f"SELECT {n} AS n;" for n in (11, 22, 33)]
            print("Held state publication: editor, results and SQL recovery stayed live; all three History entries flushed")

            reject.touch()
            self.editor("SELECT 44 AS n;")
            self.key("Return", "ctrl")
            self.find("State not saved")
            self.find("Finished")
            assert self.first_cell() == "44"
            self.snap("rejected")
            self.request()
            self.find("will retry before closing")
            self.find("Confirm close", button).press()
            self.find("Close without saving", button)
            self.key("Escape")
            assert self.first_cell() == "44" and self.data("state") == state
            reject.unlink()
            self.editor("SELECT 55 AS n;")
            self.key("Return", "ctrl")
            self.history(5)
            self.without("State not saved", "Recovery unavailable")
            self.quit()
            assert [e["sql"] for e in self.data("state")["history"][-2:]] == ["SELECT 44 AS n;", "SELECT 55 AS n;"]
            print("Rejected state publication: preserved results, explicit loss guard, retry and exact History passed")


if __name__ == "__main__":
    grid["run"](Storage)
    grid["run"](Delayed)
