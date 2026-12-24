#!/usr/bin/env python3
"""Queue input before the next frame in a private Wayland desktop."""
import argparse
from contextlib import nullcontext
import hashlib
import json
import os
from pathlib import Path
import runpy
import signal
import subprocess as sp

record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
grid, table, wait = record["grid"], record["table"], record["wait"]
desktop = grid["desktop"]
CASES = ("find", "wheel", "scroll", "strip", "paste", "resize", "resizepaste")


class Driver(record["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"burst-{self.case}-{name}")

    def queue(self, x, y):
        """Only pause our own test child. Sway keeps collecting its input."""
        cursor = ("swaymsg", "seat", "seat0", "cursor")
        self.run(*cursor, "set", str(x), str(y))
        if self.case == "strip":
            self.click(x, y)
            self.key("Delete")
            return
        assert self.env["WLR_BACKENDS"] == "headless" and self.env["XDG_RUNTIME_DIR"] == str(self.root)
        assert Path(f"/proc/{self.app.pid}/exe").resolve(strict=True) == desktop["GUI"].resolve(strict=True)
        self.app.send_signal(signal.SIGSTOP)
        try:
            pid, status = os.waitpid(self.app.pid, os.WUNTRACED)
            assert pid == self.app.pid and os.WIFSTOPPED(status)
            if self.case == "find":
                self.run("wtype", "--", "green")
            elif self.case.startswith("resize"):
                self.drag(x - 31, y - 32, x + 39, y - 32)
                self.run(*cursor, "set", str(x), str(y))
            else:
                sp.run([self.root / "mouse", "scroll"], input="60\n", text=True, check=True, env=self.env, timeout=5)
            self.run(*cursor, "press", "button1")
            self.run(*cursor, "release", "button1")
            if self.case.endswith("paste"):
                self.run("wtype", "-M", "ctrl", "-k", "v", "-m", "ctrl")
            else:
                self.run("wtype", "-k", "Delete")
        finally:
            self.app.send_signal(signal.SIGCONT)

    def exercise(self):
        resize = self.case.startswith("resize")
        paste = self.case.endswith("paste")
        self.setup()
        self.sql("""DROP TABLE customers;
            CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT);
            INSERT INTO customers VALUES(1,'red'),(2,'green'),(3,'blue');
            WITH RECURSIVE seq(n) AS (SELECT 4 UNION ALL SELECT n+1 FROM seq WHERE n<100)
            INSERT INTO customers SELECT n, 'item ' || n FROM seq""")
        if resize:
            self.sql("ALTER TABLE customers ADD COLUMN note TEXT DEFAULT 'other column'")
        db = self.root / "test.sqlite"
        before = hashlib.sha256(db.read_bytes()).hexdigest()
        with self.window(close_action="Keep drafts & close"):
            self.editor("SELECT id, name" + (", note" if resize else "") + " FROM customers ORDER BY id")
            self.command("run for editing")
            self.find("Editable snapshot")
            self.key("F6")
            self.key("Home", "ctrl")
            self.key("Right")
            self.selected(1, 2)
            assert self.copy() == "red"
            if self.case == "find":
                self.key("f", "ctrl")
                self.find("Find in loaded rows", record["field"], record["focused"])
            label = "100 rows, 3 columns" if resize else "100 rows, 2 columns"
            x, y, _, h = map(int, self.find(label, table).bounds())
            # Default layout: 38-point header, 27-point rows. The first
            # wheel target ends up over the blank top strip, the second
            # over the first completely painted row after the scroll.
            tx, ty = x + 190, y + 51
            if self.case in ("scroll", "paste"):
                ty += 22
            if resize:
                tx += 112
                self.click(tx, ty)
                self.selected(1, 3)
                assert self.copy() == "other column"
                self.key("Left")
                self.selected(1, 2)
            if self.case == "strip":
                height = (h - 38) % 27
                if not 5 <= height < 25:
                    record["resize"](self, 1280, 800 - height + 14)
                    x, y, _, h = map(int, self.find(label, table).bounds())
                    height = (h - 38) % 27
                assert 5 <= height < 25
                ty = y + h - height // 2
            queued = [tx, ty]
            self.snap("before")
            with self.clipboard_offer(b"new value") if paste else nullcontext():
                self.queue(tx, ty)
                expected = "1 row, 2 columns" if self.case == "find" else label
                # A previous selection must disappear from the accessible
                # grid, too. A queued Delete/Paste must have no edit target.
                wait(lambda: any(n.role == table and n.name == expected for n in self.tree()),
                     "Grid still has a selection after a rejected press")
            self.snap("rejected")
            assert not self.batches() and not any("Apply change" in n.name for n in self.tree())
            if self.case == "strip":
                ty = y + 51
            if self.case == "wheel":
                self.click(tx, ty)
                self.key("Delete")
                self.find("Select a row")
                assert not self.batches()
                ty += 22

            # Prove that the same operation works on a fresh, painted cell.
            self.click(tx, ty)
            self.find("column 2", table, record["focused"])
            row, value = ((2, "green") if self.case == "find" else
                          (1, "red") if self.case == "strip" or resize else (7, "item 7"))
            assert self.copy() == value
            if paste:
                self.paste("new value")
            else:
                self.key("Delete")
            batch, = wait(self.batches, "Missing edit on a freshly presented row")
            change, = json.loads(batch["changes"])
            assert change["Update"]["values"] == [["name", {"Text": "new value"} if paste else "Null"]]
            original = dict(change["Update"]["original"])
            assert original["id"] == {"Text": str(row)} and original["name"] == {"Text": value}
            self.snap("accepted")
        assert self.batches() == [batch]
        assert hashlib.sha256(db.read_bytes()).hexdigest() == before
        print(json.dumps(dict(case=self.case, queued=queued, confirmed=[tx, ty], update=change, unchanged=before)), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=CASES)
    args = parser.parse_args()
    if not __debug__:
        parser.error("The native tests require Python assertions")
    for case in [args.case] if args.case else CASES:
        Driver.case = case
        grid["run"](Driver)
