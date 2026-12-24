#!/usr/bin/env python3
"""Compare two disposable PostgreSQL databases through retained native workspaces."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

schema = runpy.run_path(str(Path(__file__).with_name("schema-tests.py")))
desktop, grid, ctl = schema["desktop"], schema["grid"], schema["ctl"]
wait, stop = grid["wait"], grid["stop"]


class Driver(schema["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"pg-live-{name}")

    def target(self, statement):
        url = f"postgres://postgres@{self.endpoint[0]}/postgres?sslmode=disable"
        return json.loads(self.run(ctl, "--url", url, "query", "--sql", statement,
                                   "--format", "json-envelope"))["results"][-1]["rows"]

    def switch(self):
        self.command("switch database")
        self.text("postgres")
        self.key("Return", "alt")
        wait(lambda: len(self.data().get("workspaces", [])) == 2, "Second workspace not connected")
        time.sleep(.35)
        assert [p["database"] for p in self.data("state")["connections"]] == ["workbench", "postgres"]

    def inputs(self, padded=False):
        self.command("compare schemas")
        self.key("a", "ctrl")
        self.paste("\u2002reference " if padded else "reference")
        if padded:
            self.click(740, 252)
            self.key("a", "ctrl")
            self.paste(" public\u00a0")
        self.snap("mapping")

    def compare_live(self, name, expected, delay=.65):
        self.key("Return", "ctrl")
        time.sleep(delay)
        self.snap(name)
        text = self.copied()
        assert expected in text, (name, text[:500])
        return text

    def copy_report(self, name, reviewed, definition=False, blocked=False):
        # Blocked comparisons omit the SQL chip; definitions add both originals.
        x = (488 if blocked else 539) if definition else (273 if blocked else 324)
        self.click(x, 146)
        self.snap(name + "-report")
        preview = self.copied()
        # A missed footer click must fail even when the preview itself is JSON.
        self.run("wl-copy", "report not copied")
        self.click(310, 735)
        raw = self.run("wl-paste", "-n")
        report = json.loads(raw)
        steps = report["plan"]["statements"]
        if blocked:
            assert report["blockers"] and all(b in reviewed for b in report["blockers"])
            assert steps == []
            # Differences occupies the former SQL position. Its footer must
            # copy the current blockers, never a previous executable plan.
            self.click(110, 146)
            self.run("wl-copy", "details not copied")
            self.click(285, 735)
            assert self.run("wl-paste", "-n") == reviewed
        else:
            assert report["blockers"] == []
            assert [s["sql"] for s in steps] == [reviewed]
        if not definition:
            assert preview == raw
            return report

        assert preview.startswith("Copy report JSON includes the full comparison.")
        assert report["mapping"] == {"source": "reference", "destination": "public"}
        for side, schema in report["mapping"].items():
            snapshot = report[side]
            obj = snapshot["object"]
            assert obj["identity"]["schema"] == schema and obj["identity"]["name"] == "names"
            assert f'{side.title()}  ·  "{schema}"."names"' in preview
            evidence = snapshot["evidence"]
            assert evidence["environment"]["role"] == "postgres" and evidence["locale"]["encoding"]
            assert evidence["dependencies"] and evidence["view_dependencies"]
            assert evidence["resolution"]["operators"] and evidence["resolution"]["casts"]
            acl = obj["catalog"]["record"]["relacl"]
            if side == "source":
                assert acl is None
            else:
                assert "pg_read_all_data=r/postgres" in acl and "pg_read_all_data=r/postgres" in preview
        assert preview.count("ACL (relacl):") == 2
        if blocked:
            assert report["edit"] is None
        else:
            assert report["edit"]["original"] == report["destination"]["object"]
            assert report["edit"]["plan"] == report["plan"]
        return report

    def confirm(self, name, value="public"):
        self.click(485, 664)
        self.key("a", "ctrl")
        self.paste(value)
        self.snap(name + "-confirmed")
        self.click(1101, 735)

    def applied(self, name, expected="Committed", delay=.75):
        self.confirm(name)
        time.sleep(delay)
        self.snap(name + "-outcome")
        report = self.copied()
        assert expected in report, (name, report[:500])
        assert "Destination catalog refreshed." in report, report
        return report

    def again(self, name, expected):
        self.click(1118, 735)
        time.sleep(.75)
        self.snap(name + "-again")
        result = self.copied()
        assert expected in result, (name, result[:500])
        return result

    def close_live(self):
        self.key("Escape")
        time.sleep(.55)

    def tables(self):
        self.sql("CREATE TABLE reference.invoices(id int PRIMARY KEY, account varchar(40), memo text)")
        self.target("CREATE TABLE invoices(id int PRIMARY KEY,account varchar(40)); INSERT INTO invoices VALUES(3,'North Star')")
        self.command("refresh catalog")
        time.sleep(.4)
        self.command("open table")
        self.text("invoices")
        self.key("Return")
        time.sleep(.35)
        self.inputs(padded=True)
        sql = self.compare_live("tables", 'ALTER TABLE "public"."invoices" ADD COLUMN "memo" TEXT NULL;')
        report = self.copy_report("tables", sql)
        assert any(o["table"] == "invoices" and o["kind"] == "Column" and o["name"] == "memo"
                   and o["change"] == "Create" for o in report["objects"])
        assert not report["plan"]["statements"][0]["destructive"]
        self.click(110, 146)
        assert self.copied() == sql
        assert "DROP" not in sql and self.target("SELECT * FROM invoices") == [["3", "North Star"]]
        self.confirm("padded", " public\u00a0")
        assert self.target("SELECT * FROM invoices") == [["3", "North Star"]]
        self.confirm("bad", "Public")
        assert self.target("SELECT * FROM invoices") == [["3", "North Star"]]
        self.click(192, 146)
        self.snap("differences")
        assert "ACCESS EXCLUSIVE" in self.copied()
        self.applied("add")
        assert self.target("SELECT * FROM invoices") == [["3", "North Star", None]]
        self.again("converged", "Unchanged")
        self.close_live()
        self.snap("table-refreshed")
        self.key("Home", "ctrl")
        assert self.copy() == "3"
        self.target("ALTER TABLE invoices ADD COLUMN local_note TEXT; CREATE TABLE audit(id int PRIMARY KEY)")
        self.inputs()
        summary = self.compare_live("preserve", "Preserve")
        assert "local_note" in summary and "audit" in summary, summary
        self.click(204, 732)
        self.click(109, 433)
        sql = self.compare_live("explicit-drop", "DROP TABLE")
        assert 'DROP COLUMN "local_note"' in sql, sql
        self.applied("explicit-drop")
        assert self.target("SELECT to_regclass('public.audit')") == [[None]]
        self.close_live()
        self.sql("ALTER TABLE reference.invoices ADD COLUMN derived integer GENERATED ALWAYS AS (id+1) STORED")
        self.inputs()
        details = self.compare_live("blocked", "BLOCKED")
        self.copy_report("blocked", details, blocked=True)
        self.close_live()
        assert self.target("SELECT * FROM invoices") == [["3", "North Star", None]]
        self.sql("DROP TABLE reference.invoices")
        self.target("DROP TABLE invoices")
        self.key("w", "ctrl")
        print("Verified confirmation, additive migration, table reload, convergence, preserve/drop and blocked metadata", flush=True)

    def object_mode(self, x, y, name, extra=None):
        self.inputs()
        self.click(x, y)
        self.paste(name)
        if extra:
            self.click(764, 461)
            self.paste(extra)
        self.snap(name + "-scope")

    def objects(self):
        for n, query, threshold in [("reference", self.sql, 1), ("public", self.target, 0)]:
            query(f"""CREATE TABLE {n}.items(id integer PRIMARY KEY,body text);
                    INSERT INTO {n}.items VALUES(1,'one'),(2,'two');
                    CREATE VIEW {n}.names AS SELECT id,body FROM {n}.items WHERE id>{threshold};
                    CREATE FUNCTION {n}.bump(n integer) RETURNS integer LANGUAGE SQL AS 'SELECT n + {threshold}';
                    COMMENT ON FUNCTION {n}.bump(integer) IS 'Policy {threshold}';
                    CREATE SEQUENCE {n}.ticket INCREMENT BY {threshold + 1} CACHE {threshold + 2};
                    CREATE FUNCTION {n}.changed() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
                    CREATE TRIGGER changed BEFORE UPDATE ON {n}.items FOR EACH ROW EXECUTE FUNCTION {n}.changed();""")
        self.sql("ALTER TABLE reference.items DISABLE TRIGGER changed")
        self.target("GRANT SELECT ON public.names TO pg_read_all_data")
        self.object_mode(259, 393, "names")
        sql = self.compare_live("view", "CREATE OR REPLACE VIEW", 1.1)
        assert '"public"."items"' in sql and '"reference"."items"' not in sql, sql
        report = self.copy_report("view", sql, definition=True)
        assert self.target("SELECT id FROM names ORDER BY id") == [["1"], ["2"]]
        self.click(330, 146)
        self.snap("source-original")
        source = self.copied()
        self.click(423, 146)
        self.snap("target-original")
        destination = self.copied()
        assert "reference" in source and source != destination
        assert source == report["source"]["object"]["definition"]
        assert destination == report["destination"]["object"]["definition"]
        self.applied("view", delay=1.25)
        assert self.target("SELECT id FROM names") == [["2"]]
        self.again("view", "match")
        self.close_live()
        self.object_mode(429, 343, "bump", "n integer")
        self.compare_live("attributes", "COMMENT ON FUNCTION")
        self.applied("function-comment")
        assert self.target("SELECT obj_description('bump(integer)'::regprocedure,'pg_proc'),bump(1)") == [["Policy 1", "1"]]
        self.close_live()
        self.object_mode(644, 393, "bump", "n integer")
        self.compare_live("body", "CREATE OR REPLACE FUNCTION", 1.2)
        self.applied("function-body", delay=1.3)
        assert self.target("SELECT obj_description('bump(integer)'::regprocedure,'pg_proc'),bump(1)") == [["Policy 1", "2"]]
        self.close_live()
        self.object_mode(1080, 345, "ticket")
        self.compare_live("sequence", "ALTER SEQUENCE")
        self.applied("sequence")
        assert self.target("SELECT seqincrement,seqcache FROM pg_sequence WHERE seqrelid='ticket'::regclass") == [["2", "3"]]
        self.close_live()
        self.object_mode(857, 345, "changed", "items")
        self.compare_live("trigger", "DISABLE TRIGGER")
        self.applied("trigger")
        assert self.target("SELECT tgenabled FROM pg_trigger WHERE tgname='changed'") == [["D"]]
        self.close_live()
        self.sql("CREATE OR REPLACE VIEW reference.names AS SELECT id,upper(body) AS body FROM reference.items")
        self.object_mode(259, 393, "names")
        details = self.compare_live("unsupported", "BLOCKED", 1.25)
        self.copy_report("unsupported", details, definition=True, blocked=True)
        self.close_live()
        assert self.target("SELECT id,body FROM names ORDER BY id") == [["2", "two"]]
        print("Verified live view and routine bodies, original definitions, comment-only sync, sequence and trigger state", flush=True)

    def safety(self):
        self.sql("CREATE TABLE reference.rates(id int PRIMARY KEY, label text)")
        self.target("CREATE TABLE rates(id int PRIMARY KEY); INSERT INTO rates VALUES(1)")
        self.inputs()
        self.compare_live("source-proof", "ADD COLUMN")
        self.sql("ALTER TABLE reference.rates ADD COLUMN note text")
        self.confirm("stale-source")
        time.sleep(.6)
        self.snap("stale-source")
        assert self.target("SELECT * FROM rates") == [["1"]]
        self.compare_live("destination-proof", '"note"')
        self.target("CREATE INDEX external_idx ON rates(id)")
        self.applied("stale-destination", "Review expired")
        assert self.target("SELECT * FROM rates") == [["1"]]
        self.close_live()
        self.inputs()
        self.compare_live("lock", "ADD COLUMN")
        url = f"postgres://postgres@{self.endpoint[0]}/postgres?sslmode=disable"
        sql = "BEGIN; LOCK TABLE rates IN SHARE MODE; SELECT pg_sleep(45)"
        holder = sp.Popen([ctl, "--url", url, "query-stream", "--sql", sql],
                          env=self.env, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            wait(lambda: self.target("SELECT pid FROM pg_stat_activity WHERE wait_event='PgSleep'"), "No lock holder")
            self.confirm("cancel")
            wait(lambda: self.target("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock' AND query LIKE 'LOCK TABLE ONLY%'"),
                 "Migration did not check under lock")
            self.key("Escape")
            wait(lambda: not self.target("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock'"), "Still waiting")
            time.sleep(.45)
            self.snap("cancelled")
            report = self.copied()
            assert "cancelled" in report and "No changes submitted" in report, report
        finally:
            stop(holder)
        self.again("after-cancel", "ADD COLUMN")
        self.applied("after-cancel")
        self.close_live()
        assert self.target("SELECT * FROM rates") == [["1", None, None]]
        self.sql("ALTER TABLE reference.rates ADD COLUMN country text; CREATE UNIQUE INDEX unique_label ON reference.rates(label)")
        self.target("UPDATE rates SET label='a'; INSERT INTO rates(id,label) VALUES(2,'a')")
        self.inputs()
        plan = self.compare_live("rollback", "ADD COLUMN")
        assert "CREATE UNIQUE INDEX" in plan, plan
        report = self.applied("rollback", "Rolled back")
        assert "1 step acknowledged" in report and "Failed at step 2" in report, report
        self.close_live()
        assert self.target("SELECT * FROM rates ORDER BY id") == [["1", "a", None], ["2", "a", None]]
        self.sql("DROP TABLE reference.rates")
        self.target("DROP TABLE rates")
        print("Verified source and destination freshness, lock cancellation, reuse and atomic rollback of multiple steps", flush=True)

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE SCHEMA reference")
        self.start("--connection", "Workshop")
        self.switch()
        if self.case in ("all", "tables"):
            self.tables()
        if self.case in ("all", "safety"):
            self.safety()
        if self.case in ("all", "objects"):
            self.objects()
        self.quit()
        assert not self.data("state").get("history")
        local = self.log.read_text() + "".join(p.read_text() for p in self.state.rglob("*.json"))
        assert all(text not in local for text in ["ALTER TABLE", "CREATE FUNCTION", "SELECT n +", "CREATE VIEW"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["all", "tables", "objects", "safety"], default="all")
    Driver.case = parser.parse_args().case
    with grid["edit"]["fixtures"]["postgres"]() as db:
        Driver.endpoint = db
        grid["run"](Driver)
