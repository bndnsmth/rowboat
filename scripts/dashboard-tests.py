#!/usr/bin/env python3
"""Native PostgreSQL counters, charts, saved layouts and manual SQL cards."""
from pathlib import Path
import argparse
import json
import runpy
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
at = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]


class Driver(at["Driver"]):
    endpoint = ()

    def snap(self, name):
        return desktop["Driver"].snap(self, f"pg-metrics-{name}")

    def scans(self):
        return int(self.sql("SELECT seq_scan FROM pg_catalog.pg_stat_user_tables WHERE relname='customers'")[0][0])

    def sample(self):
        self.key("Return", "ctrl")
        time.sleep(.3)

    def exercise(self):
        self.setup(*self.endpoint)
        with at["accessibility"](self.root, self.env) as registry:
            self.start("--connection", "Workshop")
            self.observe(*registry)
            self.board()

    def board(self):
        self.command("server metrics")
        time.sleep(.35)
        self.snap("counters")
        self.click(1035, 735)
        result = json.loads(self.run("wl-paste", "-n"))
        assert len(result["metrics"]) == 15 and result["engine"] == "Postgres"
        assert {m["name"] for m in result["metrics"] if m["kind"] == "Gauge"} == {"numbackends", "database_bytes"}
        self.key("Escape")
        self.command("dashboards")
        self.snap("empty")
        self.click(1126, 145)
        self.key("a", "ctrl")
        self.paste("Workshop activity")
        self.click(904, 172)
        self.key("a", "ctrl")
        self.text("2")
        self.click(1138, 168)
        self.snap("layout")
        self.key("Return", "ctrl")
        wait(lambda: self.data("state").get("dashboards"), "Layout was not saved")
        board, = self.data("state")["dashboards"]
        assert board["refresh_interval_secs"] == 2 and board["columns"] == 3 and board["name"] == "Workshop activity", board
        assert len(board["cards"]) == 6
        self.sample()
        for n in [3, 20, 1, 7, 15]:
            self.sql(f"SELECT count(*) FROM generate_series(1,{n})")
            for _ in range(n):
                self.sql("SELECT 123")
            self.sample()
        self.snap("overview")
        self.sql("SELECT pg_catalog.pg_stat_reset_single_table_counters('customers'::regclass)")
        assert self.scans() == 0, "Unable to establish baseline for manual SQL"
        self.click(300, 144)
        self.snap("manual")
        self.click(1132, 145)
        self.key("a", "ctrl")
        self.paste("Customer count")
        self.click(1120, 157)
        self.click(342, 295)
        self.key("a", "ctrl")
        sql = "SELECT count(*)::numeric + 0.1234567890123456789 FROM customers"
        self.paste(sql)
        self.snap("editor")
        self.key("Return", "ctrl")
        wait(lambda: self.data("state").get("custom_metrics"), "Missing saved custom metric")
        metric, = self.data("state")["custom_metrics"]
        assert metric["sql"] == sql and metric["enabled"] and metric["name"] == "Customer count", metric
        self.snap("saved")
        assert self.scans() == 0
        self.click(1111, 310)
        time.sleep(.4)
        self.snap("measured")
        wait(lambda: self.scans() == 1, "Manual SQL did not run exactly once")
        self.click(138, 145)
        self.click(1011, 145)
        self.snap("choose")
        # The palette follows the engine's counters and saved card geometry.
        # Locate the intended custom card regardless of its row.
        self.scroll(878, 530, 900)
        self.find("Customer count", at["Atspi"].Role.PUSH_BUTTON).press()
        self.key("Return", "ctrl")
        wait(lambda: len(self.data("state")["dashboards"][0]["cards"]) == 7, "Could not add custom card")
        assert self.data("state")["dashboards"][0]["cards"][-1]["metric"] == "custom:" + metric["id"]
        self.click(995, 735)
        time.sleep(4.9)
        self.snap("live")
        assert self.scans() == 1, "Timer executed user SQL"
        self.key("Escape")
        self.command("jobs and diagnostics")
        self.click(952, 735)
        diag = self.run("wl-paste", "-n")
        assert diag.count("Server metrics · Completed") >= 9 and diag.count("Custom metric · Completed") == 1, diag
        self.key("Escape")
        self.quit()
        assert not self.data("state").get("history")
        private = json.dumps(self.data("state")) + json.dumps(self.data()) + self.log.read_text()
        assert "3.1234567890123456789" not in private and "sampled_at_unix_ms" not in private
        self.start("--connection", "Workshop")
        self.command("dashboards")
        self.snap("reopened")
        self.click(302, 145)
        self.click(119, 310)
        self.snap("edit")
        self.click(210, 734)
        self.snap("remove")
        assert self.data("state")["custom_metrics"] == [metric]
        self.click(1112, 735)
        wait(lambda: not self.data("state").get("custom_metrics"), "Metric was not removed")
        assert len(self.data("state")["dashboards"][0]["cards"]) == 6
        self.quit()
        print("Native PostgreSQL: exact counters, chart history, interval polling, manual SQL, memory-only samples and card removal passed")


