#!/usr/bin/env python3
"""Native transaction and reconnect checks on private PostgreSQL 18 fixtures.

Only the local test server is reachable through the reply fault relay.
No request contents are saved.
"""
import argparse
import json
from pathlib import Path
import runpy
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
wait, desktop = grid["wait"], grid["desktop"]
ctl = desktop["CTL"]
ReplyFault = runpy.run_path(str(Path(__file__).with_name("pg-fixture.py")))["ReplyFault"]


class Driver(grid["GridDriver"]):
    endpoint = ()

    def snap(self, name):
        return desktop["Driver"].snap(self, "pg-transaction-" + name)

    def sql(self, text):
        # Observe the disposable backend directly, independently of the GUI.
        url = f"postgres://postgres@{self.endpoint[0]}/workbench?sslmode=disable"
        return json.loads(self.run(ctl, "--url", url, "query", "--sql", text,
                                   "--format", "json-envelope"))["results"][-1]["rows"]

    def execute(self, sql, error=None):
        count = len(self.data("state").get("history", []))
        self.key("a", "ctrl")
        self.paste(sql)
        self.key("Return", "ctrl", "shift")
        self.history(count + 1)
        last = self.data("state")["history"][-1]
        assert last["sql"] == sql, last
        if error:
            assert error in last.get("error", "").lower(), last
        else:
            assert not last.get("error"), last
        return last

    def diagnostics(self):
        self.command("jobs and diagnostics")
        self.click(952, 735)
        diag = self.run("wl-paste", "-n")
        self.key("Escape")
        return diag

    def quit_unverified(self):
        self.confirm_quit("close-unverified")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE invoices (id int PRIMARY KEY,
                    customer int REFERENCES customers(id) DEFERRABLE INITIALLY DEFERRED);
                    INSERT INTO invoices VALUES (1,1);""")
        self.start("--connection", "Workshop")
        self.execute("SET statement_timeout='170ms'; SELECT pg_sleep(3);", "statement timeout")
        self.snap("timeout")
        diag = self.diagnostics()
        assert "SQL query · Timed out" in diag, diag
        self.execute("SET statement_timeout=0; BEGIN; SELECT 1/0;", "division by zero")
        self.snap("failed")
        self.key("a", "ctrl")
        self.paste("SELECT 321;")
        self.key("Return", "ctrl")
        time.sleep(.3)
        self.history(2)
        self.click(296, 318)  # Roll back from the SQL toolbar
        time.sleep(.4)
        self.snap("rolled-back")
        self.execute("SELECT '五月', missing;", "does not exist")
        self.snap("unicode")
        self.execute("BEGIN; UPDATE customers SET name='Temporary' WHERE id=1; UPDATE invoices SET customer=99;")
        self.table()
        self.key("Right")
        assert self.copy() == "Temporary"
        assert self.name() == "North Star"
        self.snap("uncommitted")
        self.click(1151, 783)
        time.sleep(.6)
        self.snap("deferred")
        self.key("Home", "ctrl")
        self.key("Right")
        assert self.copy() == "North Star", "Failed COMMIT retained a rolled-back row"
        assert self.sql("SELECT customer FROM invoices") == [["1"]]
        self.key("t", "ctrl")
        self.execute("CREATE TEMP TABLE one_session AS SELECT 42 AS n;")
        self.command("switch database")
        self.text("postgres")
        self.key("Return", "alt")
        wait(lambda: len(self.data("state")["connections"]) == 2, "Alt+Enter did not add a workspace")
        wait(lambda: len(self.data().get("workspaces", [])) == 2, "Database workspace not connected")
        self.snap("separate")
        saved = self.data("state")["connections"]
        assert [p["database"] for p in saved] == ["workbench", "postgres"]
        self.execute("SELECT 1 / (current_database() = 'postgres' AND to_regclass('one_session') IS NULL)::int;")
        self.click(181, 25)
        self.execute("SELECT 1 / (current_database() = 'workbench' AND n=42)::int FROM one_session;")
        self.snap("original")
        self.quit()
        print("PostgreSQL: server timeout, failed transaction guard, rollback, rejected deferred COMMIT and Alt+Enter passed")


class LostCommit(Driver):
    commit_fault = "disconnect"

    def exercise(self):
        self.setup(*self.endpoint)
        fault = ReplyFault(self.endpoint[0])
        fault.commit_fault = self.commit_fault
        with fault.serve() as port:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            self.start("--connection", "Workshop")
            self.execute("CREATE TEMP TABLE marker AS SELECT 421 AS value;")
            self.command("switch database")
            self.text("postgres")
            fault.refuse.set()
            self.key("Return")
            wait(fault.refused.is_set, "Replacement handshake did not start")
            time.sleep(.45)
            self.snap("switch-failed")
            self.execute("SELECT 1 / (value=421 AND current_database()='workbench')::int FROM marker;")
            self.table()
            self.stage("Acknowledgment lost", "Staged")
            fault.drop.set()
            self.review(self.commit_fault)
            wait(fault.lost.is_set, "Expected a framed COMMIT reply")
            wait(lambda: self.batches() and self.batches()[0]["phase"] == "ApplyStarted", "Missing uncertain outcome evidence")
            assert self.name() == "Acknowledgment lost"
            diag = self.diagnostics()
            assert "Apply edits · Outcome unknown" in diag and "connected: false · Unknown outcome" in diag, diag
            self.snap("unknown")
            self.command("reconnect")
            self.snap("reconnect")
            before = fault.accepted
            self.key("Return", "ctrl")
            time.sleep(.3)
            self.snap("guard")
            assert fault.accepted == before, "Replaced a session without acknowledgment"
            self.click(482, 440)
            self.key("Return", "ctrl")
            wait(lambda: fault.accepted > before, "Acknowledged reconnect did not open a socket")
            time.sleep(.55)
            self.snap("fresh")
            assert len(self.data("state")["history"]) == 2, "Reconnect replayed SQL"
            self.key("t", "ctrl")
            self.execute("SELECT 1 / (to_regclass('marker') IS NULL)::int;")
            self.command("recover staged edits")
            self.snap("evidence")
            self.key("Escape")
            self.confirm_quit("keep-uncertain")
            assert self.batches()[0]["phase"] == "ApplyStarted"
            assert self.name() == "Acknowledgment lost"
            print(f"PostgreSQL: failed replacement kept original session; COMMIT fault ({self.commit_fault}) kept durable evidence and required acknowledgement")


class MissingTag(LostCommit):
    commit_fault = "missing"


class WrongTag(LostCommit):
    commit_fault = "wrong"


class LateCancel(Driver):
    def exercise(self):
        self.setup(*self.endpoint)
        fault = ReplyFault(self.endpoint[0])
        with fault.serve() as port:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            self.start("--connection", "Workshop")
            self.paste("SELECT pg_sleep(1)")
            self.key("Return", "ctrl")
            backend = ("SELECT pid FROM pg_stat_activity WHERE pid<>pg_backend_pid() AND datname=current_database() "
                       "AND backend_type='client backend'")
            wait(lambda: self.sql(backend + " AND wait_event='PgSleep'"), "Timed query never started")
            # Keep just the control socket open while the original query
            # finishes normally. Successful draining is insufficient here.
            fault.hold_next.set()
            self.key("Escape")
            wait(fault.held.is_set, "Expected a separate cancellation socket")
            self.history(1)
            assert self.data("state")["history"][0]["error"]
            wait(lambda: not self.sql(backend), "Unacknowledged cancel left the original session open")
            diag = self.diagnostics()
            assert "Unknown outcome" in diag and "SQL query · Cancelled" in diag, diag
            self.snap("cancel-retired")
            self.key("Return", "ctrl")
            time.sleep(.25)
            assert len(self.data("state")["history"]) == 1 and fault.accepted == 2
            self.quit_unverified()
            print("PostgreSQL: a delayed cancel retired the session despite a complete query reply; no retry")


class SampleCleanup(Driver):
    drop_rollback = False

    def exercise(self):
        self.setup(*self.endpoint)
        fault = ReplyFault(self.endpoint[0])
        with fault.serve() as port:
            state = self.data("state")
            profile, = state["connections"]
            profile["port"] = port
            state["custom_metrics"] = [{"id": "manual", "name": "Rollback probe", "enabled": True,
                                        "connection_id": profile["id"], "sql": "SELECT 98172345"}]
            (self.state / "state.json").write_text(json.dumps(state))
            self.start("--connection", "Workshop")
            self.command("dashboards")
            self.click(300, 144)
            backend = ("SELECT pid, state, query FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
                       "AND datname=current_database() AND backend_type='client backend'")
            (pid, _, _), = self.sql(backend)
            fault.drop_rollback = self.drop_rollback
            fault.hold_rollback.set()
            self.click(1111, 310)
            wait(fault.rollback_seen.is_set, "Sampling didn't reach rollback")
            assert self.sql(backend) == [[pid, "idle", "ROLLBACK"]]
            if not self.drop_rollback:
                # Result has arrived. Stop still wins until cleanup is complete.
                self.click(115, 736)
            fault.release_rollback.set()
            time.sleep(.45)
            self.snap("sample-rollback-lost" if self.drop_rollback else "sample-stop")
            self.key("Escape")
            diag = self.diagnostics()
            assert "Custom metric · Completed" not in diag and "98172345" not in diag, diag
            assert not self.data("state").get("history") and fault.accepted == 1
            if self.drop_rollback:
                assert "Unknown outcome" in diag and "Custom metric · Rejected" in diag, diag
                wait(lambda: not self.sql(backend), "Unconfirmed rollback left session available")
                self.quit_unverified()
                print("PostgreSQL: unacknowledged sample rollback discarded result and retired the connection")
            else:
                assert "Custom metric · Cancelled" in diag, diag
                self.execute(f"SELECT 1 / (pg_backend_pid()={pid})::int")
                assert fault.accepted == 1, "Stop reached a separate socket after sampling finished"
                self.quit()
                print("PostgreSQL: Stop during rollback discarded the sample, retained the verified session")


class LostRollback(SampleCleanup):
    drop_rollback = True


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    cases = {"normal": Driver, "lost": LostCommit, "tag": MissingTag, "wrong": WrongTag,
             "cancel": LateCancel, "sample": SampleCleanup, "rollback": LostRollback}
    parser.add_argument("--case", choices=[*cases, "both", "all"], default="all")
    selected = parser.parse_args().case
    for name, cls in cases.items():
        if selected in (name, "all") or selected == "both" and name in ("normal", "lost"):
            with grid["edit"]["fixtures"]["postgres"]() as db:
                cls.endpoint = db
                grid["run"](cls)
