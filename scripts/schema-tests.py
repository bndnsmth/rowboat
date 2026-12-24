#!/usr/bin/env python3
"""Drive typed schema forms, native catalog grids, review and Apply on private databases."""
import argparse
import json
from pathlib import Path
import runpy
import select
import subprocess as sp
import time

at = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
grid = at["grid"]
execute_sql = runpy.run_path(str(Path(__file__).with_name("transaction-tests.py")))["Driver"].execute
desktop, wait, stop = grid["desktop"], grid["wait"], grid["stop"]
ctl = desktop["CTL"]


class Driver(at["Driver"]):
    endpoint = ()
    case = "all"

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return desktop["Driver"].snap(self, f"{engine}-schema-{name}")

    def copied(self):
        self.key("a", "ctrl")
        return self.copy()

    def form(self, name, *args):
        self.command(name)
        for i, value in enumerate(args):
            if i:
                self.click(363, 172 + 71*i)
            self.paste(value)

    def review(self, name, expected):
        self.key("Return", "ctrl")
        time.sleep(.35)
        self.snap(name + "-review")
        sql = self.copied()
        assert expected in sql, (name, sql)
        return sql

    def apply(self, name, result="Committed", delay=.42):
        self.click(1077, 733)
        time.sleep(delay)
        self.snap(name + "-outcome")
        report = self.copied()
        assert result in report, (name, report)
        self.key("Escape")
        time.sleep(.28)
        return report

    def change(self, action, sql, *fields):
        name = action.replace(" ", "-")
        self.form(action, *fields)
        self.review(name, sql)
        return self.apply(name)

    def exists(self, name):
        source = "pg_class WHERE relnamespace='public'::regnamespace AND relname" if self.pg else "sqlite_schema WHERE name"
        return self.sql(f"SELECT count(*) FROM {source}='{name}'") == [["1"]]

    def columns(self, table):
        source = (f"information_schema.columns WHERE table_name='{table}' AND table_schema='public' ORDER BY ordinal_position"
                  if self.pg else f"pragma_table_xinfo('{table}') ORDER BY cid")
        col = "column_name" if self.pg else "name"
        return [r[0] for r in self.sql(f"SELECT {col} FROM {source}")]

    def design(self):
        self.form("table designer", "invoices")
        for row, name, ty in [(1, "tenant", None), (2, "amount", "decimal(12,2)"), (3, "issued_at", "timestamp")]:
            self.click(1057, 228)
            self.text(name)
            if ty:
                self.click(489, 313 + row*61)
                self.key("a", "ctrl")
                self.paste(ty)
        self.click(643, 375)
        self.snap("designer")
        plan = self.review("create", "CREATE TABLE")
        assert 'PRIMARY KEY ("id", "tenant")' in plan and '"amount" DECIMAL(12, 2)' in plan, plan
        assert not self.exists("invoices")
        self.key("Escape")
        self.snap("back")
        assert self.review("again", "CREATE TABLE") == plan
        self.apply("create")
        assert self.columns("invoices") == ["id", "tenant", "amount", "issued_at"]
        self.snap("structure")
        self.command("inspect constraints")
        time.sleep(.3)
        self.snap("constraints")
        evidence = self.copied()
        assert "PRIMARY KEY" in evidence, evidence
        if not self.pg:
            self.click(220, 145)
            self.snap("column-evidence")
            assert "issued_at" in self.copied()
            self.click(441, 146)
            assert "tenant" in self.copied()
            self.click(131, 145)
            self.key("End", "ctrl")
            self.key("Return")
            self.snap("definition")
            assert "CREATE TABLE" in self.copied()
        self.key("Escape")
        self.sql("""INSERT INTO invoices(id,tenant,amount) VALUES(1,'North',12),(2,'North',14)""")
        self.form("add column", "note", "text")
        self.click(342, 370)
        self.click(286, 441)
        self.paste("O'Brien")
        self.snap("default")
        assert "O''Brien" in self.review("add", "ADD COLUMN")
        self.apply("add")
        assert self.sql("SELECT DISTINCT note FROM invoices") == [["O'Brien"]]
        self.change("rename column", 'RENAME COLUMN "note" TO "memo"', "note", "memo")
        self.form("create unique index", "unique_tenant", '["tenant"]')
        self.review("duplicate", "CREATE UNIQUE INDEX")
        self.apply("duplicate", "Rolled back")
        self.key("Escape")
        assert not self.exists("unique_tenant")
        self.change("create index", "CREATE INDEX", "by_tenant", '["tenant", "id"]')
        assert self.exists("by_tenant")
        if self.pg:
            self.change("rename index", "ALTER INDEX", "by_tenant", "by_key")
            self.change("drop index", "DROP INDEX", "by_key")
            self.change("add check constraint", "CHECK (amount>0)", "positive", "amount>0")
            self.change("drop check constraint", 'DROP CONSTRAINT "positive"', "positive")
        else:
            self.change("drop index", "DROP INDEX", "by_tenant")
        self.change("drop column", 'DROP COLUMN "memo"', "memo")
        self.change("rename table", 'RENAME TO "archive"', "archive")
        assert not self.exists("invoices") and self.exists("archive")
        self.snap("renamed")
        self.change("drop table", '"archive"')
        assert not self.exists("archive")
        print("Designer, native constraints, column defaults, index rollback, rename and drop passed", flush=True)

    def safety(self):
        self.table()
        self.form("add column", "comments", "text")
        self.review("stale", 'ADD COLUMN "comments"')
        self.sql("CREATE INDEX external_index ON customers(region)")
        self.apply("stale", "Review expired")
        self.key("Escape")
        assert "comments" not in self.columns("customers")
        self.form("add column", "comments", "text")
        self.review("cancel", 'ADD COLUMN "comments"')
        sql = ("BEGIN; LOCK TABLE customers IN SHARE MODE; SELECT pg_sleep(45);" if self.pg else
               "BEGIN IMMEDIATE; WITH RECURSIVE seq(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM seq) SELECT sum(i) FROM seq;")
        holder = sp.Popen([ctl, "--connection", "Workshop", "query-stream", "--sql", sql],
                          env=self.env, stdout=sp.PIPE, stderr=sp.DEVNULL)
        try:
            if self.pg:
                wait(lambda: self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event='PgSleep'"), "Missing blocker")
            else:
                assert select.select([holder.stdout], [], [], 4)[0], "No lock holder result"
                assert holder.stdout.readline() and holder.poll() is None
            self.click(1077, 733)
            if self.pg:
                wait(lambda: self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock' AND query LIKE 'LOCK TABLE%'"),
                     "Apply did not acquire a table lock before checking evidence")
            time.sleep(.35)
            self.snap("blocked")
            self.key("Escape")
            if self.pg:
                wait(lambda: not self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock'"),
                     "Cancellation did not release the table lock")
            time.sleep(.5)
            self.snap("cancelled")
            report = self.copied()
            assert "cancelled" in report and "No changes submitted" in report, report
        finally:
            stop(holder)
        self.key("Escape")
        self.key("Escape")
        assert "comments" not in self.columns("customers")
        self.change("add column", 'ADD COLUMN "comments"', "comments", "text")
        assert "comments" in self.columns("customers")
        # The persisted table belongs to the writable profile. Its target
        # fingerprint should not resume automatically under a changed policy.
        self.key("w", "ctrl")
        self.quit()
        state = self.data("state")
        state["connections"][0]["read_only"] = True
        (self.state / "state.json").write_text(json.dumps(state))
        # The restored SQL editor can appear while the connection is still
        # opening. Wait for the live catalog before sending palette input.
        with at["accessibility"](self.root, self.env) as registry:
            self.start("--connection", "Workshop")
            self.observe(*registry)
            self.find("customers")
            self.find("Read only")
            self.command("open table")
            self.find("Open table", at["Atspi"].Role.DIALOG)
            self.text("customers")
            self.find("customers · Table", state=at["Atspi"].StateType.SELECTED)
            self.key("Return")
            self.find("3 rows", at["Atspi"].Role.TABLE, at["Atspi"].StateType.FOCUSED)
            self.snap("read-only-table")
            self.command("inspect constraints")
            self.find("Constraints", at["Atspi"].Role.DIALOG)
            self.find("Copy JSON", at["Atspi"].Role.PUSH_BUTTON)
            # Wait through separate presentations. Each search retires the
            # grid's pointer target while this field should keep the keyboard.
            role, focus = at["Atspi"].Role, at["Atspi"].StateType.FOCUSED
            self.find("Find in loaded rows", role.ENTRY).focus()
            self.find("Find in loaded rows", role.ENTRY, focus)
            self.text("primary")
            assert self.find("Find in loaded rows", role.ENTRY, focus).text() == "primary"
            self.find("1 visible")
            self.snap("catalog-find")
            self.find("1 row,", role.TABLE).focus()
            self.find("1 row,", role.TABLE, focus)
            evidence = self.copied()
            assert "PRIMARY KEY" in evidence, evidence
            self.key("Escape")
            self.command("schema tools")
            self.snap("read-only")
            self.key("Escape")
            self.quit()
        print("Stale catalog, lock cancellation, session reuse and read-only inspection passed", flush=True)

    def expression(self):
        # Review interprets ordinary strings literally, even if the editor
        # previously opted into PostgreSQL's legacy backslash escape mode.
        before = "SET standard_conforming_strings=off"
        after = "SELECT 1 / (current_setting('standard_conforming_strings')='off')::int"
        if self.pg:
            self.key("t", "ctrl")
            execute_sql(self, before)
        self.table()
        self.form("add column", "folder", "text")
        self.click(580, 370)
        self.click(286, 441)
        value = "C:\\data\\"
        self.paste(f"'{value}'")
        self.review("expression", f"DEFAULT ('{value}')")
        assert "folder" not in self.columns("customers")
        self.apply("expression")
        assert self.sql("SELECT DISTINCT folder FROM customers") == [[value]]
        if self.pg:
            self.key("t", "ctrl")
            execute_sql(self, after)
            return [before, after]
        return []

    def namespaces(self):
        self.command("connection information")
        time.sleep(.3)
        assert "workbench" in self.copied()
        self.key("Escape")
        self.command("server activity")
        time.sleep(.3)
        self.snap("activity")
        assert "pg_stat_activity" in self.copied()
        self.key("Escape")
        self.change("create schema", 'CREATE SCHEMA "studio"', "studio")
        self.change("rename schema", 'RENAME TO "studio2"', "studio", "studio2")
        self.form("drop schema", "studio2")
        self.review("stale-namespace", "DROP SCHEMA")
        self.sql("CREATE TABLE studio2.bill(id int)")
        self.apply("stale-namespace", "Review expired")
        self.key("Escape")
        self.form("drop schema", "studio2")
        self.click(165, 215)
        self.review("cascade", "CASCADE")
        self.apply("cascade")
        assert self.sql("SELECT to_regnamespace('studio2')") == [[None]]
        self.change("create database", 'CREATE DATABASE "invoice_test"', "invoice_test")
        self.change("rename database", 'RENAME TO "invoice_archive"', "invoice_test", "invoice_archive")
        assert self.sql("SELECT datname FROM pg_database WHERE datname='invoice_archive'") == [["invoice_archive"]]
        self.change("drop database", 'DROP DATABASE "invoice_archive"', "invoice_archive")
        self.form("drop database", "workbench")
        self.key("Return", "ctrl")
        time.sleep(.3)
        self.snap("connected-db-guard")
        self.key("Escape")
        self.command("jobs and diagnostics")
        self.click(952, 735)
        report = self.run("wl-paste", "-n")
        assert "Review SQL · Rejected" in report, report
        self.key("Escape")
        print("Server activity, connection info, schema evidence and nontransactional database changes passed", flush=True)

    def exercise(self):
        self.setup(*self.endpoint)
        self.start("--connection", "Workshop")
        history = []
        if self.case in ("all", "design"):
            self.design()
        if self.pg and self.case in ("all", "namespaces"):
            self.namespaces()
        if self.case in ("all", "expression"):
            history = self.expression()
            print("Reviewed expression and stored default agree; original session mode preserved", flush=True)
        if self.case in ("all", "safety"):
            self.safety()
        else:
            self.quit()
        private = json.dumps(self.data("state")) + json.dumps(self.data()) + self.log.read_text()
        assert [item["sql"] for item in self.data("state").get("history", [])] == history
        assert "O'Brien" not in private and "CREATE TABLE" not in private and "pg_stat_activity" not in private
        assert "C:\\\\data" not in private and "C:\\data" not in private


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=["sqlite", "postgres"], required=True)
    parser.add_argument("--case", choices=["all", "design", "safety", "namespaces", "expression"], default="all")
    opts = parser.parse_args()
    Driver.case = opts.case
    if opts.engine == "sqlite":
        assert opts.case != "namespaces"
        grid["run"](Driver)
    else:
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
