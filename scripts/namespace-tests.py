#!/usr/bin/env python3
"""Verify database identity and Explorer scope in isolated native sessions."""
import argparse
import json
from pathlib import Path
import runpy
import subprocess as sp
import time
from urllib.parse import quote

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, wait, Atspi = stream["grid"], stream["wait"], stream["Atspi"]
ctl = stream["desktop"]["CTL"]
TARGET = "ledger '雪"
SCHEMA = "Été 雪"
SENTINEL = "SELECT 1/0; -- keep this draft unsubmitted"


class Driver(stream["Driver"]):
    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return stream["desktop"]["Driver"].snap(self, f"{engine}-namespace-{name}")

    def choose(self, selector, name, *, new=False):
        x, y, w, h = self.find(selector).bounds()
        assert w > 30 and h > 20
        self.click(x+w//2, y+h//2)
        self.find("Search database / schema", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        self.paste(name)
        self.find("1 of 1")
        if new:
            self.find("New workspace", Atspi.Role.PUSH_BUTTON)
            self.key("Return", "alt")
        else:
            self.key("Return")

    def row(self, columns, rows=1):
        label = "1 row" if rows == 1 else f"{rows} rows"
        self.find(f"{label}, {columns} columns", Atspi.Role.TABLE).focus()
        self.key("Home", "ctrl")
        self.key("End", "shift")
        cells = self.copy().split("\t")
        assert len(cells) == columns, cells
        return cells

    def draft(self):
        field = self.find("SQL editor", Atspi.Role.ENTRY)
        assert field.text() == SENTINEL
        # A long query may have scrolled right before this shorter replacement.
        # Check the SELECT glyphs independently of the accessible value.
        x, y, w, h = field.bounds()
        assert w >= 450 and h >= 35
        ppm = sp.check_output(["grim", "-t", "ppm", "-g", f"{x+58},{y+12} 55x23", "-"],
                              env=self.env, timeout=5)
        pixels = ppm.split(b"\n", 3)[-1]
        assert len({pixels[i:i+3] for i in range(0, len(pixels), 3)}) > 10, "Draft scrolled out of view"

    def open_witness(self, schema, cell, step):
        self.command("open table")
        self.find("Open table", Atspi.Role.DIALOG)
        self.paste(f"{schema}.witness")
        self.find(f"{schema}.witness · Table", state=Atspi.StateType.SELECTED)
        self.key("Return")
        self.find("1 row, 1 column", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
        self.key("Home", "ctrl")
        assert self.copy() == cell
        wait(lambda: self.tables() == [{"schema": schema, "name": "witness"}], "Missing kept witness")
        self.command("show sql editor")
        self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        self.history(step)

    def tables(self):
        return [t["table"] for t in self.data()["workspaces"][0]["view"].get("tables", [])]

    def qualified(self, scope, previous):
        name = f"{SCHEMA}.witness"
        # Both catalog entries have a complete, identically named primary
        # key. A fallback to the current schema would return a plausible row.
        self.key("p", "ctrl")
        self.find("Quick Open", Atspi.Role.DIALOG)
        self.paste("witness")
        self.find(f"{name} · Table")
        self.find(f"{scope}.witness · Table", state=Atspi.StateType.SELECTED)
        self.snap("ambiguous")
        self.key("Escape")
        if self.pg:  # Query details was opened from the old grid.
            self.find("2 rows, 3 columns", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
        else:
            self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        self.draft()
        self.history(1)
        for preview in (True, True, False):
            self.key("p", "ctrl")
            self.find("Quick Open", Atspi.Role.DIALOG)
            self.paste(name)
            self.find(f"{name} · Table", state=Atspi.StateType.SELECTED)
            if not preview:
                self.snap("qualified")
            self.key("Return", *(["alt"] if preview else []))
            self.find("1 row, 1 column", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
            self.find(f"Choose Explorer namespace · {scope}")
            self.key("Home", "ctrl")
            assert self.copy() == "7"

            def persisted():
                view = self.data()["workspaces"][0]["view"]
                if len(view.get("tables", [])) != 1 or view.get("preview") != (0 if preview else None):
                    return False
                return view["tables"][0]["table"] == {"schema": SCHEMA, "name": "witness"}

            wait(persisted, "Qualified preview was lost or duplicated")
            self.command("show sql editor")
            self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.draft()
            assert self.first_cell() == previous
            self.history(1)
        print(f"{scope}: duplicate bare names, qualified preview and Keep preserved the SQL draft, result, History and Explorer scope")


class SQLite(Driver):
    def exercise(self):
        self.setup()
        with self.window():
            query = f"""CREATE TABLE main.witness(id INTEGER PRIMARY KEY);
INSERT INTO main.witness VALUES(42);
ATTACH DATABASE ':memory:' AS "{SCHEMA}";
CREATE TABLE "{SCHEMA}".witness(id INTEGER PRIMARY KEY);
INSERT INTO "{SCHEMA}".witness VALUES(7);
SELECT 'main' AS origin;"""
            entry = self.run_all(query, 1)
            assert not entry.get("error"), entry
            self.find("Choose query result · 1 of 6")
            self.key("Page_Up", "alt")
            self.find("Choose query result · 6 of 6")
            self.editor(SENTINEL)
            self.qualified("main", "main")
            self.choose("Choose Explorer namespace · main", "été")
            self.find(f"Choose Explorer namespace · {SCHEMA}")
            self.find("witness")
            self.find("SQL schema: main")
            assert self.first_cell() == "main"
            self.history(1)
            self.snap("attachment")
            self.command("switch schema")
            self.find("Search database / schema", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.text("main")
            self.key("Return")
            self.find("Choose Explorer namespace · main")
            self.find("customers")
            self.draft()
            entry = self.run_all(f'SELECT (SELECT id FROM witness), (SELECT id FROM "{SCHEMA}".witness);', 2)
            assert not entry.get("error") and self.row(2) == ["42", "7"], entry
            self.choose("Choose Explorer namespace · main", "été")
            self.find(f"Choose Explorer namespace · {SCHEMA}")
            self.open_witness(SCHEMA, "7", 2)
            entry = self.run_all(f'DETACH DATABASE "{SCHEMA}"; SELECT id FROM witness;', 3)
            self.find("Choose query result · 1 of 2")
            self.key("Page_Down", "alt")
            assert not entry.get("error") and self.first_cell() == "42", entry
            self.find("Choose Explorer namespace · main")
            self.find("SQL schema: main")
            self.find("customers")
            wait(lambda: not self.tables(), "The detached namespace left its table tab in the recovery file")
            self.history(3)
            assert not self.run_all("BEGIN; UPDATE witness SET id=91", 4).get("error")
            self.open_witness("main", "91", 4)
            assert not self.run_all("ROLLBACK; SELECT id FROM witness", 5).get("error")
            self.key("Page_Down", "alt")
            assert self.first_cell() == "42"
            self.command("show database")
            self.find("1 row, 1 column", Atspi.Role.TABLE, Atspi.StateType.FOCUSED)
            self.key("Home", "ctrl")
            assert self.copy() == "42", "A table kept rolled-back rows after ROLLBACK in the editor"
            self.history(5)
        print("SQLite: searchable attachments, unqualified lookup, detached tabs and editor ROLLBACK passed")


class Postgres(Driver):
    def admin(self, db, sql):
        url = f"postgres://postgres@{self.endpoint[0]}/{quote(db, safe='')}?sslmode=disable"
        return json.loads(self.run(ctl, "--url", url, "query", "--sql", sql,
                                   "--format", "json-envelope"))["results"][-1]["rows"]

    def context(self, entry, expected, pid=None):
        query = ("SELECT current_database(),current_schema(),pg_backend_pid(),"
                 "current_setting('default_transaction_read_only'),"
                 f'(SELECT id FROM "{SCHEMA}".witness),(SELECT id FROM witness);')
        result = self.run_all(query, entry)
        assert not result.get("error"), result
        db, schema, current, readonly, witness, default = self.row(6)
        assert (db, schema, readonly, witness, default) == (expected, "public", "on", "7", "42")
        if pid is not None:
            assert pid == current, (pid, current)
        return current

    def original(self):
        self.run("swaymsg", "output", "*", "mode", "960x640")
        entry = self.run_all("SELECT current_database() AS origin,pg_backend_pid() AS pid,"
                             "v AS status FROM (VALUES ('open'),('paid')) AS t(v) ORDER BY v;", 1)
        assert not entry.get("error"), entry
        db, pid, status = self.row(3, rows=2)
        assert db == "workbench" and status == "open"
        self.key("f", "ctrl")
        self.text("paid")
        self.find("1 of 2 · Query details")
        self.editor(SENTINEL)
        db = self.find("Switch database · workbench").bounds()
        schema = self.find("Choose Explorer namespace · public").bounds()
        assert db[1] + db[3] <= schema[1], (db, schema)
        self.choose("Switch database · workbench", TARGET)
        self.find("Earlier session · workbench / public")
        self.find(f"Switch database · {TARGET}")
        self.find("Choose Explorer namespace · public")
        self.find("2 rows · Query details")
        self.find("Read only")
        self.snap("switched")
        self.draft()
        assert self.row(3, rows=2) == ["workbench", pid, "open"]
        self.command("query details")
        assert "workbench / public" in self.details()
        self.history(1)
        saved, = self.data("state")["connections"]
        assert saved["database"] == "workbench" and saved["read_only"]
        self.qualified("public", "workbench")
        self.choose("Choose Explorer namespace · public", "été")
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.find("witness")
        self.find(f"Switch database · {TARGET}")
        self.history(1)
        self.snap("schema")
        current = self.context(2, TARGET)
        assert current != pid
        return current

    def vanished(self, pid):
        # The destination is listed and then removed by the independent
        # administrator. An unsuccessful candidate must leave the old PID.
        self.command("switch database")
        self.find("gone")
        self.text("gone")
        self.find("1 of 1")
        self.snap("gone")
        self.admin("workbench", "DROP DATABASE gone")
        self.key("Return")
        self.find("Database unavailable")
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.history(2)
        self.context(3, TARGET, pid)
        self.find("Begin", Atspi.Role.PUSH_BUTTON).press()
        self.find("Commit", Atspi.Role.PUSH_BUTTON)
        for name in (f"Switch database · {TARGET}", f"Choose Explorer namespace · {SCHEMA}"):
            x, y, w, h = self.find(name).bounds()
            self.click(x+w//2, y+h//2)
            self.find("Finish the transaction first")
            assert not any(n.role == Atspi.Role.DIALOG for n in self.tree())
        self.find("Rollback", Atspi.Role.PUSH_BUTTON).press()
        self.find("Autocommit")
        self.context(4, TARGET, pid)

    def moving(self, fault, pid):
        self.run("swaymsg", "output", "*", "mode", "2120x768")
        time.sleep(.35)
        fault.hold_catalog.set()
        self.choose(f"Switch database · {TARGET}", "workbench")
        wait(fault.catalog_seen.is_set, "Candidate database never reached catalog verification")
        self.command("move to separate window")
        wait(lambda: self.windows() == 2, "Workspace failed to move")
        fault.release_catalog.set()
        self.find("Autocommit")
        self.find(f"Switch database · {TARGET}")
        self.command("move to main window")
        wait(lambda: self.windows() == 1, "Workspace failed to reattach")
        self.run("swaymsg", "output", "*", "mode", "1280x800")
        time.sleep(.35)
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.history(4)
        self.context(5, TARGET, pid)
        self.snap("retained")

    def independent(self, pid):
        self.choose(f"Switch database · {TARGET}", "workbench", new=True)
        self.find("Switch database · workbench")
        self.find("Choose Explorer namespace · public")
        self.find("Read only")
        self.history(5)
        profiles = self.data("state")["connections"]
        assert len(profiles) == 2 and len({p["id"] for p in profiles}) == 2
        assert all(p["database"] == "workbench" and p["read_only"] for p in profiles)
        entry = self.run_all("SELECT current_database(),pg_backend_pid(),"
                             "current_setting('default_transaction_read_only');", 6)
        assert not entry.get("error"), entry
        db, other, read_only = self.row(3)
        assert db == "workbench" and other != pid and read_only == "on"
        self.snap("workspace")
        self.command("switch workspace")
        self.key("Return")
        self.find(f"Switch database · {TARGET}")
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.context(7, TARGET, pid)
        self.editor(SENTINEL)
        self.open_witness(SCHEMA, "7", 7)
        self.admin(TARGET, f'DROP SCHEMA "{SCHEMA}" CASCADE')
        self.command("refresh catalog")
        self.find("Choose Explorer namespace · public")
        self.find("SQL schema: public")
        wait(lambda: not self.tables(), "Dropped schema kept its old table tab")
        self.draft()
        assert self.first_cell() == TARGET
        self.history(7)
        result = self.run_all("SELECT pg_backend_pid(),current_schema(),id FROM witness;", 8)
        assert not result.get("error") and self.row(3) == [pid, "public", "42"], result
        self.admin(TARGET, f'CREATE SCHEMA "{SCHEMA}"; CREATE TABLE "{SCHEMA}".witness(id INTEGER PRIMARY KEY);'
                           f'INSERT INTO "{SCHEMA}".witness VALUES(93)')
        self.command("refresh catalog")
        self.choose("Choose Explorer namespace · public", "été")
        self.find(f"Choose Explorer namespace · {SCHEMA}")
        self.open_witness(SCHEMA, "93", 8)
        self.admin(TARGET, f'DROP SCHEMA "{SCHEMA}" CASCADE')
        result = self.run_all("SELECT pg_backend_pid(),current_schema(),id FROM witness;", 9)
        assert not result.get("error") and self.row(3) == [pid, "public", "42"], result
        self.find("Choose Explorer namespace · public")
        wait(lambda: not self.tables(), "SQL verification kept the dropped schema's table tab")
        self.history(9)

    def exercise(self):
        self.setup(*self.endpoint)
        self.admin("workbench", f'CREATE DATABASE "{TARGET}"')
        self.admin("workbench", "CREATE DATABASE gone")
        self.admin(TARGET, 'CREATE TABLE public.witness(id INTEGER PRIMARY KEY); INSERT INTO public.witness VALUES(42);'
                           f'CREATE SCHEMA "{SCHEMA}"; CREATE TABLE "{SCHEMA}".witness(id INTEGER PRIMARY KEY);'
                           f'INSERT INTO "{SCHEMA}".witness VALUES(7)')
        fault = stream["tx"]["ReplyFault"](self.endpoint[0])
        with fault.serve() as port:
            state = self.data("state")
            state["connections"][0].update(port=port, read_only=True)
            (self.state / "state.json").write_text(json.dumps(state))
            with self.window():
                pid = self.original()
                self.vanished(pid)
                self.moving(fault, pid)
                self.independent(pid)
        for path in (self.log, self.state / "state.json", self.state / "session.json"):
            assert self.endpoint[1][:20] not in path.read_text()
        print("PostgreSQL: quoted database, read-only, earlier results, Find reset, dropped destination,"
              " transaction guard, rehosting, independent sessions and dropped-schema fallback passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine in ("sqlite", "both"):
        grid["run"](SQLite)
    if args.engine in ("postgres", "both"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Postgres.endpoint = db
            grid["run"](Postgres)
