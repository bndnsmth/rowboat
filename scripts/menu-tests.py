#!/usr/bin/env python3
"""Exercise keyboard and pointer menus on a small native workbench."""
from pathlib import Path
import json
import runpy

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]


class Driver(grid["GridDriver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"menu-{name}")

    def exercise(self):
        self.setup()
        settings = self.data("state")
        settings["preferences"] = {"interface_font_size": 16.0}
        (self.state / "state.json").write_text(json.dumps(settings))
        self.run("swaymsg", "output", "*", "mode", "960x640")
        self.start("--connection", "Workshop")
        self.text("SELECT 123 AS n;")
        self.key("Return", "ctrl")
        wait(lambda: self.data("state").get("history"), "No initial SQL result")
        self.key("F10")
        self.key("Down")
        self.snap("workspace")
        self.key("Escape")
        self.key("a", "ctrl")
        assert self.copy() == "SELECT 123 AS n;"
        self.click(920, 115)
        self.snap("query")
        self.key("End")
        self.snap("last")
        self.key("Home")
        self.click(240, 270)  # Outside dismissal must not reach the grid.
        self.key("a", "ctrl")
        assert self.copy() == "SELECT 123 AS n;"
        self.click(920, 115)
        for _ in range(4):
            self.key("Down")
        self.snap("parameters")
        self.key("Return")
        self.snap("form")
        self.key("Escape")
        self.key("F6")
        self.key("Home", "ctrl")
        self.click(920, 259)
        self.snap("clipboard")
        self.key("Down")
        self.key("Return")
        assert self.run("wl-paste", "-n").strip() == "n\n123"
        assert len(self.data("state")["history"]) == 1
        self.quit()
        print("Native menus: small window, scrolling, keyboard, focus, outside dismissal and clipboard passed")


if __name__ == "__main__":
    grid["run"](Driver)
