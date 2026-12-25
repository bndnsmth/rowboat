#!/usr/bin/env python3
"""Exercise the live clipboard formats, selection scopes and payload limits."""
import argparse
import csv
import io
import json
from pathlib import Path
import runpy
import subprocess as sp

record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
grid, field, dialog = record["grid"], record["field"], record["dialog"]
NAMES = ["id", "memo", "nil", "payload", "tag", "markup"]
MEMO = 'line 1\t"quoted"\n雪  '
MARKUP = "<a&b>|c\\d"
RAW = [["1", MEMO, None, {"$binary": "0080ff"}, "", MARKUP],
       ["2", "", "\\N", {"$binary": ""}, "NULL", "line\nbreak"]]
PLAIN = [["1", MEMO, "NULL", "0x0080ff", "", MARKUP],
         ["2", "", "\\N", "0x", "NULL", "line\nbreak"]]
LOSSLESS = [["1", MEMO, "\\N", "\\x0080ff", "", MARKUP],
            ["2", "", "\\\\N", "\\x", "NULL", "line\nbreak"]]
MIB = 1024 * 1024
BOUNDARY = """WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<32)
SELECT hex(zeroblob(262143)) || CASE WHEN x=32 THEN 'xy' ELSE 'x' END AS payload FROM n"""


def expected_boundary():
    result = "\n".join(["0"*524286 + "x"]*32) + "y"
    assert len(result) == 16*MIB
    return result


def tsv(rows):
    def encode(s):
        if not s or any(char in s for char in '"\r\n\t'):
            return '"' + s.replace('"', '""') + '"'
        return s
    return "\n".join("\t".join(map(encode, row)) for row in rows)


class Driver(record["Driver"]):
    def snap(self, name):
        return super().snap("clipboard-" + name)

    def dump(self):
        self.snap("diagnostic")
        super().dump()

    def contents(self):
        return sp.check_output(["wl-paste", "-n"], timeout=5, env=self.env).decode()

    def shortcut(self, *mods):
        self.key("c", "ctrl", *mods)
        return self.contents()

    def formatted(self, action):
        self.command(action)
        return self.contents()

    def formats(self):
        binary = "decode('0080ff','hex')" if self.pg else "x'0080ff'"
        empty = "decode('','hex')" if self.pg else "x''"
        self.sql(f"""CREATE TABLE cells (id INTEGER PRIMARY KEY, memo TEXT, nil TEXT,
                    payload {'bytea' if self.pg else 'BLOB'}, tag TEXT, markup TEXT);
            INSERT INTO cells VALUES (1,'{MEMO}',NULL,{binary},'','{MARKUP}'),
            (2,'','\\N',{empty},'NULL','line
break');""")
        sql = "SELECT * FROM cells ORDER BY id"
        self.run_all(sql, 1)
        self.key("F6")
        self.key("Right")
        self.selected(1, 2)
        assert self.shortcut() == tsv([[MEMO]])
        self.key("Down", "shift")
        assert self.shortcut("shift") == tsv([[MEMO], [""]])
        assert self.formatted("copy row") == tsv(PLAIN)
        self.key("a", "ctrl")
        assert self.shortcut() == tsv(PLAIN)
        assert self.formatted("copy with headers") == tsv([NAMES, *PLAIN])
        assert list(csv.reader(io.StringIO(self.formatted("copy as csv")))) == [NAMES, *LOSSLESS]
        assert self.formatted("copy as json") == json.dumps([dict(zip(NAMES, row)) for row in RAW],
                                                            indent=2, ensure_ascii=False)
        markdown = self.formatted("copy as markdown")
        assert markdown.startswith("| id | memo | nil | payload | tag | markup |\n|" + " --- |"*6 + "\n")
        assert 'line 1\t"quoted"<br>雪  ' in markdown and "*NULL*" in markdown
        assert "&lt;a&amp;b&gt;\\|c\\\\d" in markdown and "line<br>break" in markdown
        self.command("toggle lossless")
        assert self.shortcut() == self.shortcut("shift") == tsv(LOSSLESS)
        assert self.formatted("copy with headers") == tsv([NAMES, *LOSSLESS])
        self.key("Home", "ctrl")
        self.key("Right")
        self.selected(1, 2)
        self.command("pin result")
        self.find("Pinned results", dialog)
        self.key("Right")
        assert self.shortcut() == MEMO
        assert self.shortcut("shift") == tsv([["memo"], [MEMO]])
        self.key("Right")
        assert self.shortcut() == "NULL"
        self.key("Right")
        assert self.shortcut() == "0x0080ff"
        self.key("Right")
        assert self.shortcut() == ""
        self.key("a", "ctrl")
        assert self.shortcut() == tsv(LOSSLESS)
        self.snap("typed")
        self.key("Escape")
        self.selected(1, 2)
        assert self.shortcut() == tsv([[MEMO]])
        assert self.find("SQL editor", field).text() == sql
        self.history(1)

    def limits(self):
        self.run_all("""WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1024)
SELECT x, zeroblob(32768) AS payload FROM n""", 2)
        self.key("F6")
        self.key("End", "ctrl")
        self.key("Home")
        self.selected(1024, 1)
        assert self.shortcut() == "1024"
        self.key("Right")
        self.key("Home", "ctrl", "shift")
        assert self.shortcut() == "1024"
        self.find("Selection exceeds 16 MiB")
        self.snap("bytes")
        self.key("Home", "ctrl")
        self.key("Right")
        self.key("Down", "shift")
        self.selected(2, 2)
        assert self.shortcut() == "\n".join(["\\x" + "00" * 32768]*2)
        self.run_all("""WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<10001)
SELECT x FROM n""", 3)
        self.key("F6")
        self.key("End", "ctrl")
        assert self.shortcut() == "10001"
        self.key("a", "ctrl")
        assert self.shortcut() == "10001"
        self.find("10,000 rows")
        self.snap("rows")
        self.key("Up", "shift")
        assert self.shortcut() == "\n".join(str(n) for n in range(1, 10001))
        self.history(3)
        self.boundary(4)
        print("32 MiB result and 10,000/10,001 row checks passed")

    def boundary(self, entry):
        assert self.run_all(BOUNDARY, entry)["row_count"] == 32
        self.key("F6")
        self.key("a", "ctrl")
        expected = expected_boundary()
        assert self.shortcut() == expected
        # The 31 separators fit exactly. Adding even a small heading fails.
        # Use the menu, since the X11 driver's palette typing helper
        # itself uses the clipboard.
        self.find("Clipboard actions").press()
        self.find("TSV with headers")
        self.key("Down")
        self.key("Return")
        self.find("Clipboard text exceeds 16 MiB")
        assert self.contents() == expected
        self.key("Home", "ctrl")
        # A syntax error at the very end proves the native host and the
        # strict parser both consumed the final byte.
        # Xwayland can still be transferring the selection after XTest
        # returns. Keep the source alive through the actual paste receipt.
        for content, warning in (
            (b"x"*(16*MIB-1) + b'"', "Invalid TSV at line 1"),
            (b"x"*(16*MIB+1), "Clipboard text exceeds 16 MiB"),
            (b"bad:\xff", "Clipboard text is not valid UTF-8"),
        ):
            with self.clipboard_offer(content):
                self.key("v", "ctrl")
                self.find(warning)
        self.key("v", "ctrl")
        self.find("No clipboard text available")
        self.history(entry)
        assert not self.batches()
        print("Exact 16 MiB in both directions, failed-copy preservation, invalid, oversized and missing offers passed")

    def empty_text(self):
        self.editor("SELECT id, name FROM customers ORDER BY id")
        self.command("run for editing")
        self.find("Editable snapshot")
        self.key("F6")
        self.key("Right")
        self.selected(1, 2)
        self.paste("")
        self.find('name: staged ""', record["table"])
        assert self.shortcut() == '""'
        self.find("Undo", record["button"]).press()
        self.selected(1, 2)
        assert self.shortcut() == "North Star"
        assert self.name() == "North Star"
        print("Empty text stages an empty string and Undo restores the original")

    def exercise(self):
        self.setup(*self.endpoint)
        data = self.data("state")
        data["preferences"] = {"query_row_limit": 10002, "query_result_limit_mib": 128}
        (self.state / "state.json").write_text(json.dumps(data))
        with self.window(close_action=None if self.pg else "Confirm close"):
            self.formats()
            if not self.pg:
                self.limits()
            else:
                self.empty_text()
        for filename in ("state.json", "session.json"):
            assert "quoted" not in (self.state / filename).read_text()
        print("All five formats, typed TSV, Copy row across rows, exact pin and live destination passed")


