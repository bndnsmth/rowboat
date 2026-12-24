#!/usr/bin/env python3
"""Launch the XCB host under an isolated Sway/Xwayland pair."""
import json
from pathlib import Path
import runpy
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]


class Driver(grid["GridDriver"]):
    def app_env(self):
        assert self.env.get("DISPLAY")
        return {k: v for k, v in self.env.items() if k != "WAYLAND_DISPLAY"}

    def snap(self, name):
        return desktop["Driver"].snap(self, "x11-" + name)

    def key(self, key, *mods):
        names = {"ctrl": "Control_L", "shift": "Shift_L"}
        self.run(self.root / "xtest", *(names[m] for m in mods), key)
        time.sleep(.18)

    def text(self, text):
        self.paste(text)

    def hosts(self):
        windows = {}

        def visit(node):
            if node.get("pid") == self.app.pid:
                props = node.get("window_properties") or {}
                assert node["shell"] == "xwayland", node["shell"]
                assert props["class"] == "dev.bndnsmth.rowboat" and props["instance"] == "rowboat", props
                windows[node["name"]] = node
            for child in node.get("nodes", []) + node.get("floating_nodes", []):
                visit(child)

        visit(json.loads(self.run("swaymsg", "-rt", "get_tree")))
        return windows

    def focus(self, name):
        wait(lambda: self.hosts().get(name, {}).get("focused"), f"Did not focus {name}")
        time.sleep(.25)

    def exercise(self):
        self.setup()
        self.run("cc", Path(__file__).with_name("test-x11.c"), "-lXtst", "-lX11",
                 "-o", self.root / "xtest")
        self.run("swaymsg", "focus_on_window_activation", "smart")
        self.run("swaymsg", "output", "*", "mode", "2120x800")
        self.start("--connection", "Workshop")
        self.focus("Rowboat")
        # The first key event binds the test keyboard to the Xwayland seat.
        self.key("Shift_L")
        query = "SELECT name FROM customers ORDER BY id;"
        self.paste(query)
        self.key("Return", "ctrl")
        self.history(1)
        assert self.data("state")["history"][0]["sql"] == query, self.data("state")["history"]
        self.key("F6")
        self.key("Home", "ctrl")
        assert self.copy() == "North Star"
        self.command("move to separate window")
        other = "Rowboat — Workshop"
        self.focus(other)
        assert self.windows() == 2
        self.snap("independent")
        # Activate the main window from the native title bar on the satellite.
        rect = self.hosts()[other]["rect"]
        self.click(rect["x"] + 24, rect["y"] + 23)
        self.focus("Rowboat")
        self.key("t", "ctrl")
        self.key("p", "ctrl")
        self.text("open window Workshop")
        self.key("Return")
        self.focus(other)
        self.snap("activated")
        self.click(rect["x"] + 24, rect["y"] + 23)
        self.focus("Rowboat")
        self.quit()
        assert len(self.data("state")["history"]) == 1
        print("X11: WM_CLASS, SQL, clipboard, two hosts and focus activation passed")


if __name__ == "__main__":
    grid["run"](Driver, x11=True)
