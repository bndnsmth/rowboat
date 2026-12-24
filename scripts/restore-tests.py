#!/usr/bin/env python3
"""Use real SQLite WAL readers and a blocked writer to test the restore dialog."""
import json
from pathlib import Path
import runpy
import select
import subprocess as sp

record = runpy.run_path(str(Path(__file__).with_name("record-tests.py")))
grid, wait, stream = record["grid"], record["wait"], record["stream"]
field, button, dialog = record["field"], record["button"], record["dialog"]
ctl, stop = grid["edit"]["CTL"], grid["stop"]
DRAFT = "INSERT INTO sentinel VALUES(123); -- review only"


class Driver(record["Driver"]):
    def snap(self, name):
        return stream["desktop"]["Driver"].snap(self, "sqlite-restore-" + name)

    def confirm(self):
        # The chooser's longer accessible name also contains this phrase.
        controls = [n for n in self.tree() if n.role == button and n.name == "Restore database"]
        assert len(controls) == 1, controls
        controls[0].press()

    def choose(self, name, first=False):
        self.key("p", "ctrl")
        self.find("Quick Open", dialog)
        self.paste(name)
        self.find(f"{name} · SQLite connection", state=record["Atspi"].StateType.SELECTED)
        self.key("Return")
        if first:
            self.find("Connect to " + name, dialog)
            self.key("Return")
            wait(lambda: self.data("state").get("last_connection_id") == name.lower(),
                 f"{name} did not connect")
        self.find("SQL editor", field)

    def run_query(self, sql, results=1):
        n = len(self.data("state").get("history", []))
        result = self.run_all(sql, n + 1)
        assert not result.get("error"), result
        if results > 1:
            self.find(f"Choose query result · 1 of {results}")
            self.key("Page_Up", "alt")
            self.find(f"Choose query result · {results} of {results}")

    def guard(self):
        assert self.find("SQL editor", field).text() == DRAFT
        assert all(entry["sql"] != DRAFT for entry in self.data("state")["history"])
        assert self.sql("SELECT * FROM sentinel") == []

    def chooser(self):
        # Exercise Rowboat's real child process and both chooser modes, with
        # a local response in place of the user's graphical file picker.
        tool = self.root / "zenity"
        tool.write_text("""#!/bin/sh
set -eu
test -z "${ROWBOAT_DATA_DIR-}${KEEL_PASSWORD-}${PGPASSWORD-}"
test "$1" = --file-selection
test "$2" = --title=Rowboat
case "${3-}" in --save) echo save ;; "") echo open ;; *) exit 3 ;; esac >>"$XDG_RUNTIME_DIR/choices"
test ! -f "$XDG_RUNTIME_DIR/cancel" || exit 1
echo "$XDG_RUNTIME_DIR/Before restore 雪.sqlite"
""")
        tool.chmod(0o700)
        self.env["PATH"] = f"{self.root}:{self.env['PATH']}"

    def backup(self):
        self.command("backup database")
        self.find("Back up database", dialog)
        self.hit("Choose file · Back up database")
        assert self.find("Backup destination", field).text() == str(self.image)
        self.hit("Save backup")
        wait(self.image.exists, "Save chooser did not publish a snapshot")
        with self.image.open("rb") as f:
            assert f.read(16) == b"SQLite format 3\0"
        assert self.image.stat().st_mode & 0o777 == 0o600
        assert self.run(ctl, "--read-only", "--database-file", str(self.image), "query",
                        "--format", "csv", "--sql", "SELECT name FROM customers WHERE id=1").splitlines() == ["name", "WAL original"]
        print("Backup chooser published a private binary snapshot containing the committed WAL value")

    def review(self, dismissed=False):
        self.command("restore database")
        self.find("Restore database", dialog)
        self.hit("Choose file · Restore database")
        assert self.find("Backup to restore", field).text() == str(self.image)
        self.hit("Review backup")
        box = self.find("to confirm restore", field, record["focused"])
        assert str(self.target) in box.name and not box.text()
        self.paste(str(self.target))
        if dismissed:
            (self.root / "cancel").touch()
            self.hit("Choose file · Restore database")
            self.find("Review backup", button)
            assert not any("to confirm restore" in n.name for n in self.tree())
            self.key("Return", "ctrl", "shift")
            self.find("Review backup", button)
            assert self.name() == "Live version"
            (self.root / "cancel").unlink()
            self.key("Escape")
            self.guard()

    def blocked(self):
        sql = ("BEGIN IMMEDIATE; WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL "
               "SELECT x+1 FROM n) SELECT sum(x) FROM n;")
        holder = sp.Popen([ctl, "--connection", "Workshop", "query-stream", "--sql", sql],
                          env=self.env, stdout=sp.PIPE, stderr=sp.DEVNULL)
        try:
            assert select.select([holder.stdout], [], [], 4)[0] and holder.stdout.readline()
            assert holder.poll() is None
            self.confirm()
            self.find("waiting for the first page")
            self.snap("blocked")
            # The owner retains Stop; opening new drafts, invoking the
            # palette and closing the shell cannot release the freeze.
            self.key("t", "ctrl")
            self.key("p", "ctrl")
            self.run("swaymsg", "[con_id=__focused__]", "kill")
            self.hit("Cancel operation")
            self.find("Restore stopped")
            assert not self.find("to confirm restore", field).text()
            assert not any(n.role == button and n.name == "Restore database" for n in self.tree())
            self.snap("cancelled")
        finally:
            stop(holder)
        self.key("Return", "ctrl", "shift")
        self.find("Enter the exact destination")
        assert self.name() == "Live version"
        self.key("Escape")
        self.guard()
        self.command("jobs and diagnostics")
        self.hit("Copy diagnostics")
        report = self.run("wl-paste", "-n")
        assert "Restore · Stopped after cancel request · Outcome unknown" in report, report
        assert not any(s in report for s in ("customers", "sentinel", "Workshop", str(self.root)))
        self.key("Escape")
        print("Cancel released the locked restore, revoked results and confirmation, preserved SQL and recorded the outcome")

    def exercise(self):
        self.setup()
        self.chooser()
        self.target = self.root / "test.sqlite"
        self.image = self.root / "Before restore 雪.sqlite"
        self.sql("PRAGMA journal_mode=WAL; CREATE TABLE sentinel(id INTEGER)")
        alias = self.root / "alias.sqlite"
        alias.symlink_to(self.target)
        independent = self.root / "independent.sqlite"
        self.run(ctl, "--database-file", independent, "--create", "query", "--sql", "CREATE TABLE own(id INTEGER)")
        state = self.data("state")
        profile = state["connections"][0]
        state["connections"].extend([
            dict(profile, id="reader", name="Reader", read_only=True, file={"path": str(alias)}),
            dict(profile, id="independent", name="Independent", file={"path": str(independent)}),
        ])
        (self.state / "state.json").write_text(json.dumps(state))
        with self.window():
            self.find("customers")
            self.sql("UPDATE customers SET name='WAL original' WHERE id=1")
            assert (self.root / "test.sqlite-wal").stat().st_size > 32
            self.backup()
            self.sql("UPDATE customers SET name='Live version' WHERE id=1")
            self.editor("SELECT id, name FROM customers ORDER BY id")
            self.command("run for editing")
            self.entry(1)
            self.find("Editable snapshot")
            self.command("pin result")
            self.selected(1, 1)
            self.key("Right")
            assert self.copy() == "Live version"
            self.key("Escape")
            self.editor(DRAFT)
            self.review(dismissed=True)
            self.choose("Independent", first=True)
            self.run_query("BEGIN; INSERT INTO own VALUES(17); SELECT * FROM own", 3)
            assert self.first_cell() == "17"
            self.choose("Reader", first=True)
            self.run_query("BEGIN; SELECT name FROM customers WHERE id=1", 2)
            assert self.first_cell() == "Live version"
            self.choose("Workshop")
            self.review()
            self.confirm()
            self.find("same-file workspace")
            self.snap("read-only-alias")
            self.key("Escape")
            self.guard()
            assert self.first_cell() == "1"
            self.choose("Reader")
            self.run_query("ROLLBACK; SELECT name FROM customers WHERE id=1", 2)
            assert self.first_cell() == "Live version"
            self.choose("Workshop")
            self.review()
            self.blocked()
            self.choose("Reader")
            assert not any(n.role == record["table"] for n in self.tree())
            self.run_query("SELECT name FROM customers WHERE id=1")
            assert self.first_cell() == "Live version"
            self.choose("Workshop")
            self.review()
            self.confirm()
            wait(lambda: self.name() == "WAL original", "The confirmed retry did not restore the image")
            self.guard()
            assert not any(n.role == record["table"] for n in self.tree())
            self.command("pinned snapshots")
            self.find("Pinned results", dialog)
            assert self.copy() == "Live version"
            self.snap("retained-pin")
            self.key("Escape")
            self.choose("Reader")
            assert not any(n.role == record["table"] for n in self.tree())
            self.run_query("SELECT name FROM customers WHERE id=1")
            assert self.first_cell() == "WAL original"
            self.choose("Independent")
            assert self.first_cell() == "17"
            self.run_query("ROLLBACK; SELECT count(*) FROM own", 2)
            assert self.first_cell() == "0"
            self.choose("Workshop")
            self.guard()
            self.history(7)
            assert (self.root / "choices").read_text().splitlines() == ["save"] + ["open"] * 5
            print("Read-only alias, independent transaction, in-place retry, immutable pin and no SQL replay passed")


if __name__ == "__main__":
    grid["run"](Driver)
