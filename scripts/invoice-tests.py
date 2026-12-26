#!/usr/bin/env python3
"""Investigate an invoice in isolated database sessions."""
import argparse
import csv
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, wait, Atspi = stream["grid"], stream["wait"], stream["Atspi"]
SCHEMA = """
DROP TABLE customers;
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, email TEXT);
CREATE TABLE invoices (id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id),
  status TEXT, total_cents INTEGER, memo TEXT, details TEXT);
CREATE TABLE invoice_items (id INTEGER PRIMARY KEY, invoice_id INTEGER REFERENCES invoices(id));
CREATE VIEW open_invoices AS SELECT * FROM invoices WHERE status='open';
INSERT INTO customers VALUES (1,'Cedarbrook','billing@example.org'),(2,'Moss & Co','hello@example.org');
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < 450)
INSERT INTO invoices SELECT i, i%2+1, CASE WHEN i%3=0 THEN 'open' ELSE 'paid' END,
  1000+i, CASE WHEN i%3=0 THEN '' WHEN i%3=1 THEN NULL ELSE 'Fictional demo' END,
  '{"tags":["shop","billing"]}' FROM n;
INSERT INTO invoice_items VALUES(1,1),(2,1);
"""
QUERY = """SELECT id, customer_id, status, total_cents, memo, details
FROM invoices
ORDER BY id
LIMIT 100;"""


