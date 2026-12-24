#!/usr/bin/env python3
"""Verify the four table export scopes and fresh editing after a composite-key conflict."""
import argparse
import json
from pathlib import Path
import runpy

clip = runpy.run_path(str(Path(__file__).with_name("clipboard-tests.py")))
grid, record = clip["grid"], clip["record"]
wait, button, field, dialog = record["wait"], record["button"], record["field"], record["dialog"]
PASTE = 'label\n"draft|one\nline"\n\\N'
ALL = "id,label,bucket\n1,one,a\n2,two,b\n3,three,a\n4,four,a\n"
PAGE = "id,label,bucket\n4,four,a\n3,three,a\n"


class Driver(clip["Driver"]):
    def snap(self, name):
        return record["Driver"].snap(self, "selection-" + name)

    def open_table(self, name):
        self.command("open table")
        self.text(name)
        self.key("Return")
        self.find("2 rows, 3 columns", record["table"])
        self.key("Home", "ctrl")
        self.selected(1, 1)

    def export(self, command, expected):
        path = self.root / (command + ".csv")
        self.command("export " + command)
        self.find("New file path", field, record["focused"])
        self.paste(str(path))
        self.key("Return", "ctrl")
        wait(path.is_file, f"Missing export: {command}")
        assert path.stat().st_mode & 0o777 == 0o600
        assert path.read_bytes() == expected.encode(), (command, path.read_bytes())
        self.find("Exported ")

    def scopes(self):
        self.open_table("notes")
        self.key("End")
        self.command("filter by this value")
        wait(lambda: self.layout().get("filter") == "Omitted", "Missing browse filter")
        self.key("Home", "ctrl")
        x, y, _, _ = self.selected(1, 1).bounds()
        for order in (True, False):
            self.click(x+90, y+17)
            wait(lambda: self.layout().get("order") == [["id", order]], "Missing server order")
        self.key("Home", "ctrl")
        self.key("Down", "shift")
        assert self.shortcut() == "4\n3"
        self.key("Home", "ctrl")
        self.key("Right")
        self.key("Down", "shift")
        self.command("toggle lossless")
        self.paste(PASTE)
        self.find("Preview paste", dialog)
        self.find("Matching header skipped")
        self.snap("preview")
        assert not self.batches()
        self.find("Stage paste", button).press()
        wait(self.batches, "No staged paste")
        marker, = self.batches()
        first, second = (c["Update"] for c in json.loads(marker["changes"]))
        assert dict(first["original"])["id"] == {"Text": "4"}
        assert first["values"] == [["label", {"Text": "draft|one\nline"}]]
        assert dict(second["original"])["id"] == {"Text": "3"}
        assert second["values"] == [["label", "Null"]]
        assert self.formatted("copy with headers") == PASTE
        assert self.formatted("copy as csv") == PASTE + "\n"
        assert self.formatted("copy as markdown") == "| label |\n| --- |\n| draft\\|one<br>line |\n| *NULL* |"
        assert json.loads(self.formatted("copy as json")) == [{"label": "draft|one\nline"}, {"label": None}]
        self.export("selection", PASTE + "\n")
        self.export("loaded rows", PAGE)
        assert self.batches() == [marker]
        self.command("review changes")
        self.find("Review 2 changes", dialog)
        self.snap("staged")
        self.find("Revert all…", button).press()
        self.find("Revert all changes", button).press()
        wait(lambda: not self.batches(), "Revert left a pending batch")
        self.export("all matching", PAGE + "1,one,a\n")
        self.export("entire table", ALL)
        assert self.sql("SELECT label FROM notes ORDER BY id") == [["one"], ["two"], ["three"], ["four"]]
        self.history(0)
        print("Lossless paste, four copy formats and four byte-exact table export scopes passed")

    def conflict(self):
        self.open_table("ledger")
        self.key("End")
        self.paste("must roll back")
        self.key("Down")
        self.paste("my edit")
        self.command("review changes")
        self.find("Review 2 changes", dialog)
        self.sql("UPDATE ledger SET label = 'new value' WHERE tenant = 'b'")
        self.find("Apply 2 changes", button).press()
        self.find("Recover staged edits", dialog)
        self.find("Rollback confirmed")
        self.find("Edit fresh row", button)
        wait(lambda: self.batches() and self.batches()[0]["phase"] == "RolledBack", "Missing rollback evidence")
        marker, = self.batches()
        self.find("Copy batch JSON", button).press()
        copied = self.contents()
        assert copied == marker["changes"]
        first, change = (entry["Update"] for entry in json.loads(copied))
        assert dict(first["original"]) == {k: {"Text": v} for k, v in
                                           [("tenant", "a"), ("id", "1"), ("label", "one")]}
        assert first["values"] == [["label", {"Text": "must roll back"}]]
        assert dict(change["original"]) == {k: {"Text": v} for k, v in
                                            [("tenant", "b"), ("id", "1"), ("label", "two")]}
        assert change["values"] == [["label", {"Text": "my edit"}]]
        self.snap("conflict")
        assert self.sql("SELECT label FROM ledger ORDER BY tenant") == [["one"], ["new value"]]
        self.sql("UPDATE ledger SET label = 'changed again' WHERE tenant = 'b'")
        self.find("Edit fresh row", button).press()
        self.find("changed during review")
        self.find("Recheck", button).press()
        self.find("changed again")
        self.find("Edit fresh row", button).press()
        self.find("Edit row", dialog)
        for key, value in [("tenant", "b"), ("id", "1"), ("label", "changed again")]:
            assert self.find("Row value · " + key + " ·", field).text() == value
        self.snap("fresh")
        self.key("Escape")
        self.find("1 row, 3 columns", record["table"])
        assert self.batches() == [marker]
        assert self.sql("SELECT label FROM ledger ORDER BY tenant") == [["one"], ["changed again"]]
        self.history(0)
        print("Composite key, atomic rollback, stale comparison rejection, fresh row and detached evidence passed")

    def exercise(self):
        self.setup(*self.endpoint)
        config = self.data("state")
        config["preferences"] = {"page_size": 2}
        (self.state / "state.json").write_text(json.dumps(config))
        self.sql("""CREATE TABLE notes(id INTEGER PRIMARY KEY, label TEXT, bucket TEXT);
                    INSERT INTO notes VALUES (1,'one','a'),(2,'two','b'),(3,'three','a'),(4,'four','a');
                    CREATE TABLE ledger(tenant TEXT NOT NULL, id INTEGER NOT NULL,
                                        label TEXT, PRIMARY KEY(tenant,id));
                    INSERT INTO ledger VALUES ('a',1,'one'),('b',1,'two')""")
        with self.window(close_action="Keep drafts & close"):
            self.scopes()
            self.conflict()
        assert self.batches()[0]["phase"] == "RolledBack"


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