class Window(Driver):
    def session(self):
        row, = self.sql("""SELECT pid, state, query, query_start::text, xact_start::text
                           FROM pg_catalog.pg_stat_activity
                           WHERE datname=current_database() AND pid<>pg_backend_pid()
                           AND backend_type='client backend'""")
        return row

    def exercise(self):
        self.setup(*self.endpoint)
        state = self.data("state")
        owner = state["connections"][0]["id"]
        definition = {"id": "manual", "name": "Wait for cancel", "enabled": True, "connection_id": owner,
                      "sql": "SELECT 1 FROM pg_catalog.pg_sleep(30)"}
        state["custom_metrics"] = [definition]
        state["dashboards"] = [{"id": "tracking", "name": "Satellite", "connection_id": owner,
                                 "refresh_interval_secs": 2, "columns": 2,
                                 "cards": [{"id": "server", "title": "Transactions", "metric": "xact_commit",
                                            "column": 0, "row": 0, "column_span": 1},
                                           {"id": "manual", "title": "Manual", "metric": "custom:manual",
                                            "column": 1, "row": 0, "column_span": 1}]}]
        (self.state / "state.json").write_text(json.dumps(state))
        self.start("--connection", "Workshop")
        pid = self.session()[0]
        self.command("move to separate window")
        wait(lambda: self.windows() == 2, "No satellite window")
        self.run("swaymsg", '[title="^Rowboat — Workshop$"]', "focus")
        self.run("swaymsg", "fullscreen", "enable")
        time.sleep(.35)
        self.command("dashboards")
        self.snap("satellite")
        self.click(995, 735)
        wait(lambda: "pg_stat_database" in self.session()[2], "No built-in sample in the separate window")
        for i in range(2):
            before = self.session()
            assert before[0] == pid and before[1] == "idle" and before[4] is None
            wait(lambda: self.session()[3] != before[3], "Automatic sample did not advance", timeout=4)
            assert "pg_stat_database" in self.session()[2], "Polling ran user SQL"
        self.snap("satellite-live")
        self.click(980, 735)
        stopped = self.session()
        time.sleep(3.1)
        assert self.session() == stopped, "Paused dashboard issued a query"
        self.click(300, 144)
        for action in ["button", "escape"]:
            if action == "escape":
                self.key("Escape")
                self.command("dashboards")
                self.click(300, 144)
            self.click(1111, 310)
            wait(lambda: self.session()[1] == "active" and "pg_sleep" in self.session()[2],
                 "The explicitly requested metric was never started", timeout=2)
            self.snap("satellite-sampling")
            if action == "button":
                self.click(115, 736)
            else:
                self.key("Escape")
            wait(lambda: self.session()[1] == "idle", "Cancel did not return to idle", timeout=2)
            after = self.session()
            assert after[0] == pid and after[4] is None and after[2].upper() == "ROLLBACK", after
            self.snap("cancelled-" + action)
        self.command("jobs and diagnostics")
        self.click(952, 735)
        diag = self.run("wl-paste", "-n")
        assert diag.count("Custom metric · Cancelled") == 2 and diag.count("Server metrics · Completed") == 3, diag
        assert "pg_sleep" not in diag and "Satellite" not in diag
        self.key("Escape")
        self.command("move to main window")
        wait(lambda: self.windows() == 1, "Window did not reattach")
        time.sleep(.35)
        self.text("SELECT 42")
        self.snap("reattached")
        self.key("Return", "ctrl")
        self.history(1)
        assert self.session()[0] == pid and not self.data("state")["history"][0].get("error")
        assert self.data("state")["history"][0]["sql"] == "SELECT 42"
        self.quit()
        assert self.data("state")["custom_metrics"] == [definition]
        print("Separate dashboard: timer while main window empty, pause, Stop and Escape rollback on same session passed")


