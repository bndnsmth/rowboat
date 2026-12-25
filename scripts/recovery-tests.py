#!/usr/bin/env python3
"""Drive recovery through AT-SPI, the real keyboard and private SQLite state."""
import json
from pathlib import Path
import runpy

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
button, dialog, focused = close["button"], close["dialog"], close["focused"]
DRAFT = "DELETE FROM customers; -- never submit"


class Driver(close["Driver"]):
    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, "recovery-" + name)

    def seed(self, batch, *, table=True):
        # Keep the real table fingerprint from the UI. Reversing the order
        # puts the two saved edits at different physical indices on restart.
        session = json.loads(self.saved)
        owner, = session["workspaces"]
        owner["staged"] = [batch]
        view = owner["view"]
        if table:
            view["tables"][0].update(order=[["id", False]], widths=[130, 237, 148, 120, 160],
                                      freeze=True, hidden=[4], auto_last=False)
        else:
            view.update(tables=[], table_slots=[], selected=0, preview=None, on_table=False)
        self.archive.write_text(json.dumps(session, ensure_ascii=False))

    def guard(self):
        self.history(0)
        assert self.sql("SELECT id,name FROM customers ORDER BY id") == [
            ["1", "North Star"], ["2", "Saffron Press"], ["3", "Cobalt Studio"]]
        assert self.sql("SELECT * FROM observed") == []
        assert self.data()["tabs"][0]["sql"] == DRAFT

    def inspect(self):
        self.command("recover staged edits")
        self.find("Recover staged edits", dialog)
        self.find("Done", button, focused)
        self.key("Tab", "shift")
        self.find("Inspect", button, focused)
        self.key("Return")
        self.find("All batches", button, focused)
        self.find("1 / 2")
        self.find("Copy batch JSON", button).press()
        assert self.run("wl-paste", "-n") == self.batch["changes"]
        self.find("Next change", button).press()
        self.find("2 / 2")
        self.find("Juniper 雪")
        self.find("Copy batch JSON", button).press()
        assert self.run("wl-paste", "-n") == self.batch["changes"]
        self.guard()

    def incomplete(self):
        marker = dict(self.batch, id="")
        self.seed(marker)
        self.open()
        self.find("Offline")
        self.inspect()
        self.find("Incomplete identity")
        self.without("Compare current row", "Validate & review", "Apply change")
        self.find("Discard…", button).press()
        self.find("Cancel", button, focused)
        self.key("Return")
        self.find("All batches", button, focused)
        self.key("Return")
        self.find("Done", button, focused)
        assert self.batches() == [marker]
        self.find("Inspect", button).press()
        self.find("Discard…", button).press()
        self.find("Cancel", button, focused)
        self.snap("discard")
        self.find("Discard saved batch", button).press()
        self.find("No saved changes")
        self.find("Done", button, focused)
        self.key("Return")
        wait(lambda: not self.batches(), "Explicit discard did not reach disk")
        self.quit()
        self.guard()
        print("Empty ID: full batch copied from either row, safe keyboard focus, Cancel and explicit discard passed")

    def unknown(self):
        marker = dict(self.batch)
        del marker["phase"]
        self.seed(marker)
        self.open("--connection", "Workshop")
        self.find("3 rows", Atspi.Role.TABLE)
        self.inspect()
        self.find("Apply outcome unknown")
        self.find("Compare current row", button).press()
        self.find("Recheck", button)
        self.find("Jump to row", button)
        self.find("Saffron Press")
        self.without("Validate & review", "Edit fresh row", "Apply change")
        self.snap("unknown")
        self.key("Escape")
        self.request()
        self.finish("Keep drafts & close")
        assert self.batches() == [dict(marker, phase="ApplyStarted")]
        self.guard()
        print("Missing phase: comparison only; no validation, staging, SQL replay or database write")

    def partial_storage(self):
        # Mixing one row's storage fingerprint with two rows of intent must
        # never let the second row be compared or the whole batch restaged.
        marker = dict(self.batch, columns=self.one_row_columns)
        self.seed(marker)
        self.open("--connection", "Workshop")
        self.find("3 rows", Atspi.Role.TABLE)
        self.inspect()
        self.find("Compare current row", button).press()
        self.find("Incomplete key storage evidence", Atspi.Role.ALERT)
        self.without("Jump to row", "Recheck", "Edit fresh row")
        self.find("Validate & review", button).press()
        self.find("Storage evidence does not match the saved batch", Atspi.Role.ALERT)
        self.without("Apply 2 changes")
        self.key("Escape")
        self.request()
        self.finish("Keep drafts & close")
        assert self.batches() == [marker]
        self.guard()
        print("Incomplete storage: comparison and restaging refused; exact batch retained")

    def reopen(self):
        self.seed(self.batch, table=False)
        self.open("--connection", "Workshop")
        self.find("SQL editor", Atspi.Role.ENTRY)
        self.inspect()
        self.find("Validate & review", button).press()
        self.find("Reopen the original table", Atspi.Role.ALERT)
        self.without("Apply 2 changes")
        self.snap("missing-table")
        self.key("Escape")
        self.request()
        self.finish("Keep drafts & close")
        assert self.batches() == [self.batch]
        self.guard()
        print("Idle writable connection alone did not authorize validation of an unopened table")

    def recover(self):
        self.seed(self.batch)
        self.open("--connection", "Workshop")
        self.find("3 rows", Atspi.Role.TABLE)
        self.key("Home", "ctrl")
        assert self.copy() == "3"
        self.key("Right")
        assert self.copy() == "Cobalt Studio"
        initial = self.layout()
        assert initial["order"] == [["id", False]] and initial["widths"][1] == 237 and initial["freeze"]
        self.inspect()
        self.find("Validate & review", button).press()
        self.find("Review 2 changes", dialog)
        self.find("Back to grid", button, focused)
        self.find("Apply 2 changes", button)
        self.guard()
        self.key("Return")
        self.find("3 rows", Atspi.Role.TABLE)
        self.snap("overlay")
        assert self.copy() == "Cobalt Studio", "Validation lost the existing cell selection"
        self.key("Down")
        assert self.copy() == "Juniper 雪", "Second change was mapped to the wrong row"
        self.key("Down")
        assert self.copy() == "Pending"
        assert self.layout() == initial
        self.guard()
        self.command("review changes")
        self.find("Apply 2 changes", button).press()
        wait(lambda: not self.batches(), "Applied batch remained on disk")
        assert self.sql("SELECT id,name FROM observed ORDER BY id") == [["1", "Pending"], ["2", "Juniper 雪"]]
        assert self.sql("SELECT id,name FROM customers ORDER BY id") == [
            ["1", "Pending"], ["2", "Juniper 雪"], ["3", "Cobalt Studio"]]
        self.quit()
        self.history(0)
        assert self.data()["tabs"][0]["sql"] == DRAFT
        print("Reordered page: preserved third row, selection, widths, hidden column and sort; Apply wrote each change once")

    def exercise(self):
        self.setup()
        self.sql("CREATE TABLE observed(id INTEGER,name TEXT);"
                 "CREATE TRIGGER observe AFTER UPDATE ON customers BEGIN "
                 "INSERT INTO observed VALUES (NEW.id,NEW.name); END;")
        self.archive = self.state / "session.json"
        with self.registry():
            self.open("--connection", "Workshop")
            self.editor(DRAFT)
            self.table()
            self.stage("Pending", "Staged")
            self.one_row_columns = self.batches()[0]["columns"]
            # Capture both originals through the real editor. The BOOLEAN
            # column requires SQLite storage evidence for each saved row.
            self.key("Home", "ctrl")
            self.key("Down")
            self.key("Right")
            assert self.copy() == "Saffron Press"
            self.key("Return")
            self.key("a", "ctrl")
            self.paste("Juniper 雪")
            self.key("Return", "ctrl")
            wait(lambda: len(json.loads(self.batches()[0]["changes"])) == 2, "Second edit was not saved")
            self.request()
            self.finish("Keep drafts & close")
            self.saved = self.archive.read_bytes()
            self.batch, = self.batches()
            assert self.batch["phase"] == "Staged"
            first, second = json.loads(self.batch["changes"])
            assert first["Update"]["values"] == [["name", {"Text": "Pending"}]]
            assert second["Update"]["values"] == [["name", {"Text": "Juniper 雪"}]]
            assert len(json.loads(self.batch["columns"])["storage"]) == 2
            self.guard()
            self.incomplete()
            self.partial_storage()
            self.unknown()
            self.reopen()
            self.recover()


if __name__ == "__main__":
    grid["run"](Driver)
