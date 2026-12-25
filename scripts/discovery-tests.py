#!/usr/bin/env python3
"""Check independent native Explorer discovery on disposable PostgreSQL."""
import argparse
import json
from pathlib import Path
import runpy
import time

transactions = runpy.run_path(str(Path(__file__).with_name("transaction-tests.py")))
desktop, wait, grid = transactions["desktop"], transactions["wait"], transactions["grid"]
ctl = desktop["CTL"]


class Driver(transactions["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "pg-discovery-" + name)

    def check_result(self, text):
        self.key("F6")
        self.key("Home", "ctrl")
        assert self.copy() == text
        self.key("F6")


class Slow(Driver):
    def exercise(self):
        self.setup(*self.endpoint)
        fault = transactions["ReplyFault"](self.endpoint[0])
        with fault.serve() as port:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            fault.hold_catalog.set()
            self.start("--connection", "Workshop")
            wait(fault.catalog_seen.is_set, "No Explorer request")
            wait(lambda: self.data("state").get("last_connection_id"),
                 "A catalog query blocked target verification", timeout=2)
            self.paste("SELECT 42;")
            self.snap("loading")
            self.key("Return", "ctrl")
            self.snap("queued")
            assert not self.data("state").get("history") and fault.accepted == 1
            fault.release_catalog.set()
            self.history(1)
            assert self.data("state")["history"][0]["sql"] == "SELECT 42;"
            self.check_result("42")
            self.snap("ready")
            self.table()
            assert self.copy() == "1" and fault.accepted == 1
            self.quit()
        print("Target verified during delayed Explorer read; queued SQL and table shared the physical session")


class Restricted(Driver):
    def admin(self, db, sql):
        url = f"postgres://postgres@{self.endpoint[0]}/{db}?sslmode=disable"
        return self.run(ctl, "--url", url, "query", "--sql", sql)

    def exercise(self):
        self.setup(*self.endpoint)
        role = self.root / "role.sql"
        assert self.endpoint[1].isalnum()
        role.write_text(f"CREATE ROLE limited LOGIN PASSWORD '{self.endpoint[1]}';"
                        "GRANT SELECT ON customers TO limited;")
        self.run(ctl, "--connection", "Workshop", "query", "--file", role)
        role.unlink()
        state = self.data("state")
        state["connections"][0]["username"] = "limited"
        (self.state / "state.json").write_text(json.dumps(state))
        for db in ("workbench", "postgres"):
            self.admin(db, "REVOKE SELECT ON pg_catalog.pg_namespace FROM PUBLIC")
        self.start("--connection", "Workshop")
        wait(lambda: self.data("state").get("last_connection_id"), "Failed to verify limited user")
        self.snap("unavailable")
        self.execute("CREATE TEMP TABLE marker AS SELECT 42 AS value;")
        self.execute("SELECT value FROM marker;")
        self.check_result("42")
        self.admin("workbench", "GRANT SELECT ON pg_catalog.pg_namespace TO limited")
        self.click(217, 77)
        time.sleep(.5)
        self.snap("retry")
        self.click(78, 315)
        time.sleep(.35)
        self.key("Home", "ctrl")
        assert self.copy() == "1", "Retry did not recover table browsing"
        self.key("t", "ctrl")
        self.command("switch database")
        self.text("postgres")
        self.key("Return")
        time.sleep(.65)
        self.snap("switch-kept")
        self.execute("SELECT 1 / (current_database()='workbench' AND value=42)::int FROM marker;")
        assert self.data("state")["connections"][0]["database"] == "workbench"
        self.admin("postgres", "GRANT SELECT ON pg_catalog.pg_namespace TO limited")
        self.command("switch database")
        self.text("postgres")
        self.key("Return")
        time.sleep(.65)
        self.execute("SELECT 1 / (current_database()='postgres' AND to_regclass('marker') IS NULL)::int;")
        self.quit()
        assert self.endpoint[1] not in self.log.read_text() + json.dumps(self.data("state")) + json.dumps(self.data())
        print("Catalog permission failure left SQL available; Retry restored browsing and failed switch kept original session")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["all", "slow", "restricted"], default="all")
    args = parser.parse_args()
    for case, driver in [("slow", Slow), ("restricted", Restricted)]:
        if args.case in ("all", case):
            with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
                driver.endpoint = db
                grid["run"](driver)
