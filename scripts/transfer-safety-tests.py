#!/usr/bin/env python3
"""Check same-file workspaces and interrupt real native clients in disposable sessions."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

transfer = runpy.run_path(str(Path(__file__).with_name("transfer-tests.py")))
grid, wait = transfer["grid"], transfer["wait"]
ctl, stop = grid["edit"]["CTL"], grid["stop"]


class Alias(transfer["Driver"]):
    def submit_restore(self, snapshot, label, *, change=False):
        self.open("restore database", snapshot)
        self.submit()
        self.paste(str(self.root / "test.sqlite"))
        if change:
            # Replacing even a valid SQLite image invalidates the review.
            copy = self.root / "replacement.sqlite"
            copy.write_bytes(snapshot.read_bytes())
            copy.replace(snapshot)
        self.submit(True)
        self.snap(label)
        if label != "finished":
            assert self.name() == "Live version"
            self.key("Escape")

    def exercise(self):
        self.setup()
        state = self.data("state")
        target = self.root / "test.sqlite"
        alias = self.root / "alias.sqlite"
        alias.symlink_to(target)
        other = {**state["connections"][0], "id": "same-file", "name": "Companion", "file": {"path": str(alias)}}
        state["connections"].append(other)
        (self.state / "state.json").write_text(json.dumps(state))
        snapshot = self.root / "safety.sqlite"
        self.run(ctl, "--connection", "Workshop", "backup", snapshot)
        self.sql("UPDATE customers SET name='Live version' WHERE id=1")
        self.start("--connection", "Workshop")
        self.table()
        self.key("p", "ctrl")
        self.text("Companion")
        self.key("Return")
        self.key("Return")
        wait(lambda: self.data("state").get("last_connection_id") == "same-file", "Alias did not open")
        self.table()
        self.snap("alias")
        self.click(1238, 782)  # BEGIN in Companion
        time.sleep(.4)
        self.click(185, 24)
        self.submit_restore(snapshot, "transaction")
        self.click(310, 24)
        self.click(1238, 782)  # ROLLBACK in Companion
        time.sleep(.4)
        self.key("Home", "ctrl")
        self.stage("Unsaved value", "Staged")
        self.click(185, 24)
        self.submit_restore(snapshot, "draft")
        assert self.batches()[0]["phase"] == "Staged"
        self.click(310, 24)
        self.command("review changes")
        self.snap("other-review")
        self.click(1026, 146)  # undo this single change
        wait(lambda: not self.batches(), "Draft was not reverted")
        self.click(185, 24)
        self.submit_restore(snapshot, "new-image", change=True)
        assert all(w["view"]["tables"] for w in self.data()["workspaces"])
        self.submit_restore(snapshot, "finished")
        wait(lambda: self.name() == "North Star", "Restore did not run")
        wait(lambda: all(not w["view"]["tables"] for w in self.data()["workspaces"]), "An alias retained live data")
        self.click(310, 24)
        self.table()
        self.key("Right")
        assert self.copy() == "North Star"
        self.quit()
        assert "Unsaved value" not in json.dumps(self.data())
        print("SQLite: alias transaction, draft and replaced input blocked; both workspaces invalidated and reopened")


class Cancel(transfer["Driver"]):
    def active(self, condition):
        return self.sql("SELECT pid FROM pg_catalog.pg_stat_activity WHERE pid <> pg_backend_pid() AND " + condition)

    def exercise(self):
        self.setup(*self.endpoint)
        self.start("--connection", "Workshop")
        self.table()
        path = self.root / "locked.sql"
        blocker = sp.Popen([ctl, "--connection", "Workshop", "query", "--sql",
                            "BEGIN; LOCK TABLE customers IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(45);"],
                           env=self.env, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            wait(lambda: self.active("wait_event = 'PgSleep'"), "Missing lock holder")
            self.open("backup database", path)
            self.click(382, 146)
            self.submit()
            wait(lambda: self.active("application_name IN ('Rowboat backup/restore','pg_dump') AND wait_event_type = 'Lock'"),
                 "pg_dump never waited on the table lock")
            self.snap("blocked")
            self.key("Escape")
            wait(lambda: not list(self.root.glob(".rowboat-client.blood-tmp-*")), "Left private client material")
            self.snap("cancelled")
            assert not path.exists()
            self.key("Escape")
        finally:
            stop(blocker)
        wait(lambda: not self.active("application_name IN ('Rowboat backup/restore','pg_dump')"), "pg_dump stayed connected")
        assert not path.exists()
        path.write_text("INSERT INTO customers(id, name, region) VALUES (4, 'Test', 'West');\n"
                        "SELECT pg_sleep(4);\n")
        self.open("restore database", path)
        self.click(382, 146)
        self.submit()
        self.paste("workbench")
        self.submit(True)
        wait(lambda: self.active("application_name IN ('Rowboat backup/restore','psql') AND wait_event = 'PgSleep'"), "No running restore")
        self.snap("progress")
        self.key("Escape")
        wait(lambda: not list(self.root.glob(".rowboat-client.blood-tmp-*")), "Restore left private client material")
        wait(lambda: not self.data()["workspaces"][0]["view"].get("tables"), "Restore retained stale tables")
        self.snap("uncertain")
        wait(lambda: not self.active("application_name IN ('Rowboat backup/restore','psql')"), "psql stayed connected")
        assert self.sql("SELECT COUNT(*) FROM customers") == [["3"]]
        self.key("Escape")  # The failed restore retained the preview with an empty confirmation.
        self.command("jobs and diagnostics")
        self.snap("cancel-jobs")
        self.click(952, 735)
        diag = self.run("wl-paste", "-n")
        assert "Backup · Stopped after cancel request" in diag, diag
        assert "Restore · Stopped after cancel request · Outcome unknown" in diag, diag
        self.key("Escape")
        self.quit()
        print("PostgreSQL: interrupted blocked pg_dump and in-transaction psql; no publication, leaked files or committed rows")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Alias)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
            Cancel.endpoint = db
            grid["run"](Cancel)