class Driver(stream["Driver"]):
    endpoint = ()

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return stream["desktop"]["Driver"].snap(self, f"{engine}-invoice-{name}")

    def hit(self, name):
        x, y, w, h = self.find(name, Atspi.Role.PUSH_BUTTON).bounds()
        assert w > 0 and h > 0
        self.click(x + w // 2, y + h // 2)

    def records(self, count=100):
        label = "1 row" if count == 1 else f"{count} rows"
        return self.find(f"{label}, 6 columns", Atspi.Role.TABLE, Atspi.StateType.FOCUSABLE)

    def painted(self, count=100):
        # The virtual grid's dimensions and accessibility tree are independent
        # of its native GPU paint. Check for real glyphs on every full ID row.
        x, y, w, h = self.records(count).bounds()
        rows = min(count, (h - 38 - 12) // 27)
        assert rows > 0 and w >= 150
        rect = f"{x+54},{y+38} 76x{27*rows}"
        ppm = sp.check_output(["grim", "-t", "ppm", "-g", rect, "-"], env=self.env, timeout=5)
        kind, size, maxval, data = ppm.split(b"\n", 3)
        assert kind == b"P6" and size == f"76 {27*rows}".encode() and maxval == b"255"
        assert len(data) == 76 * 27 * 3 * rows
        for row in range(rows):
            pixels = data[76 * 3 * (27 * row + 3):76 * 3 * (27 * row + 24)]
            assert len({pixels[i:i+3] for i in range(0, len(pixels), 3)}) >= 6, (rect, row, "blank grid row")
        return w, h, rows

    def first(self, expected):
        self.records().focus()
        self.key("Home", "ctrl")
        self.find(f"Row 1, column 1 · id: {expected}", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
        assert self.copy() == str(expected)

    def export(self, name, command, rows):
        out = self.root / f"{name}.csv"
        self.command(command)
        self.paste(str(out))
        self.key("Return", "ctrl")
        wait(out.is_file, "Missing " + name)
        with out.open(newline="") as f:
            contents = list(csv.reader(f))
        assert len(contents) == rows + 1, (name, len(contents))
        assert out.stat().st_mode & 0o777 == 0o600
        return contents

    def answer(self):
        self.run_all(QUERY, 1)
        self.records()
        assert self.painted()[2] >= 16
        self.snap("sql")
        self.key("F6")
        self.key("f", "ctrl")
        self.text("open")
        self.find("33 of 100 · Query details")
        self.painted(33)
        self.key("Return", "ctrl")
        self.find("Find in loaded rows", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        self.history(1)
        self.snap("find")
        loaded = self.export("open", "export loaded rows", 33)
        assert [int(r[0]) for r in loaded[1:]] == list(range(3, 100, 3))
        self.command("pin result")
        self.find("100 of 100 rows")
        self.find("Find in snapshot", Atspi.Role.ENTRY).focus()
        for prefix in ("p", "pa", "pai", "paid"):
            self.find("Find in snapshot", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.text(prefix[-1])
            assert self.find("Find in snapshot", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED).text() == prefix
        self.find("67 of 100 rows")
        self.snap("pinned-find")
        self.key("Return")
        self.find("67 rows, 6 columns", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
        self.key("Home", "ctrl")
        assert self.copy() == "1"
        self.key("Escape")
        self.find("33 of 100 · Query details")
        self.history(1)
        self.key("t", "ctrl")
        self.run_all("SELECT 42 AS answer;", 2)
        assert self.first_cell() == "42"
        self.find("Query 1", Atspi.Role.PUSH_BUTTON).press()
        self.find("33 of 100 · Query details")
        self.find("Find in loaded rows", Atspi.Role.ENTRY).focus()
        self.key("Escape")
        self.first(1)
        self.key("Right", "shift")
        self.key("Down", "shift")
        self.find("4 cells selected", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
        assert self.copy() == "1\t2\n2\t1"
        self.key("Return", "ctrl")
        self.history(2)

    def filtered(self):
        self.command("open table")
        self.text("invoices")
        self.key("Return")
        self.first(1)
        self.find("Next table page").press()
        self.find("Page 2 · 100 loaded")
        self.first(101)
        self.find("Previous table page").press()
        self.find("Page 1 · 100 loaded")
        self.first(1)
        self.snap("unfiltered")
        x, y, _, _ = self.records().bounds()
        self.click(x + 310, y + 38 + 27 * 2 + 13, "button3")
        self.snap("menu")
        self.hit("Filter by this value")
        self.find("status = 'open'")
        self.first(3)
        self.snap("filter")
        for suffix, command, rows in (("loaded", "export loaded rows", 100),
                                      ("matching", "export all matching", 150),
                                      ("all", "export entire table", 450)):
            contents = self.export(suffix, command, rows)
            stride = 1 if suffix == "all" else 3
            assert [int(r[0]) for r in contents[1:]] == list(range(stride, rows * stride + 1, stride))
        self.find("Next table page").press()
        self.find("Page 2 · 50 loaded")
        self.records(50).focus()
        self.key("Home", "ctrl")
        assert self.copy() == "303"
        assert all("Next table page" not in n.name for n in self.tree())
        self.find("Previous table page").press()
        self.first(3)
        # The temporary filter adds a row above the grid.
        x, y, _, _ = self.records().bounds()
        self.click(x + 171, y + 51)
        self.find("Related rows", Atspi.Role.DIALOG)
        self.key("Return")
        self.find("1 row, 3 columns").focus()
        self.key("End")
        assert self.copy() == "hello@example.org"
        self.key("Left", "alt")
        self.records()
        assert self.copy() == "2"
        self.history(2)

    def draft(self, row, value):
        self.first(row)
        self.key("Right")
        self.key("Right")
        assert self.copy() == "open"
        self.key("Return")
        self.find("Cell value · status", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        self.text(value)
        self.key("Return", "ctrl")
        self.find("Apply change")
        self.find("Original value · open")
        self.find("Staged value · " + value)
        wait(lambda: self.batches() and self.batches()[-1]["phase"] == "Staged", "Missing staged batch")
        assert self.sql(f"SELECT status FROM invoices WHERE id={row}") == [["open"]]
        self.history(2)

    def review(self):
        self.draft(3, "draft")
        assert self.sql("SELECT COUNT(*) FROM open_invoices") == [["150"]]
        self.find("Original row").press()
        self.find("Copy SQL").press()
        sql = self.run("wl-paste", "-n")
        assert 'UPDATE ' in sql and '"invoices"' in sql and "'draft'" in sql and "'open'" in sql, sql
        for width, height in ((1280, 800), (960, 640), (1440, 940)):
            self.run("swaymsg", "output", "*", "mode", f"{width}x{height}")
            time.sleep(.35)
            self.snap(f"review-{width}")
            w, h, rows = self.painted()
            assert rows >= {960: 15, 1280: 21, 1440: 26}[width], (width, w, h, rows)
            for name in ("Apply change", "Undo staged change", "Autocommit", "Clear table filter"):
                x, y, dx, dy = self.find(name).bounds()
                assert 0 <= x < x + dx <= width and 0 <= y < y + dy <= height, (name, x, y, dx, dy)
            print(f"{width}×{height}: {w}×{h} table, {rows} complete rows beside Review")
        self.run("swaymsg", "output", "*", "mode", "1280x800")
        time.sleep(.3)
        self.find("Jump", Atspi.Role.PUSH_BUTTON).press()
        assert self.copy().split("\t")[:3] == ["3", "2", "draft"]
        self.find("Undo staged change").press()
        wait(lambda: not self.batches(), "Undo failed")
        self.first(3)
        self.key("Right")
        self.key("Right")
        assert self.copy() == "open"
        self.draft(3, "draft")
        self.hit("Apply change")
        wait(lambda: self.sql("SELECT status FROM invoices WHERE id=3") == [["draft"]], "Write missing")
        wait(lambda: not self.batches(), "Apply left staged edits")
        assert self.sql("SELECT COUNT(*) FROM open_invoices") == [["149"]]
        self.first(6)
        self.snap("applied")
        self.hit("Clear table filter")
        wait(lambda: self.layout().get("filter") != "Omitted", "Filter was not cleared")
        self.first(1)
        self.history(2)

    def competing_writer(self):
        self.sql("UPDATE invoices SET status='open' WHERE id=3")
        self.command("refresh table")
        self.first(1)
        x, y, _, _ = self.records().bounds()
        self.click(x + 310, y + 38 + 27 * 2 + 13, "button3")
        self.hit("Filter by this value")
        self.find("status = 'open'")
        self.draft(3, "draft")
        self.sql("UPDATE invoices SET status='sent' WHERE id=3")
        self.hit("Apply change")
        self.find("Recover staged edits", Atspi.Role.DIALOG)
        self.find("Rollback confirmed")
        self.find("DATABASE NOW")
        self.find("sent", Atspi.Role.LABEL)
        self.find("Edit fresh row")
        self.find("Jump to row")
        wait(lambda: self.batches() and self.batches()[0]["phase"] == "RolledBack", "Missing rollback evidence")
        assert self.sql("SELECT status FROM invoices WHERE id=3") == [["sent"]]
        self.snap("conflict")
        self.find("Jump to row").press()
        self.records(1).focus()
        self.key("Home", "ctrl")
        self.key("Right")
        self.key("Right")
        assert self.copy() == "sent"
        self.history(2)

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql(SCHEMA)
        settings = self.data("state")
        settings["preferences"] = {"theme": "dark" if self.pg else "light"}
        (self.state / "state.json").write_text(json.dumps(settings))
        with self.window(close_action="Keep drafts & close"):
            self.answer()
            self.filtered()
            self.review()
            self.competing_writer()
        assert self.batches()[0]["phase"] == "RolledBack"
        assert self.sql("SELECT status FROM invoices WHERE id=3") == [["sent"]]
        print("Invoice investigation passed:", "PostgreSQL" if self.pg else "SQLite")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine in ("sqlite", "both"):
        grid["run"](Driver)
    if args.engine in ("postgres", "both"):
        with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
            Driver.endpoint = db
            grid["run"](Driver)
