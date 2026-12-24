#!/usr/bin/env python3
"""Native PostgreSQL row evidence, guarded Apply and restart behavior."""
import argparse
import json
from pathlib import Path
import runpy
import time

tx = runpy.run_path(str(Path(__file__).with_name("transaction-tests.py")))
grid, desktop, wait = tx["grid"], tx["desktop"], tx["wait"]


class Driver(tx["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "pg-edits-" + name)

    def phase(self, phase, count=1):
        wait(lambda: len(self.batches()) == count and self.batches()[-1]["phase"] == phase,
             f"Missing {phase} evidence")
        return json.loads(self.batches()[-1]["changes"])

    def rows(self):
        return self.sql("SELECT tenant,code,encode(marker,'hex'),memo,flag FROM orders ORDER BY tenant,code")

    def field(self, row, text):
        self.click(395, 220 + 94 * row)
        self.key("a", "ctrl")
        self.text(text)

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE orders(tenant int NOT NULL, code char(5) NOT NULL, marker bytea,
                    memo text, flag boolean DEFAULT TRUE, PRIMARY KEY(tenant,code) INCLUDE (memo));
                    INSERT INTO orders VALUES(1,'ABC',decode('00ff','hex'),'text',true),
                    (2,'ABC',NULL,'second',false),(1,'DEF',NULL,'third',false)""")
        self.check()
        self.quit()
        print(self.__class__.__name__ + ": verified native PostgreSQL edits", flush=True)

    def orders(self):
        self.click(84, 349)
        wait(lambda: self.data().get("workspaces") and
             self.data()["workspaces"][0]["view"]["tables"], "Explorer did not open orders")
        self.key("Home", "ctrl")
        assert self.copy() == "1"

    def enter(self, memo):
        self.command("edit row")
        self.field(3, memo)
        self.key("Return", "ctrl")


class Typed(Driver):
    def check(self):
        query = self.root / "typed.sql"
        query.write_text("SELECT tenant, code, marker, memo, flag FROM orders ORDER BY tenant,code")
        self.start("--connection", "Workshop", "--query", query)
        self.history(1)
        initial = self.rows()
        assert initial[0] == ["1", "ABC  ", "00ff", "text", "t"]
        self.command("run for editing")
        self.history(2)
        self.key("F6")
        self.command("edit row")
        self.field(2, "fa0")
        self.key("Return", "ctrl")
        self.snap("invalid-hex")
        assert not self.batches(), "An incomplete byte reached staging"
        self.key("a", "ctrl")
        self.text("fa00ff")
        self.click(849, 467)  # SQL NULL
        self.snap("typed")
        self.key("Return", "ctrl")
        change, = self.phase("Stale")
        assert self.batches()[0]["keys"] == ["tenant", "code"]
        assert change["Update"]["original"] == [
            ["tenant", {"Text": "1"}], ["code", {"Text": "ABC  "}],
            ["marker", {"Binary": [0, 255]}], ["memo", {"Text": "text"}], ["flag", {"Text": "t"}]]
        assert change["Update"]["values"] == [["marker", {"Binary": [250, 0, 255]}], ["memo", "Null"]]
        assert self.rows() == initial
        self.review("typed")
        wait(lambda: not self.batches(), "Padded character or binary predicate did not match")
        assert self.rows() == [["1", "ABC  ", "fa00ff", None, "t"], *initial[1:]]
        assert len(self.data("state")["history"]) == 2, "Query edit replayed its SELECT"
        self.orders()
        self.command("insert row")
        self.field(0, "3")
        self.field(1, "ABC")
        self.click(914, 372)  # Hex
        self.field(2, "000001ff")
        self.click(986, 466)  # Multiline
        self.paste("Line one\nΔ, line two")
        self.snap("multiline")
        self.click(977, 734)
        self.snap("insert-draft")
        self.key("Return", "ctrl")
        insert, = self.phase("Staged")
        assert insert["Insert"]["values"] == [
            ["tenant", {"Text": "3"}], ["code", {"Text": "ABC"}], ["marker", {"Binary": [0, 0, 1, 255]}],
            ["memo", {"Text": "Line one\nΔ, line two"}]], insert
        assert len(self.rows()) == 3
        self.review("insert")
        wait(lambda: not self.batches(), "Insert did not commit")
        assert self.rows()[-1] == ["3", "ABC  ", "000001ff", "Line one\nΔ, line two", "t"]
        self.key("End", "ctrl")
        self.command("delete row")
        self.snap("delete")
        self.click(969, 734)
        delete, = self.phase("Staged")
        assert dict(delete["Delete"]["original"])["tenant"] == {"Text": "3"}
        assert len(self.rows()) == 4
        self.command("review changes")
        self.click(835, 147)  # Jump
        cells = self.copy().split("\t")
        assert len(cells) == 5 and cells[:3] == ["3", "ABC", "0x000001ff"], cells
        self.command("review changes")
        self.click(1016, 147)
        wait(lambda: not self.batches(), "Undo retained a deletion")
        assert len(self.rows()) == 4
        self.command("delete row")
        self.click(969, 734)
        self.phase("Staged")
        self.review("delete")
        wait(lambda: not self.batches(), "Deletion did not commit")
        assert self.rows() == [["1", "ABC  ", "fa00ff", None, "t"], *initial[1:]]


class Safety(Driver):
    def check(self):
        self.sql("""CREATE FUNCTION delay_update() RETURNS trigger LANGUAGE plpgsql AS $f$
                    BEGIN IF NEW.memo='wait here' THEN PERFORM pg_sleep(30); END IF; RETURN NEW; END $f$;
                    CREATE TRIGGER delay_update BEFORE UPDATE ON orders FOR EACH ROW EXECUTE FUNCTION delay_update()""")
        self.start("--connection", "Workshop")
        initial = self.rows()
        self.orders()
        self.enter("wait here")
        self.phase("Staged")
        self.review("slow")
        self.phase("ApplyStarted")
        sleepers = "SELECT pid FROM pg_stat_activity WHERE wait_event='PgSleep' AND query LIKE 'UPDATE %'"
        wait(lambda: self.sql(sleepers), "The update never reached the disposable trigger")
        self.key("Escape")
        wait(lambda: not self.sql(sleepers), "Cancellation did not interrupt the backend")
        self.phase("RolledBack")
        assert self.rows() == initial
        assert "Apply edits · Rolled back" in self.diagnostics()
        self.snap("cancelled")
        self.command("refresh table")
        time.sleep(.4)
        self.key("Home", "ctrl")
        self.enter("discard this")
        self.phase("Staged", 2)
        self.sql("ALTER TABLE orders ADD COLUMN more int")
        self.review("definition-changed")
        self.phase("Staged", 2)
        assert "Apply edits · Rejected · Not submitted" in self.diagnostics()
        assert self.rows() == initial
        self.confirm_quit("discard", discard=True)
        assert not self.batches(), "Discard left a staged or rolled-back batch on disk"
        assert "discard this" not in (self.state / "session.json").read_text()
        self.start("--connection", "Workshop")
        assert self.rows() == initial
        self.snap("reopen")
        self.click(720, 513)  # Open without filter, after the schema change
        wait(lambda: self.layout()["column_count"] == 6, "The changed table was not reverified")
        self.key("Home", "ctrl")
        assert self.copy() == "1"
        assert not self.batches()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=("typed", "safety", "all"), default="all")
    args = parser.parse_args()
    for name, cls in (("typed", Typed), ("safety", Safety)):
        if args.case in (name, "all"):
            with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
                cls.endpoint = db
                grid["run"](cls)
