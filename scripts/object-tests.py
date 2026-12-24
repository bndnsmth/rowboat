#!/usr/bin/env python3
"""Exercise the real Explorer and reviewed PostgreSQL changes through Wayland."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]
ctl = desktop["CTL"]


class Driver(grid["GridDriver"]):
    endpoint = ()
    case = "all"

    def snap(self, name):
        return desktop["Driver"].snap(self, f"pg-object-{name}")

    def copied(self):
        self.key("a", "ctrl")
        return self.copy()

    def edit(self, replacement=None):
        self.click(1124, 734)
        if replacement is not None:
            self.key("a", "ctrl")
            self.paste(replacement)

    def review_sql(self, name):
        self.key("Return", "ctrl")
        time.sleep(.32)
        self.snap(name + "-review")
        return self.copied()

    def apply(self, name, result="Committed"):
        self.click(1077, 733)
        time.sleep(.45)
        self.snap(name + "-outcome")
        report = self.copied()
        assert result in report, report
        self.key("Escape")
        return report

    def functions(self):
        self.snap("catalog")
        self.click(74, 484)
        time.sleep(.35)
        self.snap("expanded")
        self.click(94, 242)
        self.text("n integer")
        self.snap("filtered")
        self.key("Return")
        time.sleep(.32)
        self.snap("function")
        definition = self.copied()
        assert "net_price(n integer)" in definition and "IMMUTABLE" in definition, definition
        self.click(294, 144)
        evidence = json.loads(self.copied())
        assert evidence["identity"]["signature"] == "n integer"
        self.edit("SELECT n + 6")
        self.snap("draft")
        sql = self.review_sql("function")
        assert "SELECT n + 6" in sql and "IMMUTABLE" in sql, sql
        assert self.sql("SELECT net_price(4)") == [["5"]], "Review ran the patch"
        self.sql("COMMENT ON FUNCTION net_price(integer) IS 'other session'")
        self.apply("stale", "Review expired")
        assert self.sql("SELECT net_price(4)") == [["5"]]
        self.edit("SELECT n + 6")
        assert self.review_sql("repeat") == sql
        self.apply("function")
        assert self.sql("""SELECT net_price(4),net_price('hello'::text),
                        obj_description('net_price(integer)'::regprocedure,'pg_proc')""") == [["10", "hello", "other session"]]
        self.edit()
        self.click(218, 145)
        self.key("a", "ctrl")
        self.paste("Customer's net amount")
        self.snap("comment")
        sql = self.review_sql("comment")
        assert "COMMENT ON FUNCTION" in sql and "Customer''s net amount" in sql, sql
        self.apply("comment")
        assert self.sql("SELECT obj_description('net_price(integer)'::regprocedure,'pg_proc')") == [["Customer's net amount"]]
        self.key("Escape")
        self.click(83, 241)
        self.key("a", "ctrl")
        self.key("BackSpace")

    def objects(self, kind, screenshot):
        self.command("database objects")
        time.sleep(.3)
        self.snap(screenshot + "-list")
        if kind:
            self.click(kind, 144)
            time.sleep(.3)
        self.snap(screenshot + "-choose")
        self.click(288, 235)
        time.sleep(.3)
        self.snap(screenshot + "-definition")

    def views(self):
        self.objects(None, "view")
        assert "active_accounts" in self.copied()
        self.edit("SELECT id, name FROM public.customers WHERE id >= 2")
        sql = self.review_sql("view")
        assert "CREATE OR REPLACE VIEW" in sql and "security_barrier" in sql, sql
        self.apply("view")
        assert self.sql("SELECT count(*) FROM active_accounts") == [["2"]]
        self.key("Escape")
        self.objects(249, "materialized")
        assert "totals" in self.copied()
        self.edit()
        self.snap("refresh")
        self.click(318, 144)
        self.key("a", "ctrl")
        self.paste("SELECT id, upper(name) AS label FROM public.customers")
        sql = self.review_sql("rebuild")
        for expected in ["DROP MATERIALIZED VIEW", "CREATE MATERIALIZED VIEW", "COMMENT ON COLUMN",
                         "COMMENT ON INDEX", "CREATE UNIQUE INDEX", "fillfactor"]:
            assert expected in sql, sql
        original = self.sql("SELECT 'totals'::regclass::oid")
        assert self.sql("SELECT label FROM totals WHERE id=1") == [["North Star"]]
        self.apply("rebuild")
        assert self.sql("SELECT 'totals'::regclass::oid") != original
        assert self.sql("""SELECT label,obj_description('totals'::regclass,'pg_class'),
                     col_description('totals'::regclass,2),obj_description('by_id'::regclass,'pg_class'),
                     (SELECT reloptions FROM pg_class WHERE oid='totals'::regclass)
                     FROM totals WHERE id=1""") == [["NORTH STAR", "report", "name", "lookup", "{fillfactor=80}"]]
        self.edit()
        self.click(318, 145)
        self.key("a", "ctrl")
        self.paste("SELECT 1, 'x'::text FROM public.customers")
        assert "DROP MATERIALIZED VIEW" in self.review_sql("duplicate")
        report = self.apply("duplicate", "Rolled back")
        assert "Failed at step" in report and self.sql("SELECT label FROM totals WHERE id=1") == [["NORTH STAR"]]
        # A visible Query tab still has to reject an inadmissible draft.
        self.edit()
        self.click(318, 144)
        self.key("a", "ctrl")
        self.paste("SELECT 1; DROP TABLE customers")
        self.key("Return", "ctrl")
        time.sleep(.4)
        self.snap("invalid")
        self.key("Escape")
        self.command("jobs and diagnostics")
        self.click(952, 735)
        diag = self.run("wl-paste", "-n")
        assert "Review SQL · Stopped" in diag or "Review SQL · Rejected" in diag, diag
        assert "Apply reviewed change · Rolled back" in diag and "Apply reviewed change · Committed" in diag, diag
        self.key("Escape")

        # A dependency created after a valid review must invalidate Apply.
        self.objects(249, "before-dependency")
        oid = self.sql("SELECT 'totals'::regclass::oid")
        self.edit()
        self.click(318, 144)
        assert "DROP MATERIALIZED VIEW" in self.review_sql("before-dependency")
        self.sql("CREATE VIEW dependent AS SELECT id FROM totals")
        self.apply("dependency-stale", "Review expired")
        assert self.sql("SELECT 'totals'::regclass::oid") == oid
        self.key("Escape")
        self.objects(249, "dependency")
        self.click(294, 144)
        evidence = json.loads(self.copied())
        assert evidence["catalog"]["dependencies"], evidence
        self.edit()
        # Query is unavailable. Clicking the former tab must leave Refresh
        # selected; even an explicit typed patch must be refused.
        self.click(318, 144)
        self.snap("blocked")
        sql = self.review_sql("refresh-only")
        assert sql.strip() == 'REFRESH MATERIALIZED VIEW "public"."totals" WITH DATA;', sql
        self.key("Escape")
        self.key("Escape")
        patch = self.root / "replacement.json"
        patch.write_text(json.dumps({"MaterializedQuery": {"query": "SELECT id,name FROM public.customers"}}))
        result = sp.run([ctl, "--connection", "Workshop", "object-review", "materialized-view", "totals",
                         "--schema", "public", "--patch", patch], capture_output=True, env=self.env, timeout=10)
        assert result.returncode == 1 and not result.stdout and b"blocked by dependencies" in result.stderr, result
        assert self.sql("SELECT 'totals'::regclass::oid") == oid
        assert self.sql("SELECT count(*) FROM dependent") == [["3"]]

    def expanded(self):
        self.objects(562, "sequence")
        assert "CREATE SEQUENCE" in self.copied()
        self.edit()
        self.text("7")
        self.snap("options")
        assert "INCREMENT BY 7" in self.review_sql("sequence")
        self.apply("sequence")
        assert self.sql("SELECT seqincrement FROM pg_sequence WHERE seqrelid='invoice_no'::regclass") == [["7"]]
        self.key("Escape")
        self.sql("""CREATE TABLE vendors(id integer);
                    CREATE TRIGGER stamp BEFORE UPDATE ON vendors FOR EACH ROW EXECUTE FUNCTION touch_record()""")
        self.objects(489, "trigger")
        assert "TRIGGER" in self.copied()
        self.edit()
        self.snap("mode")
        self.click(245, 213)
        assert '"public"."customers" DISABLE TRIGGER "stamp"' in self.review_sql("trigger")
        self.apply("trigger")
        assert self.sql("""SELECT tgrelid::regclass,tgenabled FROM pg_trigger
                           WHERE tgname='stamp' ORDER BY 1::text,tgrelid::regclass::text""") == [["customers","D"],["vendors","O"]]
        self.key("Escape")
        self.objects(402, "procedure")
        assert "PROCEDURE" in self.copied()
        self.key("Escape")
        assert self.name() == "North Star", "Inspection invoked a procedure"
        self.sql("""DO $many$ BEGIN FOR i IN 1..230 LOOP
                 EXECUTE format('CREATE TABLE example_%s(i int)',lpad(i::text,3,'0')); END LOOP; END $many$""")
        self.command("refresh catalog")
        time.sleep(.5)
        self.command("search explorer")
        self.text("example_")
        self.key("End")
        self.snap("page2")
        self.key("Return", "alt")
        time.sleep(.55)
        self.snap("preview")
        wait(lambda: self.layout()["table"]["name"] == "example_230", "Keyboard jump did not open the last table")

    def safety(self):
        self.sql("ALTER TABLE customers ENABLE TRIGGER stamp")
        self.objects(512, "cancel")
        self.edit()
        self.click(245, 213)
        assert '"public"."customers" DISABLE TRIGGER' in self.review_sql("cancel")
        blocker = sp.Popen([ctl, "--connection", "Workshop", "query", "--sql",
                            "BEGIN; LOCK TABLE customers IN SHARE MODE; SELECT pg_sleep(40);"],
                           env=self.env, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            def active(condition):
                return self.sql("SELECT pid FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND " + condition)
            wait(lambda: active("wait_event='PgSleep'"), "Missing table lock")
            self.click(1077, 733)
            wait(lambda: active("wait_event_type='Lock' AND query LIKE 'ALTER TABLE%'"), "Apply never waited for lock")
            self.key("Escape")
            wait(lambda: not active("wait_event_type='Lock'"), "Cancellation did not interrupt Apply")
            time.sleep(.4)
            self.snap("cancelled")
            report = self.copied()
            assert "Rolled back" in report and "Failed at step 1" in report, report
        finally:
            grid["stop"](blocker)
        assert self.sql("SELECT tgenabled FROM pg_trigger WHERE tgname='stamp' AND tgrelid='customers'::regclass") == [["O"]]
        self.key("Escape")
        self.key("Escape")
        self.quit()
        state = self.data("state")
        state["connections"][0]["read_only"] = True
        (self.state / "state.json").write_text(json.dumps(state))
        self.start("--connection", "Workshop")
        self.objects(344, "readonly")
        before = self.copied()
        assert "FUNCTION" in before, before
        self.click(1137, 735)
        assert self.run("wl-paste", "-n") == before, "Read-only inspection offered a mutation"
        self.key("Escape")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""
          CREATE FUNCTION net_price(n integer) RETURNS integer LANGUAGE sql IMMUTABLE AS $f$SELECT n + 1$f$;
          CREATE FUNCTION net_price(n text) RETURNS text LANGUAGE sql IMMUTABLE AS $f$SELECT n$f$;
          CREATE FUNCTION touch_record() RETURNS trigger LANGUAGE plpgsql AS $f$BEGIN RETURN NEW; END$f$;
          CREATE TRIGGER stamp BEFORE UPDATE ON customers FOR EACH ROW EXECUTE FUNCTION touch_record();
          CREATE PROCEDURE reset_names() LANGUAGE sql AS $p$UPDATE customers SET name='Anonymous'$p$;
          CREATE SEQUENCE invoice_no;
          CREATE VIEW active_accounts WITH (security_barrier=true) AS SELECT id,name FROM customers;
          CREATE MATERIALIZED VIEW totals WITH (fillfactor=80) AS SELECT id,name AS label FROM customers;
          CREATE UNIQUE INDEX by_id ON totals(id);
          COMMENT ON MATERIALIZED VIEW totals IS 'report';
          COMMENT ON COLUMN totals.label IS 'name';
          COMMENT ON INDEX by_id IS 'lookup';
        """)
        self.start("--connection", "Workshop")
        for case in ["functions", "views", "expanded", "safety"]:
            if self.case in ("all", case):
                getattr(self, case)()
                print("Native PostgreSQL object checks passed:", case, flush=True)
        self.quit()
        assert not self.data("state").get("history")
        assert "SELECT n + 6" not in json.dumps(self.data()) + self.log.read_text()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["functions", "views", "expanded", "safety", "all"], default="all")
    Driver.case = parser.parse_args().case
    with grid["edit"]["fixtures"]["postgres"]() as db:
        Driver.endpoint = db
        grid["run"](Driver)
