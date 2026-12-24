#!/usr/bin/env python3
"""Real desktop edits against a private SQLite file and disposable PostgreSQL."""
import argparse
import json
import os
from pathlib import Path
import runpy
import tempfile
import time

fixtures = runpy.run_path(str(Path(__file__).with_name("connection-tests.py")))
desktop = fixtures["desktop"]
BASE, CTL = desktop["BASE"], desktop["CTL"]
wait, stop = desktop["wait"], desktop["stop"]


class Driver(fixtures["Driver"]):
    def setup(self, endpoint=None, password=None):
        self.state.mkdir(mode=0o700)
        self.pg = endpoint is not None
        profile = {"name": "Workshop", "id": "workshop-test", "group": "Local",
                   "color": "blue", "read_only": False, "ssl_mode": "disable"}
        if self.pg:
            host, port = endpoint.split(":")
            profile.update(engine="Postgres", host=host, port=int(port), database="workbench",
                           username="postgres")
            self.env["ROWBOAT_PASSWORD"] = password
        else:
            profile.update(engine="Sqlite", host="", port=0, database="", username="",
                           file={"path": str(self.root / "test.sqlite")})
            self.run(CTL, "--database-file", profile["file"]["path"], "--create", "ping")
        (self.state / "state.json").write_text(json.dumps({"connections": [profile]}))
        self.sql("""CREATE TABLE customers(id INTEGER PRIMARY KEY, name TEXT NOT NULL,
                  region TEXT NOT NULL, active BOOLEAN DEFAULT TRUE, code TEXT GENERATED ALWAYS AS
                  (region || '-' || name) STORED);
                  INSERT INTO customers(id,name,region) VALUES
                  (1,'North Star','West'),(2,'Saffron Press','North'),(3,'Cobalt Studio','East');""")

    def sql(self, text):
        return json.loads(self.run(CTL, "--connection", "Workshop", "query", "--sql", text,
                                   "--format", "json-envelope"))["results"][-1]["rows"]

    def snap(self, name):
        return super().snap(("pg-" if self.pg else "sqlite-") + name)

    def name(self):
        return self.sql("SELECT name FROM customers WHERE id=1")[0][0]

    def batches(self):
        return [batch for ws in self.data().get("workspaces", []) for batch in ws.get("staged", [])]

    def table(self):
        self.command("open table")
        self.text("customers")
        self.key("Return")
        time.sleep(.35)
        self.key("Home", "ctrl")
        self.snap("table-page")

    def stage(self, name, phase):
        self.key("Right")
        self.key("Return")
        self.snap("cell-form")
        self.key("a", "ctrl")
        self.text(name)
        self.snap("cell-input")
        self.key("Return", "ctrl")
        self.snap("staged")
        wait(lambda: self.batches(), "Missing durable staged batch")
        batch, = self.batches()
        assert batch["phase"] == phase, batch
        change, = json.loads(batch["changes"])
        assert change["Update"]["values"] == [["name", {"Text": name}]], change
        assert (self.state / "session.json").stat().st_mode & 0o777 == 0o600

    def review(self, scope):
        self.command("review changes")
        self.snap(f"{scope}-review")
        self.click(1026, 735)
        time.sleep(.35)
        self.snap(f"{scope}-after-apply")

    def exercise(self):
        path = self.root / "customer-list.sql"
        path.write_text("SELECT id, name AS customer, region, active, code FROM customers ORDER BY id;")
        self.start("--connection", "Workshop", "--query", path)
        self.history(1)
        self.command("run for editing")
        self.history(2)
        self.snap("editable")
        self.key("F6")
        self.stage("North Star Co", "Stale")
        assert self.name() == "North Star"
        self.review("query")
        wait(lambda: self.name() == "North Star Co", "Query edit failed")
        wait(lambda: not self.batches(), "Successful Apply left a recovery marker")
        assert len(self.data("state")["history"]) == 2, "Apply replayed SQL"
        self.table()
        self.stage("Juniper House", "Staged")
        assert self.name() == "North Star Co"
        self.sql("UPDATE customers SET region='East' WHERE id=1")
        self.review("table")
        wait(lambda: self.batches() and self.batches()[0]["phase"] == "RolledBack",
             "Concurrent change was not reported as a rollback")
        assert self.name() == "North Star Co"
        self.snap("conflict")
        self.click(797, 735)  # Recheck after the automatic comparison
        time.sleep(.3)
        self.snap("comparison")
        self.click(1014, 736)
        time.sleep(.3)
        self.snap("fresh-edit")
        self.key("a", "ctrl")
        self.key("c", "ctrl")
        assert self.run("wl-paste", "-n") == "1", "Fresh editor failed to load the current row"
        self.key("Escape")
        self.confirm_quit("conflict-guard")
        assert len(self.batches()) == 1
        assert "Juniper House" not in (self.state / "state.json").read_text()
        self.start("--connection", "Workshop")
        self.command("recover staged edits")
        self.snap("recovery")
        self.key("Escape")
        # Lookup keys from the temporary conflict filter never persist; this
        # must require an explicit action to load the full table again.
        self.click(578, 517)
        time.sleep(.25)
        self.click(728, 528)
        time.sleep(.35)
        self.snap("reset")
        self.key("Home","ctrl")
        self.key("Right")
        self.paste("name\tregion\r\nArbor House\tWest\r\nFjord Print\tSouth\r\n")
        self.snap("paste")
        assert len(self.batches()) == 1, "Preview staged changes prematurely"
        self.click(984, 735)
        self.snap("pasted")
        wait(lambda: len(self.batches()) == 2, "Paste did not stage the range")
        changes = json.loads(self.batches()[-1]["changes"])
        assert len(changes) == 2 and changes[0]["Update"]["values"] == [
            ["name", {"Text": "Arbor House"}], ["region", {"Text": "West"}]], changes
        self.key("Right")
        self.key("Down","shift")
        self.key("Return")
        self.key("a","ctrl")
        self.key("c","ctrl")
        assert self.run("wl-paste", "-n") == "South", "Enter must edit the focused cell only"
        self.key("Escape")
        self.key("c","ctrl")
        assert self.run("wl-paste", "-n") == "South", "Enter kept the old anchor"
        self.key("Up", "shift")
        self.key("Return", "shift")
        self.key("a", "ctrl")
        self.key("c", "ctrl")
        assert self.run("wl-paste", "-n") == "West", "Shift+Enter must use the first displayed value"
        self.key("Escape")
        self.key("c", "ctrl")
        assert self.run("wl-paste", "-n") == "West\nSouth", "Cancelling a range edit lost its selection"
        self.command("fill selection")
        self.key("a","ctrl")
        self.text("Southwest")
        self.key("Return","ctrl")
        self.key("c","ctrl")
        assert self.run("wl-paste", "-n") == "Southwest\nSouthwest"
        self.snap("filled")
        wait(lambda: self.batches()[-1]["changes"].count("Southwest") == 2, "Fill was not checkpointed")
        assert self.name() == "North Star Co", "Staging modified the database"
        self.confirm_quit("guard")
        assert len(self.batches()) == 2, "Closing lost the saved batch"
        self.start("--connection", "Workshop")
        self.command("recover staged edits")
        self.snap("detached")
        self.click(1032, 257)
        self.snap("detached-detail")
        self.click(1006, 735)
        time.sleep(.4)
        self.snap("validated")
        assert self.name() == "North Star Co", "Revalidation submitted the saved batch"
        self.click(1016, 735)
        wait(lambda: self.name() == "Arbor House", "Could not apply the revalidated batch")
        assert self.sql("SELECT name,region FROM customers WHERE id<=2 ORDER BY id") == [
            ["Arbor House","Southwest"], ["Fjord Print","Southwest"]]
        self.confirm_quit("remaining-draft")
        assert len(self.batches()) == 1 and len(self.data("state")["history"]) == 2
        print(f"{'PostgreSQL' if self.pg else 'SQLite'}: capture, review, commit, conflict, paste, fill and recovery passed")


def run(*args):
    with tempfile.TemporaryDirectory(prefix="rb-edit-") as folder:
        root = Path(folder)
        with desktop["session"](root) as env:
            driver = Driver(root, env)
            try:
                driver.setup(*args)
                driver.exercise()
            except Exception:
                if driver.app and driver.app.poll() is None:
                    driver.snap("edit-failure")
                if driver.log.exists():
                    print(driver.log.read_text()[-2500:])
                raise
            finally:
                if driver.app:
                    stop(driver.app)


if __name__ == "__main__":
    os.chdir(BASE)
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine in ("sqlite", "both"):
        run()
    if args.engine in ("postgres", "both"):
        with fixtures["postgres"]() as db:
            run(*db)