X11 = runpy.run_path(str(Path(__file__).with_name("x11-tests.py")))["Driver"]


class X11Driver(Driver):
    app_env, key, text = X11.app_env, X11.key, X11.text

    def snap(self, name):
        return super().snap("x11-" + name)

    def interrupted_incr(self):
        # empty_text left the editable name selected, with its change undone.
        helper = self.root / "incr-owner"
        self.run("cc", "-Wall", "-Wextra", "-Werror", Path(__file__).with_name("test-x11-incr.c"),
                 "-lxcb", "-o", helper)
        with sp.Popen([helper], env=self.env, stdout=sp.PIPE, text=True) as owner:
            try:
                assert owner.stdout.readline() == "ready\n"
                self.key("v", "ctrl")
                self.find("No clipboard text available")
                self.key("v", "ctrl")
                status = owner.wait(timeout=3)
            finally:
                grid["stop"](owner)
        cell = self.find("name: staged", record["table"])
        assert status == 0 and cell.name.endswith("name: staged fresh-value · Editable cell"), (status, cell.name)
        self.find("Undo", record["button"]).press()
        self.selected(1, 2)
        assert self.shortcut() == "North Star"
        assert self.name() == "North Star"
        print("X11: timed-out INCR isolated from the next complete paste")

    def exercise(self):
        self.setup()
        self.run("cc", Path(__file__).with_name("test-x11.c"), "-lXtst", "-lX11",
                 "-o", self.root / "xtest")
        with self.window(close_action="Confirm close"):
            self.key("Shift_L")
            self.run_all("SELECT '' AS empty_text", 1)
            self.command("pin result")
            self.find("Pinned results", dialog)
            assert self.shortcut() == ""
            self.key("Escape")
            self.empty_text()
            self.interrupted_incr()
            self.boundary(3)
        print("X11: empty text and full-size transfer through Xwayland passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Driver)
        grid["run"](X11Driver, x11=True)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
