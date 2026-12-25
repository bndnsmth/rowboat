#!/usr/bin/env python3
"""Exercise keyboard and pointer menus on a small native workbench."""
from pathlib import Path
import json
import runpy

access = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
grid, Atspi = access["grid"], access["Atspi"]
desktop, wait = grid["desktop"], grid["wait"]


class Driver(access["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"menu-{name}")

    def exercise(self):
        self.setup()
        settings = self.data("state")
        settings["preferences"] = {"interface_font_size": 16.0}
        (self.state / "state.json").write_text(json.dumps(settings))
        self.run("swaymsg", "output", "*", "mode", "960x640")
        with access["accessibility"](self.root, self.env) as registry:
            self.start("--connection", "Workshop")
            self.observe(*registry)
            self.menus()

    def open_menu(self, title, first):
        x, y, w, h = self.find(title, Atspi.Role.PUSH_BUTTON).bounds()
        self.click(x + w // 2, y + h // 2)
        left, top, width, height = self.find(first, Atspi.Role.PUSH_BUTTON).bounds()
        assert left <= x + w and left + width >= x
        assert y + h <= top < y + h + 60, (title, y, top)

    def menus(self):
        self.text("SELECT 123 AS n;")
        self.key("Return", "ctrl")
        wait(lambda: self.data("state").get("history"), "No initial SQL result")
        self.key("F10")
        self.key("Down")
        self.snap("workspace")
        self.key("Escape")
        self.key("a", "ctrl")
        assert self.copy() == "SELECT 123 AS n;"
        self.open_menu("Run options", "Run current statement")
        self.find("Run selection · Ctrl Enter", Atspi.Role.PUSH_BUTTON)
        self.find("Run all · Ctrl Shift Enter", Atspi.Role.PUSH_BUTTON)
        self.key("Escape")
        self.open_menu("Grid: view only", "Run current statement")
        self.key("Escape")
        self.open_menu("Query actions", "Open SQL file")
        self.snap("query")
        self.key("End")
        self.snap("last")
        self.key("Home")
        self.click(240, 270)  # Outside dismissal must not reach the grid.
        self.key("a", "ctrl")
        assert self.copy() == "SELECT 123 AS n;"
        self.open_menu("Query actions", "Open SQL file")
        for _ in range(4):
            self.key("Down")
        self.snap("parameters")
        self.key("Return")
        self.find("Query parameters", Atspi.Role.DIALOG)
        self.snap("form")
        self.key("Escape")
        self.key("F6")
        self.key("Home", "ctrl")
        # AT-SPI can return "TSV with headers" before the plain TSV action.
        self.open_menu("Clipboard actions", "TSV · Ctrl Shift C")
        self.snap("clipboard")
        self.key("Down")
        self.key("Return")
        assert self.run("wl-paste", "-n").strip() == "n\n123"
        assert len(self.data("state")["history"]) == 1
        self.quit()
        print("Native menus: small window, scrolling, keyboard, focus, outside dismissal and clipboard passed")


if __name__ == "__main__":
    grid["run"](Driver)
