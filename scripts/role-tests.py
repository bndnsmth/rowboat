#!/usr/bin/env python3
"""Exercise PostgreSQL account, membership, and effective ACL reviews through Wayland."""
import argparse
import json
from pathlib import Path
import runpy
import secrets
import subprocess as sp
import time

schema = runpy.run_path(str(Path(__file__).with_name("schema-tests.py")))
desktop, grid, ctl = schema["desktop"], schema["grid"], schema["ctl"]
wait, stop = grid["wait"], grid["stop"]


class Driver(schema["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"pg-roles-{name}")

    def login(self, user, password):
        url = f"postgresql://{user}@{self.endpoint[0]}/workbench?sslmode=disable"
        return sp.run([ctl, "--url", url, "ping"], env={**self.env, "ROWBOAT_PASSWORD": password},
                      capture_output=True, timeout=7).returncode == 0

    def hidden(self, name, secret):
        self.click(281, 238)
        self.paste(secret)
        self.key("a", "ctrl")
        self.snap(name + "-masked")
        assert self.copy() == "•" * len(secret)

    def password_sql(self, name):
        self.key("Return", "ctrl")
        time.sleep(.35)
        # Inspect the clipboard before saving even a screenshot of this page.
        sql = self.copied()
        assert "PASSWORD <redacted>" in sql and "SCRAM-SHA-" not in sql
        assert all(value not in sql for value in self.private)
        self.snap(name + "-review")
        self.click(196, 736)
        assert self.run("wl-paste", "-n") == sql
        return sql

    def account(self):
        first, second = self.private
        self.form("create role", "analyst")
        self.click(946, 294)
        self.hidden("create", first)
        self.password_sql("create")
        assert self.sql("SELECT 1 FROM pg_roles WHERE rolname='analyst'") == []
        self.key("Escape")
        self.snap("reenter")
        self.hidden("again", first)
        self.password_sql("again")
        report = self.apply("create")
        assert first not in report and "SCRAM-SHA-" not in report and self.login("analyst", first)
        self.form("alter role attributes", "analyst")
        self.click(948, 293)
        assert self.review("patch", "CREATEDB") == 'ALTER ROLE "analyst" WITH CREATEDB;'
        self.apply("patch")
        self.form("account limits", "analyst")
        self.click(338, 240)
        self.text("3")
        self.click(752, 240)
        self.text("infinity")
        self.review("limits", "CONNECTION LIMIT 3 VALID UNTIL E'infinity'")
        self.apply("limits")
        assert self.sql("""SELECT rolcanlogin::int,rolcreatedb::int,rolsuper::int,rolconnlimit,rolvaliduntil
                           FROM pg_roles WHERE rolname='analyst'""") == [["1", "1", "0", "3", "infinity"]]
        self.form("set password", "analyst")
        self.hidden("replace", second)
        self.password_sql("replace")
        assert self.login("analyst", first)
        self.apply("replace")
        assert self.login("analyst", second) and not self.login("analyst", first)
        self.change("clear role password", "PASSWORD NULL", "analyst")
        assert not self.login("analyst", second)
        self.change("rename role", 'RENAME TO "oncall"', "analyst", "oncall")
        self.form("drop role", "oncall")
        self.review("stale", 'DROP ROLE "oncall"')
        self.sql("ALTER ROLE oncall CONNECTION LIMIT 4")
        self.apply("stale", "Review expired")
        self.key("Escape")
        assert self.sql("SELECT rolconnlimit FROM pg_roles WHERE rolname='oncall'") == [["4"]]
        self.change("drop role", 'DROP ROLE "oncall"', "oncall")
        assert self.sql("SELECT 1 FROM pg_roles WHERE rolname IN ('oncall','analyst')") == []
        print("Verified redacted review, SCRAM login, password rotation, clear, patch, expiry, stale role, rename and drop", flush=True)

    def copy_report(self):
        self.click(1055, 735)
        return json.loads(self.run("wl-paste", "-n"))

    def matrix(self, name, user="analyst", column=None):
        self.form("effective access", user)
        if column:
            self.click(1031, 170)
            self.paste(column)
        self.key("Return", "ctrl")
        time.sleep(.4)
        self.snap(name)
        return self.copy_report()

    def change_row(self, name, x, y, sql):
        self.click(x, y)
        time.sleep(.4)
        self.snap(name + "-review")
        actual = self.copied()
        assert sql == actual, (sql, actual)

    def access(self):
        self.sql("CREATE ROLE analyst; CREATE ROLE analyst_group; GRANT SELECT,UPDATE ON customers TO analyst_group")
        self.form("grant role membership", "analyst_group", "analyst")
        self.click(180, 283)
        self.review("membership", 'GRANT "analyst_group" TO "analyst" WITH ADMIN OPTION')
        self.apply("membership")
        self.command("list roles")
        time.sleep(.35)
        self.paste("analyst")
        self.click(421, 193)
        self.snap("directory")
        self.click(954, 215)
        time.sleep(.35)
        self.snap("inspect")
        assert "analyst" in self.copied()
        self.click(371, 145)
        self.snap("members")
        assert "analyst_group" in self.copied()
        self.key("Escape")
        report = self.matrix("inherited")
        assert report["principal"] == {"Postgres": "analyst"}
        select = report["rows"][2]
        assert select["effective"] == "Granted" and select["grantable"] == "Denied"
        assert select["provenance"][0]["kind"] == "Inherited"
        assert report["roles"][0]["inherited"] == "Granted"
        self.click(1023, 465)
        self.snap("sources")
        self.click(222, 268)
        self.snap("inheritance")
        self.click(306, 269)
        self.snap("notes")
        self.click(131, 265)
        self.click(804, 213)
        self.change_row("direct", 1099, 467, 'GRANT SELECT ON TABLE "public"."customers" TO "analyst" WITH GRANT OPTION;')
        self.apply("direct")
        self.snap("refreshed")
        select = self.copy_report()["rows"][2]
        assert select["grantable"] == "Granted" and {g["kind"] for g in select["provenance"]} == {"Direct", "Inherited"}
        revoke = 'REVOKE SELECT ON TABLE "public"."customers" FROM "analyst";'
        self.change_row("stale", 1162, 467, revoke)
        self.sql("REVOKE SELECT ON customers FROM analyst_group")
        self.apply("stale-access", "Review expired")
        assert self.copy_report()["rows"][2]["grantable"] == "Granted"
        self.sql("GRANT SELECT ON customers TO analyst_group")
        self.click(1162, 467)
        time.sleep(.4)
        self.snap("stale-before-review")
        self.key("Return", "ctrl")
        time.sleep(.4)
        self.change_row("revoke", 1162, 467, revoke)
        self.apply("revoke")
        select = self.copy_report()["rows"][2]
        assert select["grantable"] == "Denied" and select["effective"] == "Granted"
        assert [g["kind"] for g in select["provenance"]] == ["Inherited"]
        self.key("Escape")
        self.change("revoke role membership", 'REVOKE "analyst_group" FROM "analyst"', "analyst_group", "analyst")
        report = self.matrix("column", column="name")
        assert len(report["rows"]) == 14 and report["rows"][-4]["effective"] == "Denied"
        self.click(310, 212)
        self.key("Return", "ctrl")
        time.sleep(.4)
        self.snap("wrong-user")
        assert self.copy_report()["rows"][0]["effective"] == "Unknown"
        self.key("Escape")
        print("Verified membership, role inspection, inheritance, refreshed grant option, changed provenance and session checks", flush=True)

    def grants(self):
        self.sql("CREATE ROLE clerk; CREATE SEQUENCE invoice_seq")
        for scope, x, target, privilege, px in [
            ("table", 220, 'TABLE "public"."customers"', "SELECT", 459),
            ("schema", 340, 'SCHEMA "public"', "CREATE", 870),
            ("database", 457, 'DATABASE "workbench"', "CONNECT", 665),
            ("sequence", 575, 'SEQUENCE "public"."invoice_seq"', "USAGE", 453),
        ]:
            self.form("grant privileges", "clerk")
            self.click(x, 215)
            if scope == "sequence":
                self.click(804, 281)
                self.key("a", "ctrl")
                self.text("invoice_seq")
            self.snap(scope)
            self.click(px, 356)
            self.review(scope, f'GRANT {privilege} ON {target} TO "clerk"')
            self.apply(scope)
        assert self.sql("""SELECT has_table_privilege('clerk','customers','SELECT')::int,
            has_schema_privilege('clerk','public','CREATE')::int, has_database_privilege('clerk','workbench','CONNECT')::int,
            has_sequence_privilege('clerk','invoice_seq','USAGE')::int""") == [["1", "1", "1", "1"]]
        self.form("revoke privileges", "clerk")
        self.click(459, 356)
        self.review("table-revoke", 'REVOKE SELECT ON TABLE "public"."customers" FROM "clerk"')
        self.apply("table-revoke")
        assert self.sql("SELECT has_table_privilege('clerk','customers','SELECT')::int") == [["0"]]
        print("Verified table, schema, database and sequence privilege scopes", flush=True)

    def safety(self):
        self.sql("CREATE ROLE inspector")
        self.form("grant privileges", "inspector")
        self.click(459, 356)
        self.review("cancel", "GRANT SELECT")
        sql = "BEGIN; LOCK TABLE customers IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(45)"
        holder = sp.Popen([ctl, "--connection", "Workshop", "query-stream", "--sql", sql],
                          env=self.env, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            wait(lambda: self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event='PgSleep'"), "No lock holder")
            self.click(1077, 733)
            wait(lambda: self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock'"), "Grant did not block")
            self.key("Escape")
            wait(lambda: not self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock'"), "Grant still waiting")
            time.sleep(.45)
            self.snap("cancelled")
            report = self.copied()
            assert "Rolled back" in report and "cancelled" in report, report
        finally:
            stop(holder)
        self.key("Escape")
        self.key("Escape")
        assert self.matrix("after-cancel", "inspector")["rows"][2]["effective"] == "Denied"
        self.key("Escape")
        self.key("w", "ctrl")
        self.quit()
        state = self.data("state")
        state["connections"][0]["read_only"] = True
        (self.state / "state.json").write_text(json.dumps(state))
        self.start("--connection", "Workshop")
        self.table()
        report = self.matrix("read-only", "inspector")
        assert report["rows"][2]["effective"] == "Denied"
        self.click(1099, 467)
        assert self.copy_report() == report
        self.key("Escape")
        self.command("list roles")
        time.sleep(.3)
        self.snap("read-only-directory")
        self.key("Escape")
        print("Verified actual grant cancellation, rollback, session reuse and read-only access inspection", flush=True)

    def exercise(self):
        self.setup(*self.endpoint)
        self.private = [secrets.token_hex(9) + "'Δ🍋", secrets.token_hex(10) + "\\新"]
        self.start("--connection", "Workshop")
        self.table()
        for case in ("account", "access", "grants", "safety"):
            if self.case in ("all", case):
                getattr(self, case)()
        self.quit()
        local = self.log.read_text() + "".join(p.read_text() for p in self.state.rglob("*.json"))
        assert not self.data("state").get("history")
        assert all(t not in local for t in self.private + ["SCRAM-SHA-", "PASSWORD <", "GRANT SELECT", "analyst_group"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["all", "account", "access", "grants", "safety"], default="all")
    Driver.case = parser.parse_args().case
    with grid["edit"]["fixtures"]["postgres"]() as db:
        Driver.endpoint = db
        grid["run"](Driver)
