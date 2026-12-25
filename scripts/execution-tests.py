#!/usr/bin/env python3
"""Native SQL execution scopes and undo using only isolated fixtures."""
from pathlib import Path
import runpy

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]
stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
Atspi = stream["Atspi"]


class Driver(grid["GridDriver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"execution-{name}")

    def submit(self, expected, *mods):
        count = len(self.data("state").get("history", []))
        self.key("Return", "ctrl", *mods)
        self.history(count + 1)
        item = self.data("state")["history"][-1]
        assert item["sql"] == expected, item
        return item

    def guard(self):
        assert self.sql("SELECT count(*) FROM sentinel") == [["0"]], "Adjacent INSERT ran"

    def select_back(self, n):
        self.run("wtype", "-M", "shift", "-s", "80", *["-k", "Left", "-s", "50"] * n,
                 "-m", "shift")

    def exercise(self):
        self.setup()
        self.sql("CREATE TABLE sentinel(id INTEGER PRIMARY KEY)")
        self.start("--connection", "Workshop")
        draft = "SELECT 'λ';\nINSERT INTO sentinel VALUES (1);\nSELECT 42;"
        self.paste(draft)
        for direction, edge in (("Up", "End"), ("Down", "Home")):
            self.key(edge, "ctrl")
            for _ in range(2):
                self.key(direction, "shift")
            assert self.copy() != draft, "Reached the edge before the last arrow"
            self.key(direction, "shift")
            assert self.copy() == draft, "Missed part of the first or last line"
            self.snap("select-" + direction.lower())
        assert not self.data("state").get("history")
        self.key("Home", "ctrl")
        self.key("Down")
        self.key("End", "ctrl", "shift")
        self.key("slash", "ctrl")
        commented = "-- INSERT INTO sentinel VALUES (1);\n-- SELECT 42;"
        actual = self.copy()
        assert actual == commented, repr(actual)
        self.submit(commented)
        self.guard()
        self.key("a", "ctrl")
        self.paste("INSERT INTO sentinel VALUES (2); SELECT 'λ'; SELECT 123;")
        self.select_back(len("SELECT 123;"))
        self.key("slash", "ctrl")
        assert self.copy().startswith("-- INSERT")
        self.key("slash", "ctrl")
        assert self.copy() == "SELECT 123;"
        self.snap("selection")
        self.submit("SELECT 123;")
        self.guard()
        self.key("a", "ctrl")
        self.paste("-- 🛶\nSELECT 'ä'; SELECT 42; INSERT INTO sentinel VALUES(3);")
        self.key("Home")
        self.run("wtype", *["-k", "Right", "-s", "34"] * len("SELECT 'ä'; SELECT "))
        self.key("slash", "ctrl")
        self.key("z", "ctrl")
        self.submit("SELECT 42;")
        self.guard()
        self.key("a", "ctrl")
        self.paste("-- こんにちは\n  select   'é' as value;\nSELECT 42")
        self.key("Home", "ctrl")
        self.key("Down")
        self.key("Down", "shift")
        self.key("f", "ctrl", "shift")
        assert self.copy() == "  select 'é' as value;\n"
        self.key("z", "ctrl")
        assert self.copy() == "  select   'é' as value;\n"
        self.submit("  select   'é' as value;\n")
        self.guard()
        # A result-focused Format edits the active SQL selection and keeps
        # the grid focused. Run remains bound to the editor.
        count = len(self.data("state")["history"])
        self.key("F6")
        self.key("Home", "ctrl")
        assert self.copy() == "é"
        self.key("f", "ctrl", "shift")
        self.key("Return", "ctrl")
        assert self.copy() == "é"
        self.snap("format-from-grid")
        self.key("F6")
        assert self.copy() == "  select 'é' as value;\n"
        self.key("z", "ctrl")
        assert self.copy() == "  select   'é' as value;\n"
        self.history(count)
        self.guard()
        self.quit()
        print("Native SQL: selected comments, partial-line toggles, Undo, editor and grid formatting and adjacent write guards passed")


class Boundaries(stream["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, f"execution-scope-{name}")

    def exercise(self):
        self.setup()
        self.run("swaymsg", "output", "*", "mode", "960x640")
        with self.window():
            create = "CREATE TABLE trigger (id INTEGER PRIMARY KEY);"
            insert = "INSERT INTO trigger VALUES (734);"
            self.editor(f"{create}\n{insert}")
            self.key("Home", "ctrl")
            self.command("select current statement")
            assert self.copy() == create
            self.key("Return", "ctrl")
            assert self.entry(1)["sql"] == create
            assert self.sql("SELECT count(*) FROM trigger") == [["0"]]
            trigger = ("CREATE TEMP TRIGGER capture AFTER INSERT ON trigger BEGIN\n"
                       "  SELECT CASE WHEN new.id > 0 THEN ';' ELSE 'END' END;\n"
                       "  SELECT 2; /* ; END; */ END;")
            self.editor(f"{trigger}\n{insert}")
            self.key("Home", "ctrl")
            self.key("Down")
            self.key("Return", "ctrl")
            result = self.entry(2)
            assert result["sql"] == trigger and not result.get("error"), result
            self.editor(f"{insert}\nSELECT '東京' AS city, 'unfinished")
            self.key("Home", "ctrl")
            self.key("Return", "ctrl")
            self.find("Locate issue", Atspi.Role.PUSH_BUTTON).press()
            self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.snap("issue")
            self.key("End", "shift")
            assert self.copy() == "'unfinished"
            # The explicit batch bypasses Current's statement parser, but a
            # broken literal still fails expansion before the initial INSERT.
            self.key("Return", "ctrl", "shift")
            self.find("Query parameters", Atspi.Role.DIALOG)
            self.find("Unterminated SQL quote")
            self.key("Escape")
            self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            assert self.copy() == "'unfinished"
            self.history(2)
            assert self.sql("SELECT count(*) FROM trigger") == [["0"]]
            self.paste("42")
            self.key("Return", "ctrl")
            assert self.entry(3)["sql"] == "SELECT '東京' AS city, 42"
            assert self.first_cell() == "東京"
            assert not any(n.name == "Locate issue" for n in self.tree())
            assert self.sql("SELECT count(*) FROM trigger") == [["0"]]
        print("SQLite: trigger identifier, whole trigger, Locate issue, exact Unicode caret and zero adjacent writes passed")


class PostgreSQL(Boundaries):
    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE SEQUENCE execution_counter")
        adjacent = "SELECT nextval('execution_counter');"
        quoted = "SELECT E'first' -- path \\marker\n'second\\'; still quoted' AS value;"
        failure = "SELECT '雪λ🙂' AS city, missing_column FROM customers;"
        with self.window(close_action="Confirm close"):
            self.editor(f"{adjacent}\n{quoted}\n{adjacent}")
            self.key("Home", "ctrl")
            self.key("Down")
            self.key("Down")
            self.key("Return", "ctrl")
            entry = self.entry(1)
            assert entry["sql"] == quoted and not entry.get("error"), entry
            assert self.first_cell() == "firstsecond'; still quoted"
            self.editor(f"{adjacent}\n{failure}\n{adjacent}")
            self.key("Home", "ctrl")
            self.key("Down")
            self.key("Return", "ctrl")
            entry = self.entry(2)
            assert entry["sql"] == failure and entry.get("error"), entry
            self.find("Go to error", Atspi.Role.PUSH_BUTTON).press()
            self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.snap("pg-error")
            self.key("End", "shift")
            assert self.copy() == "missing_column FROM customers;"
            self.paste("id FROM customers ORDER BY id LIMIT 1;")
            assert not any(n.name == "Go to error" for n in self.tree())
            # Immediately after a terminator, Current belongs to the next
            # statement. Move back inside the SELECT we just corrected.
            self.key("Left")
            self.key("Return", "ctrl")
            entry = self.entry(3)
            assert entry["sql"] == failure.replace("missing_column FROM customers", "id FROM customers ORDER BY id LIMIT 1"), entry
            assert not entry.get("error") and self.first_cell() == "雪λ🙂"
            self.editor(f"{adjacent}\nSELECT :name::text, missing_column;")
            self.key("Return", "ctrl")
            self.find("Value for :name", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            self.paste("private-parameter")
            self.find("Run current statement", Atspi.Role.PUSH_BUTTON).press()
            entry = self.entry(4)
            assert entry["sql"] == "SELECT :name::text, missing_column;" and entry.get("error")
            self.find("Query failed")
            assert not any(n.name == "Go to error" for n in self.tree())
            self.editor(f"{adjacent}\nSELECT '雪', $tag$body;")
            self.key("Home", "ctrl")
            self.key("Return", "ctrl")
            self.find("Locate issue", Atspi.Role.PUSH_BUTTON).press()
            self.key("End", "shift")
            assert self.copy() == "$tag$body;"
            self.snap("pg-local")
            self.history(4)
            calls = self.sql("SELECT is_called::int FROM execution_counter")
            assert calls == [["0"]], calls
        for name in ("state.json", "session.json"):
            assert "private-parameter" not in (self.state / name).read_text()
        print("PostgreSQL: continued E-string, Unicode server and local offsets, changed SQL, parameter rewrite and zero adjacent calls passed")


if __name__ == "__main__":
    grid["run"](Driver)
    grid["run"](Boundaries)
    with grid["edit"]["fixtures"]["postgres"]() as db:
        PostgreSQL.endpoint = db
        grid["run"](PostgreSQL)
