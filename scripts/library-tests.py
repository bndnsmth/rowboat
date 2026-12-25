#!/usr/bin/env python3
"""Test file ownership, offline recovery and the SQL library through real native controls."""
import json
from pathlib import Path
import re
import runpy
import time

close = runpy.run_path(str(Path(__file__).with_name("close-tests.py")))
resolution = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["resolution"]
grid, wait, Atspi = close["grid"], close["wait"], close["Atspi"]
field, dialog, button, focused = close["field"], close["dialog"], close["button"], close["focused"]


class Driver(close["Driver"]):
    def snap(self, name):
        return close["stream"]["desktop"]["Driver"].snap(self, "library-" + name)

    def check_editor(self, text):
        assert self.find("SQL editor", field, focused).text() == text
        self.without("Resolve the confirmation first")

    def choose(self, path, save=False, hold=False):
        # The system chooser is a separate process. Stand in for its UI so
        # the actual native job can be paused, cancelled and retried at will.
        self.choice.write_text(str(path))
        if hold:
            self.gate.touch()
        if save:
            self.command("save file as")
            self.find("Save SQL file as", dialog)
        else:
            self.key("o", "ctrl")
            self.find("Open SQL file", dialog)
        self.find("SQL file path", field, focused)
        self.find("Choose file", button).press()
        if hold:
            self.find("Cancel operation", button)
            wait(self.started.exists, "Chooser process never started")
            self.snap("choosing")
            self.key("w", "ctrl")
            self.key("p", "ctrl", "shift")
            self.find("Cancel operation", button)
            self.request()
            self.find("An operation is running")
            self.without("Discard input", "Keep drafts", "Command Palette")
            self.key("Escape")
            self.find("Cancel operation", button).press()
            assert self.find("SQL file path", field, focused).text() == ""
            self.gate.unlink()
            self.find("Choose file", button).press()
        assert self.find("SQL file path", field, focused).text() == str(path)
        assert self.started.read_text().strip() == ("save" if save else "open")
        self.snap("save-file" if save else "open-file")
        self.find("Save to new file" if save else "Open file", button).press()

    def files(self):
        base = "SELECT 227;"
        external = "DELETE FROM customers; -- never executed\n"
        original = "UPDATE customers SET name='unsent'; -- λ\nSELECT 41;"
        edited = "SELECT 'changed λ';"
        disk = self.root / "report Δ.sql"
        disk.write_text(original)
        self.editor(base)
        self.choose(disk, hold=True)
        self.check_editor(original)
        self.key("w", "ctrl")
        self.check_editor(base)
        self.without("Close this")
        self.key("t", "ctrl", "shift")
        self.check_editor(original)
        disk.write_text(external)
        self.key("w", "ctrl")
        self.find("The file changed or is unavailable")
        self.find("Cancel", button, focused)
        self.key("Return", "ctrl")
        self.without("Resolve the confirmation first")
        self.find("Cancel", button, focused)
        self.snap("external")
        self.key("Escape")
        self.check_editor(original)
        self.editor(edited)
        self.key("s", "ctrl")
        self.find("File changed externally")
        self.check_editor(edited)
        assert disk.read_text() == external
        self.choose(disk, save=True)
        self.find("Save As requires a new file name", Atspi.Role.ALERT)
        self.snap("collision")
        assert disk.read_text() == external
        copy = self.root / "new report.sql"
        self.find("SQL file path", field).focus()
        self.key("a", "ctrl")
        self.paste(str(copy))
        self.find("Save to new file", button).press()
        self.check_editor(edited)
        assert copy.read_text() == edited and copy.stat().st_mode & 0o777 == 0o600
        self.editor(original)
        self.key("s", "ctrl")
        wait(lambda: copy.read_text() == original, "Bound save did not update the new copy")
        self.find("Saved new report.sql")
        self.key("w", "ctrl")
        self.check_editor(base)
        self.key("t", "ctrl", "shift")
        self.check_editor(original)
        copy.unlink()
        self.key("w", "ctrl")
        self.find("The file changed or is unavailable")
        self.find("Continue", button).press()
        self.check_editor(base)
        self.key("t", "ctrl", "shift")
        self.check_editor(original)
        self.editor(edited)
        self.key("w", "ctrl")
        self.find("Close this SQL draft without saving?")
        self.key("Escape")
        self.check_editor(edited)
        self.quit()
        saved = self.data()
        assert [t["sql"] for t in saved["tabs"]] == [base, edited]
        binding, = saved["workspaces"][0]["documents"].values()
        assert binding["File"]["path"] == str(copy) and not copy.exists()
        copy.write_text(external)
        self.open()
        self.find("Offline")
        self.check_editor(edited)
        self.key("s", "ctrl")
        self.find("File changed externally")
        self.check_editor(edited)
        assert copy.read_text() == external and disk.read_text() == external
        assert not self.data("state").get("history") and self.name() == "North Star"
        self.snap("offline")
        self.key("w", "ctrl")
        self.find("Continue", button).press()
        self.check_editor(base)
        self.key("t", "ctrl")
        self.check_editor("")
        self.quit()
        print("Native SQL files: paused chooser, cancellation, clean close, replacement, deletion, Save As and offline recovery passed")

    def named(self):
        sql = "UPDATE customers SET name='unsent';"
        self.editor(sql)
        self.key("s", "ctrl")
        self.find("Query name", field, focused)
        self.text("First copy")
        self.find("Folder", field).focus()
        self.text("Reports/Weekly")
        self.find("Save named query", button).press()
        self.check_editor(sql)
        initial = self.data("state")
        first = initial["snippets"][-1]
        assert first["name"] == "First copy" and first["sql"] == sql
        self.key("s", "ctrl", "shift")
        self.find("Query name", field, focused)
        self.key("a", "ctrl")
        self.text("Second copy")
        self.find("Save named query", button).press()
        self.check_editor(sql)
        current = self.data("state")
        second = current["snippets"][-1]
        assert second["id"] != first["id"] and current["snippets"][-2] == first
        self.find("Saved queries", button).press()
        self.find("Search name", field, focused)
        self.text("Second copy")
        self.find("Open saved query · Second copy", button).focus()
        self.key("Tab", "shift")
        self.find("Delete saved query · Second copy", button, focused)
        self.key("Tab", "shift")
        self.find("Rename or organize · Second copy", button, focused)
        self.snap("keyboard-actions")
        self.key("Return")
        self.find("Query name", field, focused)
        self.key("a", "ctrl")
        self.text("Renamed")
        self.find("Save changes", button).press()
        self.find("Saved queries", dialog)
        assert self.find("Search name", field).text() == "Second copy"
        self.find(f"0 matches of {len(current['snippets'])}")
        self.find("Try a different search or filter")
        self.without("Open saved query ·")
        current = self.data("state")
        assert current["snippets"][-2] == first and current["snippets"][-1] == dict(second, name="Renamed")
        assert current["query_metadata"][second["id"]]["folder"] == "Reports/Weekly"
        self.key("Escape")
        self.key("p", "ctrl")
        self.text("renamed weekly unsent")
        self.find("Renamed")
        self.key("Return")
        self.check_editor(sql)
        self.editor("SELECT 'new copy';")
        self.key("s", "ctrl")
        self.find("Saved Renamed")
        self.key("w", "ctrl")
        # Closing a query selects the workspace's first SQL buffer. The
        # earlier saved binding is still open and must keep its old baseline.
        self.check_editor("SELECT 227;")
        self.find("Renamed", button).press()
        self.check_editor(sql)
        self.key("w", "ctrl")
        self.find("The saved query changed or was removed")
        self.snap("stale")
        self.key("Escape")
        self.check_editor(sql)
        self.key("s", "ctrl")
        self.find("Saved query changed or was removed")
        assert self.data("state")["snippets"][-1] == dict(second, name="Renamed", sql="SELECT 'new copy';")
        self.key("w", "ctrl")
        self.find("Continue", button).press()
        self.key("t", "ctrl")
        self.check_editor("")
        before = self.data("state")["snippets"]
        self.find("Saved queries", button).press()
        self.find("Search name", field, focused)
        self.text("First copy")
        self.find(f"1 match of {len(before)}")
        self.find("Delete saved query · First copy", button).press()
        self.find("Delete saved query?", dialog)
        self.find("Delete saved query", button).press()
        self.find("Saved queries", dialog)
        assert self.find("Search name", field).text() == "First copy"
        self.find(f"0 matches of {len(before) - 1}")
        self.find("Try a different search or filter")
        self.without("Open saved query ·")
        assert self.data("state")["snippets"] == [q for q in before if q["id"] != first["id"]]
        self.key("Escape")
        self.check_editor("")
        print("Named queries: new identity, retained search after rename/delete, cross-field search, updates and stale-copy protection passed")

    def exercise(self):
        self.setup()
        self.gate = self.root / "hold"
        self.choice = self.root / "choice"
        self.started = self.root / "chooser-started"
        chooser = self.root / "zenity"
        chooser.write_text("""#!/bin/sh
set -eu
test -z "${ROWBOAT_DATA_DIR-}${KEEL_PASSWORD-}${PGPASSWORD-}"
case " $* " in *" --save "*) mode=save ;; *) mode=open ;; esac
echo "$mode" > "$XDG_RUNTIME_DIR/chooser-started"
while test -f "$XDG_RUNTIME_DIR/hold"; do sleep .05; done
cat "$XDG_RUNTIME_DIR/choice"
""")
        chooser.chmod(0o700)
        self.env["PATH"] = f"{self.root}:{self.env['PATH']}"
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("customers")
            self.files()
            self.open("--connection", "Workshop")
            self.find("customers")
            self.named()
            assert not self.data("state").get("history") and self.name() == "North Star"
            self.quit()


