#!/usr/bin/env python3
"""Verify visible selection, real wheel axes and keyboard ownership on large results."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
grid, resize = record["grid"], record["resize"]
focused, field, table = record["focused"], record["field"], record["table"]
LARGE = """WITH RECURSIVE seq(n) AS (
  VALUES(0) UNION ALL SELECT n+1 FROM seq WHERE n<9999
) SELECT CASE WHEN n%2=0 THEN 'keep ' ELSE '' END || n || ':0' AS c0,
  """ + ", ".join(f"n || ':{i}' AS c{i}" for i in range(1, 12)) + " FROM seq ORDER BY n"
MIXED = """SELECT 41 AS id, 'first' AS detail;
UPDATE customers SET region=region WHERE id=1;
SELECT 42 AS id, 'empty' AS detail WHERE 1=0;
SELECT 43 AS id, 'last' AS detail;"""


def expected(n):
    return ("keep " if n % 2 == 0 else "") + "\t".join(f"{n}:{i}" for i in range(12))


class Driver(record["Driver"]):
    def snap(self, name):
        return super().snap("grid-keys-" + name)

    def edges(self):
        self.run_all(LARGE, 1)
        self.key("F6")
        _, _, _, height = self.selected(1, 1).bounds()
        self.key("End", "ctrl")
        self.selected(10000, 12)
        assert self.copy() == "9999:11"
        self.snap("last")
        self.key("Home")
        assert self.copy() == "9999:0"
        self.key("End")
        assert self.copy() == "9999:11"
        self.key("Home", "ctrl")
        for key, mods in [("Down", ("ctrl",)), ("Right", ("ctrl", "shift")),
                          ("Page_Down", ("ctrl",)), ("End", ("alt", "shift")),
                          ("Return", ("alt",)), ("space", ("ctrl", "shift"))]:
            self.key(key, *mods)
            self.selected(1, 1)
            assert self.copy() == "keep 0:0", (key, mods)
        self.key("Page_Down", "shift")
        rows = (height-38-12)//27
        self.selected(rows, 1)
        assert self.copy() == "\n".join(expected(n).split("\t")[0] for n in range(rows))
        self.key("Page_Up")
        self.selected(1, 1)
        self.key("End", "ctrl", "shift")
        assert "120000 cells selected" in self.selected(10000, 12).name
        self.key("F6")
        self.find("SQL editor", field, focused)
        self.key("Home", "ctrl")
        self.text("--")
        assert self.find("SQL editor", field, focused).text() == "--" + LARGE
        self.key("F6")
        self.selected(10000, 12)
        assert self.copy() == "\n".join(map(expected, range(10000)))
        self.key("Home", "ctrl")
        self.history(1)
        print("10,000 × 12 cells: edges, exact page, editor ownership and large rectangle passed")

    def units(self):
        self.key("f", "ctrl")
        self.find("Find in loaded rows", field, focused)
        self.text("keep")
        self.key("F6")
        x, y, _, _ = self.selected(1, 1).bounds()
        assert self.copy() == "keep 0:0"
        self.click(x+20, y+51)
        self.modified_click("shift", x+20, y+51+2*27)
        assert self.copy() == "\n".join(map(expected, (0, 2, 4)))
        self.snap("filtered")
        self.modified_click("shift", x+194, y+51+27)
        self.selected(2, 2)
        assert self.copy() == "2:1"
        self.key("space")
        assert self.copy() == "2:1"
        self.key("space", "shift")
        assert self.copy() == expected(2)
        self.key("Left", "shift")
        assert self.copy() == "2:10"
        self.modified_click("shift", x+20, y+51+3*27)
        assert self.copy() == expected(6)
        self.key("Down", "shift")
        assert self.copy() == "\n".join(map(expected, (6, 8)))
        self.key("f", "ctrl")
        self.key("End")
        self.key("space", "shift")
        assert self.find("Find in loaded rows", field, focused).text() == "keep "
        assert "selected" not in self.find("5000 rows", table).name
        self.key("F6")
        self.selected(1, 1)
        self.key("f", "ctrl")
        self.key("Escape")
        self.key("Home", "ctrl")
        self.selected(1, 1)
        self.history(1)
        print("Filtered gutter range, Shift across row/cell modes, Find and restored focus passed")

    def axes(self):
        resize(self, 960, 640)
        x, y, w, h = self.selected(1, 1).bounds()
        left = x+93
        mid = y+h//2

        def cell():
            self.click(left, mid)
            value = self.copy().removeprefix("keep ")
            return tuple(map(int, value.split(":")))

        start, col = cell()
        assert col == 0
        self.scroll(left, mid, 60)
        a, col = cell()
        assert a > start and col == 0, (start, a, col)
        self.scroll(left, y+12, 60)
        b, col = cell()
        assert b > a and col == 0, (a, b, col)
        key = sp.Popen(["wtype", "-M", "shift", "-s", "800", "-m", "shift"], env=self.env)
        try:
            time.sleep(.15)
            self.scroll(left, mid, 140)
            assert key.wait(3) == 0
        finally:
            grid["stop"](key)
        c, col = cell()
        assert c == b and col > 0, (b, c, col)
        sp.run([self.root / "mouse", "horizontal"], input="140\n", env=self.env,
               text=True, timeout=5, check=True)
        time.sleep(.25)
        row, horizontal = cell()
        assert row == b and horizontal > col, (row, b, horizontal, col)
        self.key("Home", "ctrl")
        self.drag(x+105, y+51, x+w-15, y+h-15, hold_ms=760)
        result = self.copy().splitlines()
        count = len(result[0].split("\t"))
        assert len(result) > (h-38-12)//27 and count > (w-48-12)//112 + 1, (len(result), count)
        assert result == ["\t".join(expected(i).split("\t")[:count]) for i in range(len(result))]
        assert result == self.copy().splitlines()
        self.snap("held")
        print("Header wheel, body wheel, Shift-wheel, native horizontal axis and held diagonal drag passed")

    def results(self):
        self.run_all(MIXED, 2)
        self.find("Choose query result · 1 of 4")
        assert self.first_cell() == "41"
        self.key("Page_Up", "alt")
        self.find("4 of 4")
        self.key("F6")
        assert self.copy() == "43"
        self.key("Page_Down", "alt")
        self.find("1 of 4")
        self.key("Page_Down", "alt")
        self.find("1 row affected")
        self.key("Page_Down", "alt")
        self.find("No rows returned", table)
        self.key("F6")
        self.find("No rows returned", table, focused)
        self.key("Return", "ctrl")
        self.history(2)
        self.key("Page_Down", "alt")
        self.selected(1, 1)
        self.key("p", "ctrl", "shift")
        self.find("Command", record["dialog"])
        self.key("Escape")
        self.selected(1, 1)
        for i in (3, 2, 1):
            self.key("Page_Up", "alt")
            self.find(f"{i} of 4")
        self.find("SQL editor", field).focus()
        self.key("Page_Down", "alt")
        self.find("1 row affected")
        assert self.find("SQL editor", field, focused).text() == MIXED
        self.history(2)
        print("Keyboard navigation through affected, empty and retained rows without a second submission passed")

    def exercise(self):
        self.setup(*self.endpoint)
        data = self.data("state")
        data["preferences"] = {"query_row_limit": 10000}
        (self.state / "state.json").write_text(json.dumps(data))
        with self.window():
            self.edges()
            self.units()
            self.axes()
            self.results()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Driver)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
