#!/usr/bin/env python3
"""Exercise the projected grid using a private Sway display and SQLite file."""
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import tempfile
import time

edit = runpy.run_path(str(Path(__file__).with_name("edit-tests.py")))
desktop = edit["desktop"]
BASE, wait, stop = edit["BASE"], edit["wait"], edit["stop"]


class GridDriver(edit["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "grid-" + name)

    def drag(self, x1, y1, x2, y2, hold_ms=0):
        rect = json.loads(self.run("swaymsg", "-rt", "get_outputs"))[0]["rect"]
        sp.run([self.root / "mouse", "drag"],
               input=f"{x1} {y1} {x2} {y2} {hold_ms} {rect['width']} {rect['height']}\n",
               check=True, text=True, env=self.env, timeout=5)
        time.sleep(.2)

    def copy(self):
        self.key("c", "ctrl")
        return self.run("wl-paste", "-n")

    def layout(self):
        return self.data()["workspaces"][0]["view"]["tables"][0]

    def modified_click(self, modifier, x, y):
        key = sp.Popen(["wtype", "-M", modifier, "-s", "650", "-m", modifier], env=self.env)
        try:
            time.sleep(.15)
            self.click(x, y)
            assert key.wait(3) == 0
        finally:
            stop(key)

    def inspect(self):
        raw = self.sql("SELECT details FROM customers WHERE id=1")[0][0]
        self.key("Home", "ctrl")
        for _ in range(5):
            self.key("Right")
        self.command("inspect record")
        wait(lambda: (self.layout().get("inspector") or {}).get("open"), "Inspector did not open")
        self.snap("inspect")
        self.click(900, 280)  # expand root and then account
        self.click(920, 314)
        self.snap("expanded")
        self.click(1044, 148)
        self.text("1.2300")
        self.snap("tree")
        self.click(1195, 382)
        assert self.run("wl-paste", "-n") == "1.23000000000000000000000001"
        self.click(1242, 382)
        assert self.run("wl-paste", "-n") == "/5/account/a~1~0/1"
        self.click(1060, 246)
        self.snap("raw")
        self.key("a", "ctrl")
        self.text("must stay read only")
        self.key("a", "ctrl")
        assert self.copy() == raw
        self.click(319, 735)
        self.snap("pretty")
        self.click(1024, 735)
        assert self.run("wl-paste", "-n") == raw
        self.key("Escape")
        self.key("Right")
        self.command("inspect cell")
        self.snap("hex")
        self.click(1024, 735)
        assert self.run("wl-paste", "-n") == "0x0001ff524f57"
        self.key("Escape")
        self.click(1246, 151)
        self.click(1177, 115)
        wait(lambda: self.layout()["inspector"].get("bottom"), "Inspector did not dock below")
        self.snap("below")
        self.command("inspect record")
        self.key("Home", "ctrl")
        self.key("Left", "ctrl")
        assert "1.2300" not in json.dumps(self.data())

    def ordering(self):
        self.click(596, 108)
        wait(lambda: len(self.layout()["order"]) == 1, "Header did not sort")
        self.modified_click("shift", 340, 108)
        wait(lambda: len(self.layout()["order"]) == 2, "Shift did not add a sort column")
        self.snap("ordered")
        self.key("Home", "ctrl")
        assert self.copy() == "3"
        self.modified_click("ctrl", 340, 108)
        wait(lambda: not self.layout().get("order"), "Ctrl-click did not reset sort")
        self.key("Home", "ctrl")
        assert self.copy() == "1"

    def exercise(self):
        self.setup()
        self.sql(r"""
          ALTER TABLE customers ADD COLUMN details TEXT;
          ALTER TABLE customers ADD COLUMN attachment BLOB;
          ALTER TABLE customers ADD COLUMN notes TEXT;
          UPDATE customers SET
            details='{"account":{"currency":"EUR","a/~":["\u96ea",1.23000000000000000000000001]},"state":"active"}',
            attachment=x'0001ff524f57', notes='First contact';
          WITH RECURSIVE seq(n) AS (SELECT 4 UNION ALL SELECT n+1 FROM seq WHERE n<92)
          INSERT INTO customers(id,name,region,details,notes)
          SELECT n, 'Studio ' || n, 'West', '{"state":"pending"}', 'Account ' || n FROM seq;
        """)
        self.start("--connection", "Workshop")
        self.table()
        assert self.copy() == "1"
        self.drag(335, 143, 335, 747, hold_ms=920)
        ids = self.copy().splitlines()
        assert len(ids) > 24 and ids == [str(i + 1) for i in range(len(ids))], ids
        assert self.copy().splitlines() == ids, "Selection moved after release"
        print(f"Held drag selected {len(ids)} rows")
        self.key("Home", "ctrl")
        self.drag(426, 143, 576, 170)
        selected = self.copy()
        assert selected == "North Star\tWest\nSaffron Press\tNorth", repr(selected)
        self.click(438, 143, "button3")
        self.snap("menu")
        self.key("Down")
        self.key("Return")
        assert self.run("wl-paste", "-n") == "name\tregion\nNorth Star\tWest\nSaffron Press\tNorth"
        self.click(565, 197)
        self.command("filter by this value")
        time.sleep(.4)
        self.snap("only")
        self.key("Home", "ctrl")
        assert self.copy() == "3"
        wait(lambda: self.layout().get("filter") == "Omitted", "Temporary filter was not marked as omitted")
        assert "East" not in json.dumps(self.data())
        self.command("edit table filters")
        self.snap("filters")
        self.click(390, 146)
        self.text("Eastern studios")
        self.click(946, 146)
        self.snap("saved")
        wait(lambda: self.data("state").get("saved_filters"), "Failed to save the condition")
        item, = self.data("state")["saved_filters"]
        assert item["name"] == "Eastern studios" and "East" in json.dumps(item["expression"])
        self.key("Return", "ctrl")
        wait(lambda: self.layout().get("filter") == {"Saved": item["id"]}, "Missing filter reference")
        self.snap("active")
        self.quit()
        self.start("--connection", "Workshop")
        self.key("Home", "ctrl")
        assert self.copy() == "3", "Saved filter failed after reconnect"
        self.command("clear table filter")
        time.sleep(.3)
        self.key("Home", "ctrl")
        assert self.copy() == "1"
        self.inspect()
        self.ordering()
        self.drag(405, 109, 453, 109)
        self.click(343, 109, "button3")
        self.snap("header")
        for _ in range(2):
            self.key("Down")
        self.key("Return")
        wait(lambda: self.layout().get("freeze"), "Primary key was not frozen")
        assert self.layout()["widths"][0] > 145
        self.key("End", "ctrl")
        self.snap("frozen")
        assert self.copy() == "Account 92"
        self.click(335, 690)
        assert int(self.copy()) > 80, "The frozen column did not receive the click"
        self.drag(1274, 704, 1274, 130)
        self.snap("scrolled")
        self.click(331, 143)
        assert self.copy() == "1"
        self.quit()
        print("Native grid: rectangle, menus, filters, inspector, exact JSON and binary, multi-sort, resize, frozen keys and scroll passed")


def run(cls=GridDriver, *, x11=False):
    os.chdir(BASE)
    with tempfile.TemporaryDirectory(prefix="rb-grid-") as folder:
        root = Path(folder)
        with desktop["session"](root, x11=x11) as env:
            driver = cls(root, env)
            try:
                driver.exercise()
            except Exception:
                if driver.app and driver.app.poll() is None:
                    driver.snap("failure")
                if driver.log.exists():
                    print(driver.log.read_text()[-2500:])
                raise
            finally:
                if driver.app:
                    stop(driver.app)


if __name__ == "__main__":
    run()