class Lists(Driver):
    @staticmethod
    def statement(index):
        return f"SELECT {index} AS id,\n       'retained text' AS description\nFROM sample;"

    def entries(self, first, step):
        # Check multiline card positions in the native accessibility tree.
        shown = []
        for i in range(2):
            node = self.find(self.statement(first + step * i), state=Atspi.StateType.READ_ONLY)
            shown.append(node.bounds())
        (x, y, w, h), (x2, y2, w2, h2) = shown
        assert x == x2 and w == w2 and w > 400, shown
        assert 30 <= h <= 75 and 30 <= h2 <= 75 and y2 > y + h + 40, shown
        assert 0 < y < y2 < 1000 and len(self.tree()) < 250, shown

    def last_at_both_sizes(self, index, name):
        # Change the real viewport under a scrolled virtual list. After
        # expanding again Scroll must clamp to its new, shorter extent.
        for width, height in [(960, 640), (1600, 1000)]:
            resolution(self, width, height)
            assert any("retained text" in n.name for n in self.tree())
            if width == 960:
                self.find("Last", button).press()
            preview = self.find(self.statement(index), state=Atspi.StateType.READ_ONLY)
            x, y, w, h = preview.bounds()
            assert 0 < x < x+w <= width and 0 < y < y+h <= height, preview.bounds()
            self.snap(f"{name}-{width}")

    def history_count(self, count, total=450):
        # A substring check for "1 of 450" would also accept "441 of 450".
        label = re.compile(rf"{count} of {total}\s+·\s+Limit \d+")
        wait(lambda: any(label.fullmatch(n.name) for n in self.tree()),
             f"Missing History count: {count} of {total}", timeout=2)

    def review(self, count):
        self.find("Delete matches", button).press()
        self.find("Review deletion", dialog)
        self.history_count(count)
        self.find("Cannot undo")
        self.without("Delete matches")
        return self.find("Delete 1 entry" if count == 1 else f"Delete {count} entries", button)

    def cancel_review(self):
        # The native footer calls the non-destructive return action Back.
        cancel, = [n for n in self.tree() if n.role == button and n.name in ("Back", "Cancel")]
        cancel.press()
        self.unreviewed(1)

    def unreviewed(self, count):
        self.find("Query history", dialog)
        self.history_count(count)
        self.find("Delete matches", button)
        self.without("Review deletion", "Cannot undo", "Delete 1 entry", "Delete 448 entries")

    def history_owners(self):
        selected = Atspi.StateType.SELECTED
        for search, owner, n in [
            ("retired", "Unavailable · retired", 100),
            ("offline", "Offline", 101),
            ("all connections", "All connections", None),
            ("Workshop", "Local / Workshop", None),
        ]:
            self.find("History connection · ", state=Atspi.StateType.EXPANDABLE).press()
            self.find("Search connections", field, focused)
            self.paste(search)
            self.find(owner, state=selected)
            self.key("Return")
            self.find("History connection · " + owner, state=focused)
            if n is not None:
                self.history_count(1)
                self.find(self.statement(n), state=Atspi.StateType.READ_ONLY)
                self.without("SELECT 449 AS id")
                self.snap("history-" + search)
            else:
                self.history_count(450 if owner == "All connections" else 448)
        self.find("Search SQL", field).focus()

    def calendar(self):
        self.find("From · YYYY-MM-DD", field).focus()
        self.paste("\u20031600-2-29")
        self.find("Through · YYYY-MM-DD", field).focus()
        self.paste("1600-2-30")
        self.find("Use YYYY-MM-DD for UTC dates")
        self.without("Delete matches", "Open history query")
        self.key("a", "ctrl")
        self.paste("1600-02-29")
        self.history_count(1)
        self.find("1600-02-29 23:10:60 UTC")
        self.find(self.statement(17), state=Atspi.StateType.READ_ONLY)
        self.snap("history-utc")
        self.review(1)
        self.find("Original timestamp · 1600-03-01 01:10:60.123456789012+02:00")
        self.find("1600-02-29 23:10:60 UTC")
        self.find(self.statement(17), state=Atspi.StateType.READ_ONLY)
        self.snap("history-review")
        self.cancel_review()
        self.find(self.statement(17), state=Atspi.StateType.READ_ONLY)
        for label in ("From ·", "Through ·"):
            self.find(label, field).focus()
            self.key("a", "ctrl")
            self.key("BackSpace")
        self.history_count(448)
        self.find("Search SQL", field).focus()

    def exercise(self):
        self.setup()
        state = self.data("state")
        history, saved, metadata = [], [], {}
        for n in range(450):
            key = f"fixture-{n}"
            history.append(dict(id=key, connection_id="workshop-test", sql=self.statement(n),
                                executed_at="2026-10-26T12:00:00Z", elapsed_ms=n, row_count=n))
            saved.append(dict(id=key, name=f"Saved query {n}", sql=self.statement(n)))
            metadata[key] = dict(folder="Reports / Réunion" if n == 302 else "Reporting",
                                 connection_id="workshop-test")
        history[17]["error"] = "Error on first line\nrelation RÉUNION does not exist"
        history[17]["executed_at"] = "1600-03-01 01:10:60.123456789012+02:00"
        history[18]["executed_at"] = "legacy"
        history[100]["connection_id"] = "retired"
        history[101]["connection_id"] = ""
        state.update(history=history, snippets=saved, query_metadata=metadata)
        (self.state / "state.json").write_text(json.dumps(state))
        self.run("swaymsg", "output", "*", "mode", "1600x1000")
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("customers")
            self.find("History", button).press()
            self.find("Query history", dialog)
            self.history_count(448)
            self.history_owners()
            self.calendar()
            self.entries(449, -1)
            self.snap("history")
            self.key("Page_Down")
            self.find(self.statement(445), state=Atspi.StateType.READ_ONLY)
            self.key("End", "ctrl")
            self.find(self.statement(0), state=Atspi.StateType.READ_ONLY)
            self.without("SELECT 449 AS id")
            self.snap("history-end")
            self.last_at_both_sizes(0, "history-end")
            self.find("Search SQL", field).focus()
            self.key("Home", "ctrl")
            self.entries(449, -1)
            self.scroll(694, 570, 2800)
            self.without("SELECT 449 AS id")
            assert any("retained text" in n.name for n in self.tree())
            self.snap("history-wheel")
            before = self.data("state")["history"]
            self.review(448)
            self.find("Search SQL", field).focus()
            self.paste("réunion Description")
            self.unreviewed(1)
            self.find(self.statement(17), state=Atspi.StateType.READ_ONLY)
            # Even a filter change that leaves the same single match must
            # invalidate the previous confirmation.
            self.review(1)
            self.find("Failure", Atspi.Role.CHECK_BOX).press()
            self.find("Failure", state=Atspi.StateType.CHECKED)
            self.unreviewed(1)
            assert self.data("state")["history"] == before
            self.review(1)
            self.cancel_review()
            assert self.find("Search SQL", field).text() == "réunion Description"
            self.find("Failure", state=Atspi.StateType.CHECKED)
            self.find(self.statement(17), state=Atspi.StateType.READ_ONLY)
            assert len(before) == 450 and self.data("state")["history"] == before
            self.review(1).press()
            self.history_count(0, 449)
            self.without("Delete matches", "Delete 1 entry", "Open history query")
            assert [h["id"] for h in self.data("state")["history"]] == [h["id"] for h in history if h is not history[17]]
            self.key("Escape")
            self.find("Saved queries", button).press()
            self.find("450 matches")
            self.entries(0, 1)
            self.snap("queries")
            self.find("Last", button).press()
            self.find(self.statement(449), state=Atspi.StateType.READ_ONLY)
            self.without("SELECT 0 AS id")
            self.snap("queries-end")
            self.last_at_both_sizes(449, "queries-end")
            self.find("First", button).press()
            self.entries(0, 1)
            self.find("Search name", field).focus()
            self.paste("réUNION retained 302")
            self.find("1 match of 450")
            self.find("Open saved query · Saved query 302", button).press()
            self.check_editor(self.statement(302))
            self.key("p", "ctrl")
            self.paste("réunion retained 302")
            self.find("Saved query 302")
            self.key("Return")
            self.check_editor(self.statement(302))
            self.quit()
            assert len(self.data("state")["history"]) == 449 and self.name() == "North Star"
            print("450 History and 450 saved entries: heights, resize, scrolling, unavailable and offline owners, Unicode filtering and reviewed deletion passed")


if __name__ == "__main__":
    grid["run"](Driver)
    grid["run"](Lists)
