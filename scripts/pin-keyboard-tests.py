#!/usr/bin/env python3
"""Native keyboard, narrow layouts and exact clipboard through a changing wide result."""
import argparse
import json
from pathlib import Path
import runpy


record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
grid, resize, Atspi = record["grid"], record["resize"], record["Atspi"]
dialog, button, field = record["dialog"], record["button"], record["field"]
selected, focused = Atspi.StateType.SELECTED, Atspi.StateType.FOCUSED
RAW = '{"name":"Studio","balance":9007199254740993.00000000001,"label":"' + "雪" * 10000 + '"}'
ORIGINAL = 'last retained row · 雪 · 9007199254740993.00000000001\t"quoted"\nnext line  '
REPLACEMENT = "after · 雪 · 9007199254740994.00000000001  "
SQL = "SELECT id, memo, note, " + ", ".join(f"id+{n} AS metric_{n}" for n in range(3, 74)) + " FROM ledger ORDER BY id"


class Driver(record["Driver"]):
    def snap(self, name):
        return super().snap("keys-" + name)

    def dump(self):
        self.snap("diagnostic")
        super().dump()

    def reveal_field(self, name):
        _, y, _, height = self.find("Close inspector", button).bounds()
        top = y + height + 10
        bottom = self.find("Live", button).bounds()[1] - 80
        for _ in range(12):
            x, y, w, h = self.find(name, button).bounds()
            if top <= y and y + h <= bottom:
                return
            self.scroll(325, top + 20, 38 if y + h > bottom else -38)
        raise AssertionError((name, top, bottom, x, y, w, h))

    def data_set(self):
        self.setup(*self.endpoint)
        data = self.data("state")
        data["preferences"] = {"theme": "tokyo-night" if self.pg else "flexoki-light"}
        (self.state / "state.json").write_text(json.dumps(data))
        self.sql(f"""CREATE TABLE ledger(id INTEGER PRIMARY KEY, memo TEXT, note TEXT);
            WITH RECURSIVE seq(n) AS (VALUES(101) UNION ALL SELECT n+1 FROM seq WHERE n<160)
            INSERT INTO ledger SELECT n, CASE WHEN n=102 THEN NULL ELSE 'invoice '||n END,
                'amount '||n FROM seq;
            UPDATE ledger SET memo='{RAW}' WHERE id=101;
            UPDATE ledger SET note='{ORIGINAL}' WHERE id=160;""")

    def live(self):
        self.run_all(SQL, 1)
        self.key("F6")
        self.selected(1, 1)
        self.key("Right")
        self.key("Return")
        self.find("memo", dialog)
        self.key("Escape")
        self.selected(1, 2)
        self.key("Down")
        self.selected(2, 2)
        self.key("End")
        self.command("inspect record")
        for width, height in [(1280, 800), (960, 640)]:
            resize(self, width, height)
            rect = self.selected(2, 74).bounds()
            assert rect[3] >= 38 + 3 * 27 + 12
            self.find("#73  metric_73")
            assert self.copy() == "175"
            self.snap(f"wide-{width}")
        self.find("Search fields and values", field).focus()
        self.key("F6")
        self.selected(2, 74)
        self.key("Escape")
        self.selected(2, 74)
        assert not any("Close inspector" in n.name for n in self.tree())
        self.key("f", "ctrl")
        self.find("Find in loaded rows", field, focused)
        self.text("invoice 12")
        self.find("10 of 60")
        self.key("F6")
        self.selected(1, 1)
        assert self.copy() == "120"
        self.key("space", "shift")
        self.key("Page_Down", "shift")
        cells = self.copy().splitlines()
        assert 2 <= len(cells) <= 10 and all(len(row.split("\t")) == 74 for row in cells)
        assert [int(row.split("\t")[0]) for row in cells] == list(range(120, 120 + len(cells)))
        self.key("f", "ctrl")
        self.key("Escape")
        self.key("Home", "ctrl")
        self.key("Right")
        self.selected(1, 2)
        self.history(1)

    def pin(self):
        self.command("pin result")
        self.find("Pinned results", dialog)
        resize(self, 640, 900)
        self.selected(1, 1)
        self.key("Right")
        assert self.copy() == RAW
        self.key("Down")
        assert self.copy() == "NULL"
        self.key("Up")
        self.hit("Inspect pinned record")
        self.selected(1, 2)
        self.find("Pinned row 1")
        self.reveal_field("Expand $")
        self.hit("Expand $")
        self.reveal_field("Copy JSON value · balance")
        self.copied("Copy JSON value · balance", "9007199254740993.00000000001")
        self.snap("long-json")
        self.find("Search fields and values", field).focus()
        self.key("Escape")
        self.selected(1, 2)
        self.key("Page_Down")
        self.selected(21, 2)
        self.key("Page_Down")
        self.selected(41, 2)
        self.key("Page_Down")
        self.selected(60, 2)
        self.key("Right")
        assert self.copy() == ORIGINAL
        self.hit("Rename")
        self.key("a", "ctrl")
        self.paste("Before · １２月　月次レポート　売上記録　改訂前")
        self.key("Return")
        self.find("Pin 1 · Before", button, selected)
        self.copied("Copy pinned selection", ORIGINAL)
        self.find("Find in snapshot", field).focus()
        self.paste("last retained")
        self.key("Return")
        self.selected(1, 1)
        assert self.copy() == "160"
        self.snap("narrow")
        self.key("Escape")
        self.selected(1, 2)
        self.history(1)

    def compare(self):
        self.sql(f"UPDATE ledger SET note=CASE WHEN id=160 THEN '{REPLACEMENT}' ELSE 'revised '||id END")
        resize(self, 960, 640)
        self.run_all(SQL, 2)
        self.command("pin result")
        self.find("Pinned results", dialog)
        self.hit("Compare snapshots")
        self.find("Compare snapshots", dialog)
        self.find("1 key  ·  74 columns")
        self.snap("mapping")
        self.key("Return", "ctrl")
        self.find("Result comparison", dialog)
        self.find("60 changed")
        self.key("End")
        self.key("Right")
        self.key("Right")
        self.find("Change 60 of 60", state=selected)
        assert self.copy() == ORIGINAL
        self.copied("Copy after", REPLACEMENT)
        self.snap("before-after")
        for width, height in [(960, 640), (640, 480), (1280, 800)]:
            resize(self, width, height)
            for _ in range(12):
                self.key("Right")
            self.find("Field 15 · metric_14", button, selected)
            self.key("Page_Up")
            self.find("Change 40 of 60", state=selected)
            assert self.copy() == "154"
            self.key("Page_Down")
            x, y, w, h = self.find("60 changed").bounds()
            assert x >= 0 and 110 <= y and y+h < height-150, ("hidden totals", width, x, y, w, h)
            for text in ("Field 15 · metric_14", "Change 60 of 60"):
                node = self.find(text, state=selected)
                x, y, w, h = node.bounds()
                assert x >= 0 and w > 0 and x+w <= width and y >= 80 and h > 20 and y+h <= height-70, (text, node.bounds())
            self.snap(f"compare-{width}")
            for _ in range(12):
                self.key("Left")
            assert self.copy() == ORIGINAL
        self.key("Escape")
        self.history(2)
        self.find("SQL editor", field)

    def exercise(self):
        self.data_set()
        with self.window():
            self.live()
            self.pin()
            self.compare()
        for filename in ("session.json", "state.json"):
            text = (self.state / filename).read_text()
            assert "last retained row" not in text and "改訂前" not in text and "9007199254740993" not in text
        print("F6, Escape, 74 columns, filtered rows, pinned JSON/NULL, exact raw Copy and both comparison scroll areas passed")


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
