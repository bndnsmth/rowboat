#!/usr/bin/env python3
"""Reach every page of a small row editor through native keyboard and pointer actions."""
import argparse
import json
from pathlib import Path
import runpy

record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
grid, wait, resize = record["grid"], record["wait"], record["resize"]
dialog, field, button = record["dialog"], record["field"], record["button"]
focused, Atspi = record["focused"], record["Atspi"]
checked, option = Atspi.StateType.CHECKED, Atspi.Role.CHECK_BOX
ALIAS = "Wholesale partners · Côte d’Azur / 取引先 2026"
TITLE = f"memo as {ALIAS}"
EDIT = '  August\n雪\t"quoted"\n'


class Driver(record["Driver"]):
    def fixture(self):
        self.setup(*self.endpoint)
        computed = ",".join(f"g{i} INTEGER GENERATED ALWAYS AS (id + {i}) STORED" for i in range(12))
        self.sql(f"""CREATE TABLE shipments(id INTEGER PRIMARY KEY,memo TEXT,
          payload {'bytea' if self.pg else 'BLOB'},status TEXT DEFAULT 'pending',{computed},extra TEXT);
          INSERT INTO shipments(id,memo,status,extra) VALUES (1,'East','open','initial')""")
        assert self.rows() == [["1", "East", None, "open", "initial"]]

    def rows(self):
        return self.sql("SELECT id,memo,payload,status,extra FROM shipments ORDER BY id")

    def changes(self, phase):
        wait(self.batches, "Missing recovery marker")
        batch, = self.batches()
        assert batch["phase"] == phase
        change, = json.loads(batch["changes"])
        return change

    def value(self, name, *, active=False):
        return self.find("Row value · " + name + " ·", field, focused if active else None)

    def fit(self, node, parent):
        x, y, w, h = node.bounds()
        left, top, width, height = self.find(parent, dialog).bounds()
        assert w > 10 and h > 18 and left <= x and x+w <= left+width and top <= y and y+h <= top+height, (
            node, (x, y, w, h), (left, top, width, height))

    def generated_page(self, title):
        self.hit("Next fields")
        self.find("Fields 9–16 of 17")
        self.find("Cancel", button, focused)
        nodes = self.tree()
        assert sum(n.name == "Generated" for n in nodes) == 8, nodes
        assert not any(n.role in (option, field) or "Expand ·" in n.name for n in nodes)
        for action in ("Cancel", "Previous fields", "Next fields", "Stage"):
            self.fit(self.find(action, button), title)
        self.snap("row-generated")
        self.hit("Next fields")
        self.find("Fields 17–17 of 17")
        self.value("extra", active=True)

    def query(self):
        projection = ", ".join(f"g{i}" for i in range(12))
        sql = f'SELECT id, memo AS "{ALIAS}", payload, status, {projection}, extra FROM shipments'
        self.editor(sql)
        self.command("run for editing")
        assert self.entry(1)["sql"] == sql
        self.find("Editable snapshot")
        self.key("F6")
        self.key("Right")
        self.selected(1, 2)
        self.command("edit row")
        assert self.value(TITLE, active=True).text() == "East"
        x, y, w, h = self.find("Resize dialog").bounds()
        self.drag(x+w//2, y+h//2, x+w//2-94, y+h//2-15)
        _, _, width, height = self.find("Edit row", dialog).bounds()
        assert 620 <= width <= 670 and 518 <= height <= 570, (width, height)
        for kind in ("Original", "Text", "NULL", "Hex"):
            self.fit(self.find(f"{kind} · {TITLE}", option), "Edit row")
        self.fit(self.find("Expand · " + TITLE, button), "Edit row")
        self.snap("row-alias")
        # Resizing gives keyboard focus to the resize grip.
        self.value(TITLE).focus()
        self.key("Tab", "shift")
        self.find("Text · " + TITLE, option, focused)
        self.key("Right")
        self.find("NULL · " + TITLE, option, focused)
        self.find("Text · " + TITLE, option, checked)
        self.key("Return")
        self.find("NULL · " + TITLE, option, checked)
        assert not self.value(TITLE, active=True).text()
        self.find("Text · " + TITLE, option).press()
        assert self.value(TITLE, active=True).text() == "East"
        self.hit("Expand · " + TITLE)
        self.find("Multiline value · memo", field, focused)
        self.key("a", "ctrl")
        self.paste(EDIT)
        assert self.find("Multiline value · memo", field).text() == EDIT
        self.key("Return", "ctrl")
        self.find("Use value", button)
        assert not self.batches()
        self.snap("row-multiline")
        self.hit("Use value")
        self.find("Expand · " + TITLE, button, focused)
        self.value("payload").focus()
        self.text("0xf")
        self.find("Hex · payload", option, checked)
        self.generated_page("Edit row")
        self.key("a", "ctrl")
        self.text("last")
        self.key("Return", "ctrl")
        self.find("Enter pairs of hexadecimal digits", Atspi.Role.ALERT)
        assert self.value("payload", active=True).text() == "0xf"
        self.fit(self.value("payload"), "Edit row")
        self.snap("row-invalid")
        assert not self.batches()
        self.key("a", "ctrl")
        self.text("0x00Ff")
        self.find("NULL · status", option).press()
        self.key("Return", "ctrl")
        first = self.changes("Stale")
        assert first["Update"]["values"] == [["memo", {"Text": EDIT}], ["payload", {"Binary": [0, 255]}],
                                             ["status", "Null"], ["extra", {"Text": "last"}]], first
        assert self.rows() == [["1", "East", None, "open", "initial"]]
        self.command("edit row")
        self.find("Original · status", option).press()
        self.key("Return", "ctrl")
        wait(lambda: '"status","Null"' not in self.batches()[0]["changes"], "Original failed to omit status")
        update = self.changes("Stale")
        assert update["Update"]["values"] == [v for v in first["Update"]["values"] if v[0] != "status"]
        self.command("review changes")
        self.find("Review 1 change", dialog)
        initial = self.find("Apply change", button).bounds()
        self.hit("Hide SQL preview")
        assert self.find("Apply change", button).bounds() == initial
        self.hit("Show SQL preview")
        assert self.find("Apply change", button).bounds() == initial
        self.hit("Copy SQL")
        preview = self.run("wl-paste", "-n")
        assert "UPDATE" in preview and "shipments" in preview and "g11" in preview
        self.snap("row-review")
        self.find("Copy JSON", button).press()
        assert json.loads(self.run("wl-paste", "-n")) == update
        self.hit("Revert all…")
        self.find("Cancel", button, focused)
        self.key("Return", "ctrl")
        self.find("Revert all changes", button)
        assert not any("Apply change" in n.name for n in self.tree())
        self.snap("row-confirm")
        self.key("Return")
        self.find("Back to grid", button, focused)
        self.find("Apply change", button).press()
        wait(lambda: not self.batches(), "Update did not commit")
        assert self.rows() == [["1", EDIT, {"$binary": "00ff"}, "open", "last"]]
        assert self.entry(1)["sql"] == sql

    def table_edits(self):
        self.command("open table")
        self.text("shipments")
        self.key("Return")
        wait(lambda: self.data()["workspaces"][0]["view"]["tables"], "Table did not open")
        self.key("Home", "ctrl")
        self.selected(1, 1)
        self.command("insert row")
        self.value("id", active=True)
        self.text("2")
        self.find("Text · memo", option).press()
        self.find("Default · payload", option, checked)
        self.value("payload").focus()
        self.text("0080FF")
        self.find("Hex · payload", option, checked)
        self.value("status").focus()
        self.text("discard")
        self.find("Default · status", option).press()
        self.generated_page("Insert row")
        self.find("NULL · extra", option).press()
        self.key("Return", "ctrl")
        insert = self.changes("Staged")
        assert insert["Insert"]["values"] == [
            ["id", {"Text": "2"}], ["memo", {"Text": ""}], ["payload", {"Binary": [0, 128, 255]}],
            ["extra", "Null"]], insert
        self.command("review changes")
        self.hit("Apply change")
        wait(lambda: not self.batches(), "Insert did not commit")
        original = self.rows()
        assert original[1] == ["2", "", {"$binary": "0080ff"}, "pending", None]
        self.key("Home", "ctrl")
        self.key("Down")
        self.key("Right")
        self.selected(2, 2)
        self.command("edit row")
        self.value("memo", active=True)
        self.text("uncommitted")
        self.key("Return", "ctrl")
        assert self.changes("Staged")["Update"]["values"] == [["memo", {"Text": "uncommitted"}]]
        self.command("delete row")
        self.find("Cancel", button, focused)
        self.find("replaces your edits")
        assert not any("uncommitted" in n.name or n.role in (field, option) for n in self.tree())
        self.key("Return", "ctrl")
        self.find("Stage deletion", button)
        self.snap("row-delete")
        self.key("Return")
        assert "Update" in self.changes("Staged")
        self.command("delete row")
        self.hit("Stage deletion")
        wait(lambda: "Delete" in self.batches()[0]["changes"], "Staged deletion did not supersede the update")
        delete = dict(self.changes("Staged")["Delete"]["original"])
        assert delete["memo"] == {"Text": ""} and delete["id"] == {"Text": "2"}
        self.command("review changes")
        self.hit("Revert all…")
        self.hit("Revert all changes")
        wait(lambda: not self.batches(), "Discard left an executable batch")
        assert self.rows() == original
        self.history(1)

    def exercise(self):
        self.fixture()
        resize(self, 960, 640)
        with self.window():
            self.query()
            self.table_edits()
        print(f"{'PostgreSQL' if self.pg else 'SQLite'}: compact row editing, generated-only page, labels, "
              "multiline, NULL, defaults, byte input, disclosure and guarded deletion passed")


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
