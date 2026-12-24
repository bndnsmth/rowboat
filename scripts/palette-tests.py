#!/usr/bin/env python3
"""Verify palette focus, remapped commands and explicit export scopes on Wayland."""
import json
from pathlib import Path
import runpy

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
field, dialog, button, focused = close["field"], close["dialog"], close["button"], close["focused"]
selected = Atspi.StateType.SELECTED


class Driver(close["Driver"]):
    def snap(self, name):
        return close["stream"]["desktop"]["Driver"].snap(self, "palette-" + name)

    def palette(self, text=""):
        self.key("p", "ctrl", "alt")
        self.find("Command Palette", dialog)
        self.filter("")
        if text:
            self.paste(text)
            self.filter(text)

    def filter(self, text):
        assert self.find("Search", field, focused).text() == text

    def command(self, text):
        self.palette(text)
        self.key("Return")

    def target(self, item):
        x, y, w, h = item.bounds()
        assert x > 0 and y > 0 and w > 0 and h > 0, item
        self.click(x + w//2, y + h//2)

    def focus(self):
        self.find("customers")
        self.palette()
        # One poll can contain every key. Check the actual field value before
        # closing the palette so an omitted letter cannot pass as a fuzzy hit.
        self.run("wtype", "--", "import rows")
        wait(lambda: self.find("Search", field, focused).text() == "import rows",
             "Palette lost a character from a single burst of input")
        self.key("Escape")
        self.find("SQL editor", field, focused)
        self.run("wtype", "--", "select 123456789;")
        wait(lambda: self.find("SQL editor", field, focused).text() == "select 123456789;",
             "SQL editor lost a character from a single burst of input")
        self.editor("select 42;")
        self.key("Home")
        self.key("p", "ctrl", "shift")
        self.without("Command Palette")
        self.palette("fmt")
        self.find("Ctrl Alt F")
        self.snap("remap")
        self.key("Escape")
        self.find("SQL editor", field, focused)
        self.text("--")
        assert self.find("SQL editor", field, focused).text() == "--select 42;"
        self.editor("select   42;")
        self.key("f", "ctrl", "alt")
        formatted = self.find("SQL editor", field, focused).text()
        assert formatted == "select 42;", formatted
        self.key("p", "ctrl")
        self.find("Quick Open", dialog)
        self.paste(">thme")
        self.find("Command Palette", dialog)
        self.filter("thme")
        self.key("Return")
        self.find("Change theme", dialog)
        self.paste("dark")
        self.key("Escape")
        self.filter("thme")
        self.key("Return")
        self.find("Change theme", dialog)
        self.key("BackSpace")
        self.filter("thme")
        self.key("Escape")
        assert self.find("SQL editor", field, focused).text() == formatted
        self.palette("new tab")
        self.target(self.find("Quick Open", button))
        self.find("Quick Open", dialog)
        self.filter("")
        self.target(self.find("Commands", button))
        self.find("Command Palette", dialog)
        self.filter("")
        self.key("Escape")
        self.command("focus table explorer")
        self.find("Filter objects", field, focused)
        self.palette()
        self.target(self.find("Cancel", button))
        self.find("Filter objects", field, focused)
        self.command("show sql editor")
        self.find("SQL editor", field, focused)
        assert not self.data("state").get("history")
        print("Remapped palette and formatter, caret, Quick Open, nested Back, pointer cancel and Explorer focus passed")

    def editor_commands(self):
        first = "select   c.id from customers as c;"
        adjacent = "\nUPDATE customers SET name='never submitted';"
        self.editor(first + adjacent)
        self.key("Home", "ctrl")
        self.run("wtype", *["-k", "Right", "-s", "32"] * first.index("c.id"))
        self.palette("show table structure")
        self.find("Ctrl F12", state=selected)
        self.key("Return")
        self.find("Copy definition", button)
        self.find("metadata only")
        self.key("Escape")
        self.find("SQL editor", field, focused)
        self.text("X")
        assert self.find("SQL editor", field, focused).text() == first.replace("c.id", "Xc.id") + adjacent
        self.key("z", "ctrl")
        self.key("p", "ctrl")
        self.paste(">comment")
        self.key("Return")
        assert self.find("SQL editor", field, focused).text() == "-- " + first + adjacent
        self.key("z", "ctrl")
        self.key("Home", "ctrl")
        self.key("End", "shift")
        self.palette("fmt")
        self.find("Format selection", state=selected)
        self.key("Return")
        text = self.find("SQL editor", field, focused).text()
        assert text != first + adjacent and text.endswith(adjacent), text
        assert self.name() == "North Star" and not self.data("state").get("history")
        print("Palette definition, comment and selection formatting kept the caret and left adjacent UPDATE untouched")

    def quick(self, text):
        self.key("p", "ctrl")
        self.find("Quick Open", dialog)
        self.paste(text)
        self.filter(text)

    def snippets(self):
        self.editor("-- Draft 雪\nreplace me")
        self.key("Home", "shift")
        self.quick("test.sqlite")
        self.find("Workshop · SQLite connection · test.sqlite", state=selected)
        self.key("Return")
        self.find("SQL editor", field, focused)
        assert self.copy() == "replace me"
        self.quick("pairx")
        self.find("Field pair · pairx · Snippet", state=selected)
        self.key("Return")
        self.find("SQL editor", field, focused)
        assert self.copy() == "field"
        self.paste("数量")
        self.key("Tab")
        assert self.copy() == "customers"
        self.key("Tab", "shift")
        assert self.copy() == "数量"
        self.paste("region")
        self.key("Tab")
        self.paste("orders")
        self.key("Tab")
        self.text("17")
        expected = "-- Draft 雪\nSELECT region FROM orders WHERE region = 17;"
        assert self.find("SQL editor", field, focused).text() == expected
        self.command("change theme")
        self.find("Change theme", dialog)
        self.key("End")
        last = next(n.name for n in self.tree() if n.has(selected) and "palette" in n.name)
        self.key("Home")
        self.find("Follow system appearance", state=selected)
        self.key("End")
        self.find(last, state=selected)
        self.key("Escape")
        self.filter("change theme")
        self.key("Escape")
        assert self.find("SQL editor", field, focused).text() == expected
        self.history(0)
        print("Quick Open matched the database filename, kept the owner and selection, and navigated linked Unicode tabstops")

    def results(self):
        query = "SELECT id, name, region FROM customers ORDER BY id;"
        self.run_all(query, 1)
        self.command("focus results grid")
        assert self.copy() == "1"
        self.palette()
        self.find("Focus result grid")
        self.find("Recent")
        self.paste("switch workspace")
        self.key("Return")
        self.find("Command Palette", dialog)
        self.find("No other open workspaces")
        self.snap("disabled")
        self.key("Escape")
        self.key("Down")
        assert self.copy() == "2"
        self.command("select whole row")
        assert self.copy() == "2\tSaffron Press\tNorth"
        self.key("Down", "shift")
        rows = "2\tSaffron Press\tNorth\n3\tCobalt Studio\tEast"
        assert self.copy() == rows
        self.command("export")
        self.find("Export results", dialog)
        self.find("CSV · Loaded rows", state=selected)
        self.find("SQL inserts · Open a table")
        self.find("Rerun SELECT")
        self.snap("query")
        self.paste("SQL inserts")
        self.key("Return")
        self.find("Export results", dialog)
        self.target(self.find("Back", button))
        self.filter("export")
        self.key("Return")
        self.find("Export results", dialog)
        self.target(self.find("JSON · Loaded rows"))
        self.find("Loaded rows", button, selected)
        self.find("JSON", button, selected)
        self.find("New file path", field, focused)
        path = self.root / "loaded.json"
        self.paste(str(path))
        self.find("Selection", button).press()
        self.find("Selection", button, selected)
        self.find("JSON", button, selected)
        assert self.find("New file path", field).text() == str(path) and not path.exists()
        self.snap("selection")
        self.key("Return", "ctrl")
        wait(path.is_file, "Selection was not published")
        assert path.stat().st_mode & 0o777 == 0o600
        assert json.loads(path.read_text()) == [
            dict(id="2", name="Saffron Press", region="North"),
            dict(id="3", name="Cobalt Studio", region="East"),
        ]
        assert self.copy() == rows
        self.command("stream select to json lines")
        self.find("Rerun SELECT", button, selected)
        self.find("JSON Lines", button, selected)
        self.find("Rerun and export", button)
        self.key("Escape")
        assert self.copy() == rows
        self.key("F6")
        self.editor("UPDATE customers SET name='unsent';")
        self.command("stream select to csv")
        self.find("Command Palette", dialog)
        self.find("Query, parameters or session")
        self.key("Escape")
        self.find("SQL editor", field, focused)
        assert self.name() == "North Star" and len(self.data("state")["history"]) == 1
        print("Whole-row selection, nested format and scope choices, private JSON output and stale rerun rejection passed")

    def presets(self):
        self.table()
        self.command("export results")
        self.find("Export results", dialog)
        self.find("Entire table")
        self.snap("table")
        self.key("Down")
        self.key("Down")
        self.find("SQL inserts · Loaded rows", state=selected)
        self.key("Return")
        self.find("INSERT SQL", button, selected)
        self.find("Loaded rows", button, selected)
        self.key("Escape")
        for fmt in ["CSV", "JSON Lines", "INSERT SQL"]:
            self.command(f"Entire table → {fmt}")
            self.find("Entire table", button, selected)
            self.find(fmt, button, selected)
            self.find("New file path", field, focused)
            self.key("Escape")
        for fmt in ["CSV", "JSON Lines", "JSON array"]:
            self.command("import " + fmt)
            self.find(fmt, button, selected)
            self.find("Existing file path", field, focused)
            self.run("wtype", "--", "/tmp/rowboat-draft.csv")
            wait(lambda: self.find("Existing file path", field, focused).text() == "/tmp/rowboat-draft.csv",
                 "Import path lost a character from a single burst of input")
            self.find("Preview file", button)
            self.key("Escape")
        self.command("show sql editor")
        self.find("SQL editor", field, focused)
        self.command("save file")
        self.find("SQL file path", field, focused)
        self.key("Escape")
        self.command("save named query")
        self.find("Query name", field, focused)
        self.key("Escape")
        assert self.name() == "North Star" and len(self.data("state")["history"]) == 1
        assert not self.data("state").get("snippets")
        print("Table exports, import formats, file and saved-query destinations opened without writes")

    def scopes(self):
        sql = "SELECT 10;\nSELECT 20;"
        self.editor(sql)
        self.key("Home", "shift")
        self.palette("run")
        self.find("Run selection · Ctrl Enter", state=selected)
        self.find("Run current statement")
        for mods in [("ctrl",), ("shift",), ("alt",), ("ctrl", "shift"), ("alt", "shift")]:
            self.key("Return", *mods)
            self.filter("run")
            self.find("Run selection · Ctrl Enter", state=selected)
            self.history(1)
        self.snap("scopes")
        self.key("Return")
        assert self.entry(2)["sql"] == "SELECT 20;" and self.first_cell() == "20"
        self.key("Home", "ctrl")
        self.command("run selection")
        self.find("Select SQL to execute")
        self.filter("run selection")
        self.key("Escape")
        self.history(2)
        self.key("p", "ctrl")
        self.paste(">execute")
        self.find("Run current statement · Ctrl Enter", state=selected)
        self.key("Return")
        assert self.entry(3)["sql"] == "SELECT 10;" and self.first_cell() == "10"
        self.command("run all")
        assert self.entry(4)["sql"] == sql
        self.find("Choose query result · 1 of 2")
        assert self.first_cell() == "10"
        self.key("Page_Down", "alt")
        self.find("Choose query result · 2 of 2")
        assert self.first_cell() == "20"
        self.palette()
        assert not any(item.has(selected) and item.name.startswith("Run") for item in self.tree())
        self.key("Escape")
        self.history(4)
        assert self.name() == "North Star"
        print("Five modified Enter chords ignored; plain Enter alone ran the selected, current and full SQL exactly once")

    def duplicate_columns(self):
        self.run_all("SELECT id AS label, name AS label, region FROM customers ORDER BY id;", 5)
        self.command("columns")
        self.find("Columns", dialog)
        self.paste("hide label")
        self.find("Hide label · Column 1", state=selected)
        self.key("End")
        self.find("Hide label · Column 2", state=selected)
        self.key("Return")
        self.find("3 rows, 2 columns", Atspi.Role.TABLE, focused)
        self.key("Home", "ctrl")
        self.key("Down")
        assert self.copy() == "2"
        self.command("columns")
        self.paste("#2")
        self.find("label · #2 · Show and jump", state=selected)
        self.snap("columns")
        self.key("Return")
        self.find("3 rows, 3 columns · Row 2, column 2", Atspi.Role.TABLE, focused)
        assert self.copy() == "Saffron Press"
        self.key("Right")
        assert self.copy() == "North"
        self.history(5)
        print("Columns selected duplicate headers by ordinal and showed the hidden column on the same displayed row")

    def exercise(self):
        self.setup()
        state = self.data("state")
        state["preferences"] = {"shortcuts": {"command_palette": "ctrl-alt-p", "format_query": "ctrl-alt-f"}}
        state["snippet_templates"] = [dict(id="linked", name="Field pair", trigger="pairx",
            body="SELECT ${1:field} FROM ${2:customers} WHERE ${1} = ${0};")]
        (self.state / "state.json").write_text(json.dumps(state))
        with self.registry():
            self.open("--connection", "Workshop")
            self.focus()
            self.editor_commands()
            self.snippets()
            self.results()
            self.presets()
            self.scopes()
            self.duplicate_columns()
            self.quit()


if __name__ == "__main__":
    grid["run"](Driver)
