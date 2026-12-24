#!/usr/bin/env python3
"""Exercise sorted and filtered query edits, exact copy and a failed durable Apply."""
import argparse
import json
from pathlib import Path
import runpy

clipboard = runpy.run_path(str(Path(__file__).with_name("clipboard-tests.py")))
grid, tsv, record = clipboard["grid"], clipboard["tsv"], clipboard["record"]
wait, dialog, button, field = record["wait"], record["dialog"], record["button"], record["field"]
SQL = "SELECT id AS key_alias, label, note, payload FROM items ORDER BY id"
REPLACEMENT = "DELETE FROM items"
UPDATED = '雪\t"quoted"\n\\N'


class Driver(clipboard["Driver"]):
    def snap(self, name):
        return record["Driver"].snap(self, "staged-copy-" + name)

    def contents_of_table(self):
        return self.sql("SELECT id, label, secret FROM items ORDER BY id")

    def fixture(self):
        self.setup(*self.endpoint)

        def payload(text):
            return f"decode('{text}', 'hex')" if self.pg else f"x'{text}'"

        self.sql(f"""CREATE TABLE items (id INTEGER PRIMARY KEY, label TEXT, note TEXT,
                   payload {'bytea' if self.pg else 'BLOB'}, secret TEXT);
            INSERT INTO items VALUES (1,'keep-a','é',{payload('00ff')},'first'),
                                     (2,'omit','hidden',{payload('10')},'second'),
                                     (3,'keep-z',NULL,{payload('')},'third');""")
        self.original = [["1", "keep-a", "first"], ["2", "omit", "second"], ["3", "keep-z", "third"]]
        assert self.contents_of_table() == self.original

    def project(self):
        self.editor(SQL)
        self.command("run for editing")
        assert self.entry(1)["sql"] == SQL
        self.find("Editable snapshot")
        self.key("F6")
        x, y, _, _ = self.selected(1, 1).bounds()
        for _ in range(2):
            self.click(x+206, y+17)  # second header, ascending then descending
        self.key("f", "ctrl")
        self.find("Find in loaded rows", field, record["focused"])
        self.text("keep")
        self.find("2 of 3 · Query details")
        self.editor(REPLACEMENT)
        self.key("F6")
        self.selected(1, 1)
        assert self.shortcut() == "3"
        self.key("Right")
        assert self.shortcut() == "keep-z"
        self.key("Return")
        self.find("Cell value · label", field, record["focused"])
        self.paste(UPDATED)
        self.key("Return", "ctrl")
        self.selected(1, 2)
        self.find("Original value · keep-z")
        wait(self.batches, "Missing query edit checkpoint")
        self.marker, = self.batches()
        assert self.marker["phase"] == "Stale"
        change, = json.loads(self.marker["changes"])
        assert change["Update"]["values"] == [["label", {"Text": UPDATED}]]
        assert ["label", {"Text": "keep-z"}] in change["Update"]["original"]

    def copy_range(self):
        self.key("Down", "shift")
        self.key("End", "shift")
        self.selected(2, 4)
        plain = [[UPDATED, "NULL", "0x"], ["keep-a", "é", "0x00ff"]]
        assert self.shortcut() == tsv(plain)
        assert self.formatted("copy row") == tsv([["3", *plain[0]], ["1", *plain[1]]])
        self.command("toggle lossless")
        assert self.shortcut() == tsv([[UPDATED, "\\N", "\\x"], ["keep-a", "é", "\\x00ff"]])
        assert self.formatted("copy with headers") == tsv([
            ["label", "note", "payload"], [UPDATED, "\\N", "\\x"], ["keep-a", "é", "\\x00ff"]])
        self.snap("rectangle")
        assert self.find("SQL editor", field).text() == REPLACEMENT
        assert self.batches() == [self.marker] and self.contents_of_table() == self.original
        self.command("review changes")
        self.find("Review 1 change", dialog)
        self.find("Copy SQL", button).press()
        preview = self.contents()
        assert "UPDATE" in preview and "keep-z" in preview and "secret" not in preview, preview
        self.find("Copy JSON", button).press()
        assert json.loads(self.contents()) == json.loads(self.marker["changes"])[0]
        self.snap("review")
        self.key("F6")
        self.key("p", "ctrl", "shift")
        self.find("Command Palette", dialog)
        self.find("Search", field, record["focused"])
        self.paste("focus grid")
        self.find("Focus result grid · Close Review first")
        self.key("Return")
        self.find("Command Palette", dialog)
        self.snap("covered")
        self.key("Escape")
        self.find("Back to grid", button, record["focused"])
        self.key("Tab")
        assert not any(n.role in (record["table"], field) for n in self.tree())
        self.command("hide SQL preview")
        self.find("Show SQL preview", button)
        self.command("copy sql")
        assert self.contents() == preview
        self.key("p", "ctrl", "shift")
        self.hit("Close dialog")
        self.find("Back to grid", button, record["focused"])
        self.find("Show SQL preview", button)
        self.history(1)
        assert self.batches() == [self.marker] and self.contents_of_table() == self.original

    def fail_apply(self):
        # Keep the original recovery file, but take its destination out of
        # service for the next ApplyStarted checkpoint.
        archive = self.state / "session.json"
        retained = self.root / "preserved.json"
        archive.rename(retained)
        archive.mkdir()
        try:
            self.find("Apply change", button).press()
            self.find("No edits submitted")
            self.find("Review 1 change", dialog)
            self.key("p", "ctrl", "shift")
            self.find("Command Palette", dialog)
            self.key("Escape")
            self.find("No edits submitted")
            self.find("Show SQL preview", button)
            self.snap("blocked")
            assert self.contents_of_table() == self.original
            self.history(1)
        finally:
            archive.rmdir()
            retained.rename(archive)

    def exercise(self):
        self.fixture()
        with self.window():
            self.project()
            self.copy_range()
            self.fail_apply()
            assert self.batches() == [self.marker]
            self.find("Apply change", button).press()
            self.find("Committed · Result is stale")
            wait(lambda: not self.batches(), "Apply did not retire the staged change")
            assert self.contents_of_table() == self.original[:2] + [["3", UPDATED, "third"]]
            assert self.entry(1)["sql"] == SQL
            assert self.find("SQL editor", field).text() == REPLACEMENT
            assert not any("Editable snapshot" in n.name for n in self.tree())
            self.snap("applied")
        print(f"{'PostgreSQL' if self.pg else 'SQLite'}: query proof, sorted Find, staged Copy, "
              "failed storage barrier, explicit retry and no replay passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Driver)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
