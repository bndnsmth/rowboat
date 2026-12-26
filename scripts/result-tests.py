#!/usr/bin/env python3
"""Scoped Find and result navigation with native keyboard, mouse and AT-SPI."""
from pathlib import Path
import runpy

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
Atspi = stream["Atspi"]
grid = stream["grid"]


class Driver(stream["Driver"]):
    def search(self, text, *, pointer=False):
        if pointer:
            assert not any(n.role == Atspi.Role.ENTRY and n.name == "Find in loaded rows" for n in self.tree())
            x, y, w, h = self.find("Find in loaded rows", Atspi.Role.PUSH_BUTTON).bounds()
            self.click(x + w // 2, y + h // 2)
        else:
            if any(n.name.startswith("SQL editor") and n.has(Atspi.StateType.FOCUSED) for n in self.tree()):
                self.key("F6")
            self.key("f", "ctrl")
        self.field()
        self.text(text)
        assert self.field().text() == text

    def field(self):
        return self.find("Find in loaded rows", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)

    def geometry(self, rows, screen):
        _, _, _, editor = self.find("SQL editor", Atspi.Role.ENTRY).bounds()
        _, _, _, grid_height = self.find(f"{rows} rows, 2 columns").bounds()
        assert editor >= 12 + 4 * 23, (screen, editor)
        visible = (grid_height - 38) // 27
        assert visible >= {960: 10, 1280: 16, 1440: 20}[screen], (screen, visible)
        print(f"{screen}: {editor}px editor, {visible} complete rows")

    def exercise(self):
        self.setup()
        with self.window():
            sql = """WITH RECURSIVE numbers(id) AS (
  VALUES (1) UNION ALL SELECT id+1 FROM numbers WHERE id<100
) SELECT id, CASE WHEN id%3=0 THEN 'open' ELSE 'paid' END AS status FROM numbers;
SELECT 42 AS id, 'paid' AS status; UPDATE customers SET name=name WHERE 0;"""
            self.run_all(sql, 1)
            self.find("Choose query result · 1 of 3")
            self.search("open", pointer=True)
            self.find("33 of 100 · Query details")
            self.geometry(33, 1280)
            self.snap("find")
            self.key("Return", "ctrl")
            self.history(1)
            self.key("Page_Down", "alt")
            self.find("2 of 3")
            assert self.first_cell() == "42"
            self.key("Page_Up", "alt")
            self.find("33 of 100 · Query details")
            assert self.field().text() == "open"
            self.key("Escape")
            self.find("100 rows · Query details")
            self.key("Home", "ctrl")
            assert self.copy() == "1"
            self.key("Page_Up", "alt")
            self.find("3 of 3")
            self.find("0 rows affected")
            self.key("Page_Down", "alt")
            self.find("1 of 3")
            self.search("missing")
            self.find("No matching rows")
            self.find("Clear Find").press()
            self.find("100 rows · Query details")
            self.run("swaymsg", "output", "*", "mode", "960x640")
            self.search("paid")
            self.find("67 of 100 · Query details")
            self.geometry(67, 960)
            self.snap("find-compact")
            self.key("Escape")
            self.key("Home", "ctrl")
            self.key("Down")
            assert self.copy() == "2"
            self.key("Return", "ctrl")
            self.history(1)
            self.search("open")
            self.find("33 of 100 · Query details")
            self.run_all(sql, 2)
            self.find("Choose query result · 1 of 3")
            self.find("100 rows · Query details")
            self.run("swaymsg", "output", "*", "mode", "1440x940")
            self.search("open")
            self.geometry(33, 1440)
            self.snap("find-large")
            self.history(2)
        print("Native results: Find, Escape, clear, Alt+PageUp/Down, affected rows, zero matches, rerun and no accidental SQL passed")


if __name__ == "__main__":
    grid["run"](Driver)
