#!/usr/bin/env python3
"""Drive completion with real keyboard and pointer input on disposable databases."""
import argparse
from pathlib import Path
import runpy
import time

access = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
grid, desktop, wait = access["grid"], access["desktop"], access["wait"]


class Driver(access["Driver"]):
    case = ""
    endpoint = ()

    def snap(self, name):
        return desktop["Driver"].snap(self, f"completion-{self.case}-{name}")

    def shown(self):
        # Grid headers and the suggestion popup share their background color.
        return any(n.name == "SQL suggestions" for n in self.tree())

    def start(self, *args):
        super().start(*args)
        self.observe(*self.registry)

    def expect(self, opened):
        if opened:
            try:
                wait(self.shown, "No suggestions were shown", timeout=4)
            except AssertionError:
                self.snap("missing")
                raise
        else:
            time.sleep(.38)
            assert not self.shown(), "Unexpected completion"

    def check_text(self, value):
        self.key("a", "ctrl")
        assert self.copy() == value, repr(self.run("wl-paste", "-n"))

    def fill(self, text):
        self.key("a", "ctrl")
        self.paste(text)
        self.expect(False)

    def exercise(self):
        self.setup(*self.endpoint)
        with access["accessibility"](self.root, self.env) as self.registry:
            self.check()
        print(f"Native {self.case} SQL suggestions passed", flush=True)


class Editor(Driver):
    case = "editor"

    def check(self):
        self.sql('CREATE TABLE "客户"(id INTEGER PRIMARY KEY)')
        self.start("--connection", "Workshop")
        for action, modifiers, expected in [
            ("Return", (), "select * from cust\n"),
            ("Tab", (), 'select * from "main"."customers"'),
            ("Escape", (), "select * from cust"),
        ]:
            self.key("a", "ctrl")
            self.text("select * from cust")
            self.expect(True)
            self.key(action, *modifiers)
            self.expect(False)
            self.check_text(expected)
        self.fill("SELECT * FROM c")
        self.key("space", "ctrl")
        self.expect(True)
        self.key("Return")
        self.check_text("SELECT * FROM c\n")
        for ending, want in [("", 'select * from "main"."customers"'),
                             ("t", "select * from cust\n"), ("shift", "select * from cus\n")]:
            self.key("a", "ctrl")
            self.text("select * from cus")
            self.expect(True)
            self.key("Down")
            if ending == "t":
                self.text("t")
                self.expect(True)
            self.key("Return", *(["shift"] if ending == "shift" else []))
            self.check_text(want)
        self.fill("SELECT * FROM ")
        self.text("客")
        self.expect(True)
        self.key("Tab")
        self.check_text('SELECT * FROM "main"."客户"')
        self.fill("SELECT * FROM customers c WHERE c")
        self.text(".")
        self.expect(True)
        self.snap("alias")
        self.text("na")
        self.expect(True)
        self.key("Tab")
        self.check_text('SELECT * FROM customers c WHERE c."name"')
        for text in ["-- se", "SELECT 'se", "/* se"]:
            self.fill(text)
            self.text("l")
            self.expect(False)
            self.key("space", "ctrl")
            self.expect(False)
        self.fill("SELECT * FROM")
        self.key("space")
        self.expect(False)
        self.text("customers")
        self.expect(True)
        self.key("p", "ctrl")
        self.key("Escape")
        self.expect(False)
        self.key("space", "ctrl")
        self.expect(True)
        self.key("Return", "ctrl")
        self.history(1)
        assert not self.data("state")["history"][0].get("error")
        self.expect(False)
        self.quit()
        self.start()
        self.key("t", "ctrl")
        self.text("sel")
        self.expect(True)
        self.snap("offline")
        self.key("Tab")
        self.check_text("SELECT")
        self.quit()
        assert len(self.data("state")["history"]) == 1


class Choices(Driver):
    case = "choices"

    def check(self):
        self.sql(";".join(f"CREATE TABLE report_{i:02}(entry INTEGER)" for i in range(11)))
        self.start("--connection", "Workshop")
        self.fill("SELECT * FROM rep")
        self.key("a", "ctrl")
        self.key("space", "ctrl")
        self.expect(False)
        self.key("End")
        self.key("space", "ctrl")
        self.expect(True)
        for _ in range(8):
            self.key("Down")
        self.expect(True)
        self.snap("second-page")
        self.key("Return")
        self.check_text('SELECT * FROM "main"."report_07"')
        self.fill("SELECT * FROM rep")
        self.key("space", "ctrl")
        self.expect(True)
        self.key("Up")
        self.key("Tab")
        self.check_text('SELECT * FROM "main"."report_10"')
        self.fill("SELECT * FROM customers c WHERE c.")
        self.key("space", "ctrl")
        self.expect(True)
        # The fourth item is `name`. The click should also restore keyboard
        # focus, so the next character goes into the same editor.
        x, y, w, h = self.find("SQL suggestions").bounds()
        self.click(x + w // 2, y + 106)
        self.expect(False)
        self.text(" = 'River'")
        self.check_text('SELECT * FROM customers c WHERE c."name" = \'River\'')
        self.fill("SELECT * FROM rep")
        self.key("space", "ctrl")
        self.expect(True)
        x, y, _, _ = self.find("SQL editor", access["Atspi"].Role.ENTRY).bounds()
        self.click(x + 108, y + 22)
        self.expect(False)
        self.check_text("SELECT * FROM rep")
        self.quit()
        assert not self.data("state").get("history")


class Transaction(Driver):
    case = "transaction"

    def session(self):
        row, = self.sql("""SELECT pid, state, query, xact_start::text FROM pg_catalog.pg_stat_activity
                           WHERE datname=current_database() AND pid<>pg_backend_pid()
                           AND backend_type='client backend'""")
        return row

    def check(self):
        self.sql('CREATE SCHEMA "Sales Archive"; CREATE TABLE "Sales Archive".customers (archive_id int)')
        self.start("--connection", "Workshop")
        for alias, col in [("r", "archive_id"), ("c", "active")]:
            query = f'SELECT * FROM customers c JOIN "Sales Archive".customers r ON true WHERE {alias}.'
            self.fill(query)
            self.key("space", "ctrl")
            self.expect(True)
            if alias == "r":
                self.snap("cross-schema")
            self.key("Tab")
            self.check_text(f'{query}"{col}"')
        self.fill("SELECT * FROM customers c WHERE c.")
        self.key("space", "ctrl")
        self.expect(True)
        self.key("Escape")
        self.fill("BEGIN")
        self.key("Return", "ctrl")
        self.history(1)
        before = self.session()
        assert before[1] == "idle in transaction", before
        self.key("a", "ctrl")
        self.text("sel")
        self.expect(True)
        self.key("Tab")
        self.check_text("SELECT")
        self.fill("SELECT * FROM cust")
        self.key("space", "ctrl")
        self.expect(False)
        self.snap("active")
        assert self.session() == before, "Completion issued SQL inside a caller transaction"
        self.fill("ROLLBACK")
        self.key("Return", "ctrl")
        self.history(2)
        assert self.session()[1] == "idle"
        self.fill("SELECT * FROM public.cust")
        self.command("refresh sql suggestions")
        self.expect(True)
        self.key("Tab")
        self.check_text('SELECT * FROM public."customers"')
        self.quit()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["all", "editor", "choices", "transaction"], default="all")
    args = parser.parse_args()
    for case in [Editor, Choices]:
        if args.case in ("all", case.case):
            grid["run"](case)
    if args.case in ("all", "transaction"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Transaction.endpoint = db
            grid["run"](Transaction)
