#!/usr/bin/env python3
"""Switch retained windows using only Rowboat's controls in a private compositor."""
import json
from pathlib import Path
import runpy
import time

board = runpy.run_path(str(Path(__file__).with_name("dashboard-tests.py")))
grid, desktop, wait = board["grid"], board["desktop"], board["wait"]
at = board["at"]
Atspi = at["Atspi"]


class Driver(board["Window"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"workspace-{name}")

    def hosts(self):
        found = {}

        def walk(node):
            if node.get("pid") == self.app.pid:
                assert node["app_id"] == "dev.bndnsmth.rowboat", (node["name"], node["app_id"])
                found[node["name"]] = node
            for child in node.get("nodes", []) + node.get("floating_nodes", []):
                walk(child)

        walk(json.loads(self.run("swaymsg", "-r", "-t", "get_tree")))
        return found

    def focused(self, title):
        wait(lambda: self.hosts().get(title, {}).get("focused"),
             f"Keyboard focus did not reach {title}", timeout=3)
        time.sleep(.23)
        assert self.windows() == 2

    def switch(self, name, title):
        self.command("switch workspace")
        self.text(name)
        self.snap("choose-" + name)
        self.key("Return")
        self.focused(title)

    def exercise(self):
        self.setup(*self.endpoint)
        self.run("swaymsg", "output", "*", "mode", "2120x768")
        # Sway defaults to urgency only. Permit focus for visible hosts in
        # this test compositor. No IPC focus command participates in a switch.
        self.run("swaymsg", "focus_on_window_activation", "smart")
        with at["accessibility"](self.root, self.env) as registry:
            self.start("--connection", "Workshop")
            self.observe(*registry)
            self.switch_windows()

    def switch_windows(self):
        main, other = "Rowboat", "Rowboat — Workshop"
        self.find("customers", timeout=8)
        editor = self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED, timeout=8)
        sql = "BEGIN; CREATE TEMP TABLE retained AS SELECT 42 AS n;"
        # Keep the Wayland offer alive until the editor consumes the paste.
        with self.clipboard_offer(sql.encode()):
            self.key("v", "ctrl")
            wait(lambda: editor.text() == sql, "Initial transaction did not reach the SQL editor")
        self.key("Return", "ctrl", "shift")
        self.history(1)
        pid, status, _, _, start = self.session()
        assert start and status == "idle in transaction"
        self.command("move to separate window")
        self.focused(other)
        self.snap("out")
        # Brand opens the manager in the main host, without moving the session.
        rect = self.hosts()[other]["rect"]
        self.click(rect["x"] + 24, rect["y"] + 23)
        self.focused(main)
        self.key("t", "ctrl")
        self.text("SELECT 'offline draft'")
        self.switch("Workshop", other)
        self.key("t", "ctrl")
        self.paste("SELECT n, pg_backend_pid() AS session FROM retained;")
        self.key("Return", "ctrl")
        self.history(2)
        assert not self.data("state")["history"][-1].get("error")
        current = self.session()
        assert current[0] == pid and current[4] == start
        self.snap("retained")
        self.switch("Offline", main)
        self.key("a", "ctrl")
        assert self.copy() == "SELECT 'offline draft'"
        # The disconnected draft skips the unavailable schema comparison.
        # Opening a menu must suppress Run even if the editor had focus.
        self.key("F10")
        self.key("Return", "ctrl")
        self.key("Home")
        for _ in range(3):
            self.key("Down")
        self.snap("activity")
        self.key("Return")
        self.focused(other)
        assert len(self.data("state")["history"]) == 2
        self.switch("Offline", main)
        self.key("p", "ctrl")
        self.text("open window Workshop")
        self.key("Return")
        self.focused(other)
        self.switch("Offline", main)
        rect = self.hosts()[main]["rect"]
        self.click(rect["x"] + 192, rect["y"] + 23)
        self.focused(other)
        assert len(self.data("state")["history"]) == 2 and self.session()[0] == pid
        self.key("t", "ctrl")
        self.text("ROLLBACK")
        self.key("Return", "ctrl")
        self.history(3)
        assert self.session()[4] is None
        self.switch("Offline", main)
        rect = self.hosts()[main]["rect"]
        self.click(rect["x"] + rect["width"] - 27, rect["y"] + 24)
        for _ in range(4):
            self.key("Down")
        self.snap("reattach")
        self.key("Return")
        wait(lambda: self.windows() == 1, "Reattachment failed")
        time.sleep(.25)
        assert self.session()[0] == pid
        self.quit()
        assert len(self.data()["workspaces"]) == 2
        assert any(t["sql"] == "SELECT 'offline draft'" for t in self.data()["tabs"])
        print("Window activation: grouped menu, keyboard, pointer, Quick Open, original transaction, temporary table and offline SQL passed")


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"]() as db:
        Driver.endpoint = db
        grid["run"](Driver)
