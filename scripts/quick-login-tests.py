#!/usr/bin/env python3
"""Review saved destinations in the owning window using private databases."""
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
field, dialog, button, focused = close["field"], close["dialog"], close["button"], close["focused"]
selected = Atspi.StateType.SELECTED
ctl = grid["edit"]["CTL"]


class Driver(close["Driver"]):
    endpoint = ()

    def snap(self, name):
        return close["stream"]["desktop"]["Driver"].snap(self, "quick-login-" + name)

    def choose(self, name, expected):
        self.key("p", "ctrl")
        self.find("Quick Open", dialog)
        self.paste(name)
        self.find(expected, state=selected)
        self.key("Return")

    def backends(self):
        query = "SELECT pid FROM pg_stat_activity WHERE datname=current_database() AND pid<>pg_backend_pid()"
        result = sp.check_output(
            [ctl, "--connection", "Ledger", "query", "--sql", query, "--format", "json-envelope"],
            env={**self.env, "ROWBOAT_PASSWORD": self.endpoint[1]}, timeout=6)
        return [row[0] for row in json.loads(result)["results"][0]["rows"]]

    def review(self, secret=None):
        self.find("Connect to Ledger", dialog)
        self.find(self.endpoint[0])
        self.find("Read only")
        password = self.find("Session password", field, focused)
        assert not password.text()
        assert self.backends() == []
        if secret is None:
            self.paste(self.endpoint[1])
        else:
            # Only type the public, deliberately incorrect fixture here.
            assert secret == "wrong-password-test"
            self.run("wtype", "--", secret)
            wait(lambda: self.find("Session password", field, focused).text() == "•" * len(secret),
                 "Masked field lost input during a burst")
        mask = self.find("Session password", field, focused).text()
        assert mask and set(mask) == {"•"}
        self.without(self.endpoint[1])

    def host(self, title):
        def match():
            def found(node):
                if node.get("name") == title and node.get("pid") == self.app.pid:
                    return node.get("focused")
                return any(found(child) for child in node.get("nodes", []) + node.get("floating_nodes", []))
            return found(json.loads(self.run("swaymsg", "-rt", "get_tree")))
        wait(match, f"Wrong keyboard window, wanted {title}")
        time.sleep(.25)

    def exercise(self):
        self.setup()
        state = self.data("state")
        host, port = self.endpoint[0].split(":")
        missing = self.root / "missing.sqlite"
        state["connections"].extend([
            dict(state["connections"][0], name="Archive", id="archive",
                 file={"path": str(missing), "mode": "CreateIfMissing"}),
            dict(id="ledger", name="Ledger", engine="Postgres", host=host, port=int(port),
                 database="workbench", username="postgres", ssl_mode="disable", read_only=True, group="Test", color="blue"),
        ])
        (self.state / "state.json").write_text(json.dumps(state))
        self.run("swaymsg", "focus_on_window_activation", "smart")
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("customers")
            draft = "DELETE FROM customers; -- must stay offline"
            self.editor(draft)
            self.choose("missing.sqlite", "Archive · SQLite connection")
            self.find("Connect to Archive", dialog)
            self.find("Connect", button, focused)
            self.find("missing file will not be created")
            self.key("Escape")
            self.find("No active connection")
            self.editor("-- Preserve this draft")
            self.choose("Archive", "Archive · SQLite connection")
            self.find("Connect to Archive", dialog)
            self.key("Return")
            self.find("Cannot open database file. Check the path, file format and permissions.")
            assert not missing.exists()
            self.choose("Archive", "Archive · SQLite connection")
            self.find("Connection settings", button).press()
            self.find("Connection settings", dialog)
            assert self.find("Database file", field).text() == str(missing)
            assert not self.find("Create file if missing").has(Atspi.StateType.CHECKED)
            self.key("Escape")
            self.key("Escape")
            self.choose("Workshop", "Workshop · SQLite connection")
            self.find("customers")
            assert self.find("SQL editor", field, focused).text() == draft
            self.history(0)
            self.run("swaymsg", "output", "*", "mode", "2120x768")
            self.choose("Open window Ledger", "Open window: Ledger")
            other = "Rowboat — Ledger"
            self.host(other)
            self.review()
            self.snap("review")
            self.key("Escape")
            self.choose("workbench", "Ledger · PostgreSQL connection")
            self.review("wrong-password-test")
            self.key("Return", "ctrl")
            self.find("Authentication failed")
            self.find("Enter password", button).press()
            self.host("Rowboat")
            self.find("Reconnect", dialog)
            assert not self.find("Session password", field, focused).text()
            self.key("Escape")
            self.key("Escape")
            self.choose("Ledger", "Ledger · PostgreSQL connection")
            self.host(other)
            self.review()
            self.key("Return", "ctrl")
            self.find("Switch database · workbench")
            pid, = self.backends()
            self.history(0)
            self.key("a", "ctrl")
            self.paste("SELECT pg_backend_pid(), current_setting('default_transaction_read_only');")
            self.key("Return", "ctrl")
            assert not self.entry(1).get("error")
            self.key("F6")
            self.key("Home", "ctrl")
            self.key("End", "shift")
            assert self.copy() == f"{pid}\ton"
            self.choose("Workshop", "Workshop · SQLite connection")
            self.host("Rowboat")
            self.key("a", "ctrl")
            assert self.copy() == draft
            for query in ("Ledger", "Open window Ledger"):
                self.choose(query, "Open window: Ledger" if "window" in query else "Ledger · PostgreSQL connection")
                self.host(other)
                assert self.windows() == 2 and self.backends() == [pid]
                self.without("Connect to Ledger")
                self.choose("Workshop", "Workshop · SQLite connection")
                self.host("Rowboat")
            self.choose("Ledger", "Ledger · PostgreSQL connection")
            self.host(other)
            self.command("disconnect")
            wait(lambda: not self.backends(), "Disconnect retained a live PostgreSQL session")
            self.choose("Ledger", "Ledger · PostgreSQL connection")
            self.review()
            self.key("Escape")
            self.run("swaymsg", "[con_id=__focused__]", "kill")
            wait(lambda: self.windows() == 1, "Offline workspace did not archive")
            self.host("Rowboat")
            self.choose("Ledger", "Ledger · PostgreSQL connection")
            self.review()
            self.key("Escape")
            assert self.windows() == 1
            assert self.find("SQL editor", field, focused).text().startswith("SELECT pg_backend_pid()")
            assert self.backends() == []
            assert len(self.data()["workspaces"]) == 3 and self.name() == "North Star"
            self.history(1)
            self.quit()
        for path in (self.log, self.state / "session.json", self.state / "state.json"):
            assert all(value not in path.read_text() for value in (self.endpoint[1], "wrong-password-test"))
        assert not missing.exists() and self.name() == "North Star"
        print("New, failed, live, disconnected and archived owners; no missing file creation, password leak, duplicate backend or draft replay")


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
        Driver.endpoint = db
        grid["run"](Driver)