class Refresh(at["Driver"]):
    """Observe the card independently of the transient workspace banner."""
    endpoint = ()
    snap = Driver.snap

    def sample(self):
        # The instructions above the card also contain "Sample once".
        self.find("Sample once", at["Atspi"].Role.PUSH_BUTTON).press()

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE TABLE totals(amount numeric, divisor int); INSERT INTO totals VALUES(742981.25,1)")
        state = self.data("state")
        owner = state["connections"][0]["id"]
        state["custom_metrics"] = [{"id": "total", "name": "Order total", "enabled": True,
                                    "connection_id": owner, "sql": "SELECT amount/divisor FROM totals"}]
        (self.state / "state.json").write_text(json.dumps(state))
        with at["accessibility"](self.root, self.env) as registry:
            self.start("--connection", "Workshop")
            self.observe(*registry)
            self.command("dashboards")
            self.find("Custom SQL", at["Atspi"].Role.PUSH_BUTTON).press()
            self.find("No sample")
            self.sample()
            self.find("742981.25")
            self.find(" UTC")
            self.snap("once")
            self.sql("UPDATE totals SET divisor=0")
            self.sample()
            self.find("Sample failed")
            self.key("Escape")
            self.command("dashboards")
            self.find("Custom SQL", at["Atspi"].Role.PUSH_BUTTON).press()
            self.find("Sample failed")
            assert not any("742981.25" in n.name or " UTC" in n.name for n in self.tree())
            self.snap("failed-refresh")
            self.sql("UPDATE totals SET divisor=1")
            self.sample()
            self.find("742981.25")
            assert not any("Sample failed" in n.name for n in self.tree())
            self.find("Edit", at["Atspi"].Role.PUSH_BUTTON).press()
            self.find("Edit custom SQL metric")
            self.click(350, 292)
            self.key("a", "ctrl")
            self.paste("SELECT amount+10 FROM totals")
            self.key("Return", "ctrl")
            self.find("No sample")
            assert not any("742981.25" in n.name for n in self.tree())
            self.sample()
            self.find("742991.25")
            self.key("Escape")
            self.quit()
        data = json.dumps(self.data("state")) + json.dumps(self.data()) + self.log.read_text()
        assert not any(v in data for v in ("742981", "742991", "division by zero", "sampled_at_unix_ms"))
        assert not self.data("state").get("history")
        print("PostgreSQL: failed refresh replaced old data, remained visible after dismissal, and cleared on retry/edit")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["all", "board", "window", "refresh"], default="all")
    args = parser.parse_args()
    for name, cls in [("board", Driver), ("window", Window), ("refresh", Refresh)]:
        if args.case in ("all", name):
            with grid["edit"]["fixtures"]["postgres"]() as db:
                cls.endpoint = db
                grid["run"](cls)
