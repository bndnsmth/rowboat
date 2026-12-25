#!/usr/bin/env python3
"""Exercise Try Rowboat with a fresh private store, then close and reopen it."""
import fcntl
import json
from pathlib import Path
import runpy
import subprocess as sp

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
resize = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
button, field, dialog = close["button"], close["field"], close["dialog"]


class Driver(close["Driver"]):
    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, "sample-" + name)

    def locked(self):
        self.state.mkdir(mode=0o700)
        with (self.state / "session.lock").open("wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.open()
            self.find("Profile storage is read-only or unavailable.")
            self.without("Try Rowboat")
            self.request()
            self.finish("Close without saving")

    def rejected_save(self):
        fixture = self.root / "hold-state.so"
        sp.run(["cc", "-shared", "-fPIC", Path(__file__).with_name("hold-state.c"), "-o", fixture], check=True)
        reject = self.state / "reject"
        reject.touch()
        self.env["LD_PRELOAD"] = str(fixture)
        try:
            self.open()
        finally:
            del self.env["LD_PRELOAD"]
        self.find("Try Rowboat", button).press()
        self.find("Failed to durably publish")
        assert not list(self.state.glob("*.sqlite*"))
        assert not self.data("state").get("connections") and not self.data("state").get("snippets")
        reject.unlink()
        self.key("Escape")

    def exercise(self):
        self.pg = False
        with self.registry():
            self.locked()
            self.rejected_save()
            self.find("No saved connections")
            self.find("Try Rowboat", button)
            self.snap("welcome")
            resize(self, 760, 540)
            x, y, w, h = self.find("Try Rowboat", button).bounds()
            assert 0 <= x < x+w <= 760 and 0 <= y < y+h <= 540 and h >= 60
            self.snap("compact")
            assert not list(self.state.glob("*.sqlite")) and not self.data("state").get("connections")
            self.click(x+w//2, y+h//2)
            self.find("30 rows, 6 columns", Atspi.Role.TABLE, timeout=6)
            entry = self.entry(1)
            state = self.data("state")
            profile, = state["connections"]
            assert profile["engine"] == "Sqlite" and profile["name"] == "Sample shop"
            path = Path(profile["file"]["path"])
            assert path.parent == self.state and path.stat().st_mode & 0o777 == 0o600
            names = ["Recent orders", "Best sellers", "Sales by region"]
            assert [q["name"] for q in state["snippets"]] == names
            assert entry["row_count"] == 30 and entry["sql"] == state["snippets"][0]["sql"]
            assert entry["connection_id"] == profile["id"]
            self.find("Recent orders", button, Atspi.StateType.SELECTED)
            assert self.find("SQL editor", field).text() == entry["sql"]
            resize(self, 1280, 800)
            for name in ("orders", "products", "order_items", "customers"):
                self.find(name)
            self.snap("orders")
            doc = json.loads(self.run(grid["desktop"]["CTL"], "--connection", profile["id"], "--read-only",
                                      "query", "--sql", entry["sql"], "--format", "json-envelope", "--timeout", "5s"))
            result, = doc["results"]
            assert doc["ok"] and result["complete"] and not result["truncated"]
            assert result["rows"][0][:5] == ["4019", "Saffron Press", "Midwest", "2026-12-21", "open"]
            assert sum(row[1] == "Saffron Press" for row in result["rows"]) == 4
            for n, count in enumerate((8, 4), 1):
                self.find(names[n], button).press()
                self.find(names[n], button, Atspi.StateType.SELECTED)
                assert self.find("SQL editor", field).text() == state["snippets"][n]["sql"]
                self.key("Return", "ctrl", "shift")
                assert self.entry(n+1)["row_count"] == count
            self.quit()

            self.open()
            self.find("SQL editor", field)
            self.find("Connections · Manage connections", button).press()
            self.find("Sample shop", button)
            self.without("Try Rowboat")
            self.find("Find a connection", field).focus()
            self.text("nomatches")
            self.find("No matches")
            self.without("Try Rowboat")
            self.snap("filtered")
            assert len(self.data("state")["history"]) == 3
            self.key("a", "ctrl")
            self.key("BackSpace")
            self.find("Sample shop", button)
            self.key("Escape")
            self.find("1 open workspace", button).press()
            self.find("Close workspace", button).press()
            self.find("Connections", dialog)
            self.without("Try Rowboat")
            self.find("Sample shop", button).press()
            self.find("Remove…", button).press()
            self.find("Remove saved connection", button).press()
            self.find("Try Rowboat", button)
            removed = self.data("state")
            assert not removed["connections"] and path.is_file()
            assert removed["snippets"] == state["snippets"]
            self.quit()
        print("Locked and rejected storage, empty welcome, three queries, private file, restart, search and removal passed")


if __name__ == "__main__":
    grid["run"](Driver)
