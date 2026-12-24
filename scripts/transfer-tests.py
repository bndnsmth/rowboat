#!/usr/bin/env python3
"""Wayland file workflows, always on a disposable database and private state."""
import argparse
import csv
import json
from pathlib import Path
import runpy
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]


class Driver(grid["GridDriver"]):
    endpoint = ()
    phase = "all"

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return desktop["Driver"].snap(self, f"{engine}-transfer-{name}")

    def open(self, command, path):
        self.command(command)
        self.paste(str(path))

    def submit(self, apply=False):
        self.key("Return", *(("ctrl", "shift") if apply else ("ctrl",)))
        time.sleep(.25)

    def exported(self, name, command, suffix=".csv"):
        path = self.root / (name + suffix)
        self.open(command, path)
        self.snap(name)
        self.submit()
        wait(path.is_file, f"Missing {name}")
        assert path.stat().st_mode & 0o777 == 0o600
        with path.open(newline="") as f:
            return list(csv.reader(f))

    def rows(self):
        query = self.root / "orders.sql"
        query.write_text("SELECT id, name FROM customers ORDER BY id;")
        self.start("--connection", "Workshop", "--query", query)
        self.history(1)
        self.command("database tools")
        self.snap("tools")
        self.key("Escape")
        self.sql("UPDATE customers SET name='Changed' WHERE id=1")
        assert self.exported("original", "export loaded rows")[1] == ["1", "North Star"]
        assert self.exported("rerun", "rerun select")[1] == ["1", "Changed"]
        self.history(1)  # Streaming doesn't replace the retained result.
        self.key("F6")
        self.key("Right")
        self.key("Down", "shift")
        assert self.exported("selection", "export selection") == [["name"], ["North Star"], ["Saffron Press"]]
        self.table()
        self.key("Right")
        self.key("Right")
        self.command("filter by this value")
        time.sleep(.25)
        selected = self.exported("matching", "export all matching")
        assert len(selected) == 2 and selected[1][:3] == ["1", "Changed", "West"], selected
        entire = self.exported("entire", "export entire table")
        assert len(entire) == 4 and {r[0] for r in entire[1:]} == {"1", "2", "3"}
        self.command("clear table filter")
        self.open("export loaded rows", self.root / "original.csv")
        self.submit()
        self.snap("exists")
        assert "North Star" in (self.root / "original.csv").read_text()
        self.key("Escape")
        source = self.root / "incoming.csv"
        source.write_text("id,name,region\n4,April,Pacific\n5,四月,Atlantic\n")
        self.open("import rows", source)
        self.submit()
        self.snap("review")
        assert self.sql("SELECT COUNT(*) FROM customers") == [["3"]]
        source.write_text("id,name,region\n4,May,Pacific\n5,五月,Atlantic\n")
        self.submit(True)
        self.snap("changed")
        assert self.sql("SELECT COUNT(*) FROM customers") == [["3"]]
        self.submit()
        self.snap("fresh")
        self.submit(True)
        wait(lambda: self.sql("SELECT name FROM customers WHERE id=5") == [["五月"]], "Reviewed import failed")
        self.snap("imported")
        self.diagnostics()
        self.quit()
        saved = (self.state / "session.json").read_text()
        assert "incoming.csv" not in saved and "Atlantic" not in saved

    def diagnostics(self):
        self.command("jobs and diagnostics")
        self.snap("diagnostics" if self.phase == "rows" else "jobs")
        self.click(952, 735)
        diag = self.run("wl-paste", "-n")
        version = runpy.run_path(str(Path(__file__).with_name("package-source.py")))["release_version"]()
        assert diag.startswith(f"Rowboat {version} · ") and "Session" in diag, diag
        assert all(v not in diag for v in ("Workshop", "customers", "Atlantic", "Changed", "SELECT", str(self.root)))
        assert len(diag.splitlines()) <= 15
        self.key("Escape")

    def backup(self):
        snapshot = self.root / ("workshop.sql" if self.pg else "workshop.sqlite")
        self.start("--connection", "Workshop")
        self.table()
        self.open("backup database", snapshot)
        if self.pg:
            self.snap("podman")
            self.click(382, 146)
        self.snap("backup")
        self.submit()
        wait(snapshot.is_file, "No backup", 20)
        assert snapshot.stat().st_mode & 0o777 == 0o600
        if self.pg:
            assert "CREATE TABLE public.customers" in snapshot.read_text()
        else:
            with snapshot.open("rb") as f:
                assert f.read(16) == b"SQLite format 3\0"
        target = "workbench" if self.pg else str(self.root / "test.sqlite")
        self.sql("DROP TABLE customers")
        self.open("restore database", snapshot)
        if self.pg:
            self.click(382, 146)
        self.submit()
        self.snap("restore")
        self.paste("wrong-target")
        self.submit(True)
        self.snap("wrong")
        assert not self.sql("SELECT 1 FROM " + ("pg_catalog.pg_tables WHERE tablename" if self.pg else "sqlite_schema WHERE name") +
                            "='customers'")
        self.key("a", "ctrl")
        self.paste(target)
        self.snap("confirm")
        self.submit(True)
        time.sleep(.7)
        self.snap("restored")
        assert self.sql("SELECT count(*) FROM customers") == [["5" if self.phase == "all" else "3"]]
        wait(lambda: not self.data()["workspaces"][0]["view"].get("tables"), "Old result survived restore")
        self.diagnostics()
        self.quit()

    def exercise(self):
        self.setup(*self.endpoint)
        if self.phase in ("rows", "all"):
            self.rows()
        if self.phase in ("backup", "all"):
            self.backup()
        assert "workshop.sql" not in json.dumps(self.data()).lower()
        print(f"{'PostgreSQL' if self.pg else 'SQLite'} native file operations passed: {self.phase}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    parser.add_argument("--phase", choices=("rows", "backup", "all"), default="all")
    args = parser.parse_args()
    Driver.phase = args.phase
    if args.engine != "postgres":
        grid["run"](Driver)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
            Driver.endpoint = db
            grid["run"](Driver)
