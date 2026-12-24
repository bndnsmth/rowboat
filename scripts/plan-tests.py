#!/usr/bin/env python3
"""Exercise captured EXPLAIN state with private databases and a local fake agent."""
import argparse
import json
from pathlib import Path
import runpy
import time

agents = runpy.run_path(str(Path(__file__).with_name("assistant-tests.py")))
grid, desktop, wait = agents["grid"], agents["desktop"], agents["wait"]


class Driver(agents["Driver"]):
    endpoint = ()

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return desktop["Driver"].snap(self, f"{engine}-plan-{name}")

    def replace(self, text):
        self.click(464, 181)
        self.key("a", "ctrl")
        self.paste(text)

    def confirm_modal(self, expected):
        assert self.read_editor().strip() == expected.strip()
        self.paste("never edit a report")
        assert self.read_editor().strip() == expected.strip()
        self.key("Escape")

    def from_clipboard(self):
        return self.run("wl-paste", "-n")

    def exercise(self):
        self.setup_agent(*self.endpoint, enabled=True)
        self.click(1250, 75)
        original = ("SELECT region, count(*) AS customers\n"
                    "FROM customers WHERE active AND region <> :excluded\n"
                    "GROUP BY region ORDER BY customers DESC;")
        self.replace(original)
        self.command("explain")
        self.paste("private-marker")
        self.snap("parameters")
        self.click(943, 737)
        time.sleep(.45)
        self.snap("estimate")
        assert len(self.data("state")["history"]) == 1
        self.replace("SELECT 'later editor text';")
        self.click(818 if self.pg else 963, 443)
        self.snap("statement")
        sql = self.read_editor()
        assert "private-marker" in sql and "later editor" not in sql, sql
        self.confirm_modal(sql)
        self.click(1035 if self.pg else 1199, 443)
        report = self.from_clipboard()
        native = json.loads(report)
        self.click(927 if self.pg else 1073, 443)
        self.snap("raw")
        self.confirm_modal(report)
        self.click(1202, 533)
        node = self.from_clipboard()
        assert json.loads(node) == (native[0]["Plan"] if self.pg else native[0])
        self.click(1124, 533)
        self.snap("node")
        self.confirm_modal(node)
        self.structure(415, 399, "structure")
        if self.pg:
            self.structure(1062, 671, "node-structure")
            self.postgres_plan(sql, native, original)
        self.performance()
        self.quit()
        self.private("private-marker", "First plan follow-up", "To see how customers")
        print(f"{'PostgreSQL' if self.pg else 'SQLite'}: captured plan, native evidence, structure and plan advice passed")

    def structure(self, x, y, name):
        self.run("wl-copy", "no definition copied yet")
        self.click(x, y)
        time.sleep(.35)
        self.snap(name)
        self.click(949, 734)
        ddl = self.from_clipboard()
        assert "CREATE TABLE" in ddl and "customers" in ddl and "PRIMARY KEY" in ddl, ddl
        self.key("Escape")

    def postgres_plan(self, sql, native, original):
        assert "Actual Rows" not in native[0]["Plan"] and native[0]["Plan"]["Plans"]
        self.click(321, 533)
        self.snap("folded")
        self.click(321, 533)
        self.click(1198, 443)
        self.snap("confirm")
        self.confirm_modal(sql)
        self.click(1198, 443)
        self.click(1095, 735)
        time.sleep(.45)
        self.snap("observed")
        self.click(1035, 443)
        observed = json.loads(self.from_clipboard())[0]
        assert observed["Plan"]["Actual Rows"] == 3 and "Execution Time" in observed
        assert observed["Plan"]["Actual Loops"] == 1 and "private-marker" in json.dumps(observed)
        assert len(self.data("state")["history"]) == 1
        self.replace(original)
        self.drag(704, 382, 704, 268)
        self.snap("analyze")
        self.drag(704, 268, 704, 382)
        self.replace("SELECT 'later editor text';")

    def performance(self):
        self.click(579, 399)
        self.snap("performance")
        evidence = self.read_editor()
        assert ":excluded" in evidence and "later editor text" not in evidence
        self.paste("Reviewed plan without sensitive predicates")
        self.click(1106, 734)
        first = self.request(1)
        assert self.message(first) == "Reviewed plan without sensitive predicates"
        wait(lambda: not Path(first["dir"]).exists(), "Agent did not finish")
        time.sleep(.3)
        self.snap("advice")
        self.click(933, 662)
        self.paste("First plan follow-up")
        self.key("Return", "ctrl")
        follow = self.read_editor()
        assert "First plan follow-up" in follow and "GROUP BY region" in follow
        assert self.message(first) in follow and "private-marker" not in follow
        self.click(1106, 734)
        second = self.request(2)
        assert self.message(second) == follow
        wait(lambda: not Path(second["dir"]).exists(), "Follow-up did not finish")
        time.sleep(.3)
        self.snap("follow-up")
        self.click(1250, 75)
        self.click(508, 399)
        self.snap("ask")
        self.key("Return", "ctrl")
        context = self.read_editor()
        assert ":excluded" in context and "First plan follow-up" not in context
        assert len(self.requests()) == 2
        self.key("Escape")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine in ("sqlite", "both"):
        grid["run"](Driver)
    if args.engine in ("postgres", "both"):
        with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
            Driver.endpoint = db
            grid["run"](Driver)
