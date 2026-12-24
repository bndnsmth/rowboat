#!/usr/bin/env python3
"""Exercise the native connection form with private files, credentials and sessions."""
import json
from pathlib import Path
import runpy

quick = runpy.run_path(str(Path(__file__).with_name("quick-login-tests.py")))
grid, wait, Atspi = quick["grid"], quick["wait"], quick["Atspi"]
field, dialog, button = quick["field"], quick["dialog"], quick["button"]
check = Atspi.Role.CHECK_BOX


class Driver(quick["Driver"]):
    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, "session-fields-" + name)

    def helper(self, name, code):
        path = self.root / name
        path.write_text("#!/bin/sh\nset -eu\n" + code)
        path.chmod(0o700)
        self.env["PATH"] = f"{self.root}:{self.env['PATH']}"

    def change(self, label, value):
        self.find(label, field).focus()
        self.key("a", "ctrl")
        self.paste(value)


class SQLite(Driver):
    def exercise(self):
        self.setup()
        self.helper("zenity", """
printf '%s\\n' "$*" >> "$XDG_RUNTIME_DIR/choices"
printf '%s\\n' "$XDG_RUNTIME_DIR/accounts.雪.sqlite"
""")
        state = self.data("state")
        original, = state["connections"]
        state["connections"].extend(dict(original, id=str(i), name=name)
                                    for i, name in enumerate(("Accounts.雪", "accounts.雪 (2)")))
        (self.state / "state.json").write_text(json.dumps(state))
        path = self.root / "accounts.雪.sqlite"
        with self.registry():
            self.open()
            self.find("Open SQLite file", button).press()
            self.find("New connection", dialog)
            wait(lambda: self.find("Database file", field).text() == str(path), "File picker did not fill the field")
            assert self.find("Connection name", field).text() == "accounts.雪 (3)"
            assert not path.exists() and not self.find("Create file if missing", check).has(Atspi.StateType.CHECKED)
            self.change("Connection name", "Local ledger")
            self.find("Create file if missing", check).press()
            self.find("Browse", button).press()
            wait(lambda: len((self.root / "choices").read_text().splitlines()) == 2, "Missing second picker")
            assert (self.root / "choices").read_text().splitlines() == [
                "--file-selection --title=Rowboat", "--file-selection --title=Rowboat --save"]
            assert self.find("Connection name", field).text() == "Local ledger"
            self.change("Database file", " \u3000FiLe:ignored.db ")
            self.find("Test connection", button).press()
            self.find("SQLite profiles require a filesystem path", Atspi.Role.ALERT)
            self.find("Database file", field, Atspi.StateType.FOCUSED)
            self.change("Database file", "\u2003" + str(path) + "\u00a0")
            self.change("Connection name", "\u3000Local ledger\u2003")
            self.find("Test connection", button).press()
            self.find("Cannot open database file. Check the path, file format and permissions.", Atspi.Role.ALERT)
            assert not path.exists()
            self.snap("file")
            self.find("Save & Connect", button).press()
            self.find("SQL editor", field)
            assert path.is_file()
            saved = self.data("state")["connections"][-1]
            assert saved["name"] == "Local ledger" and saved["file"]["path"] == str(path)
            self.command("reconnect")
            self.find("Edit session", button).press()
            self.find("Edit session", dialog)
            assert not self.find("Create file if missing", check).has(Atspi.StateType.CHECKED)
            self.change("Database file", "\u00a0" + str(self.root / "test.sqlite") + "\u3000")
            self.find("Read only", check).press()
            self.find("Test connection", button).press()
            self.find("Connection verified")
            self.find("Reconnect", button).press()
            self.find("customers")
            self.find("Read only")
            assert self.data("state")["connections"][-1] == saved
            assert not self.run_all("SELECT name FROM customers WHERE id=1", 1).get("error")
            assert self.first_cell() == "North Star"
            self.quit()
        print("SQLite: file stems, separate Open/Save choosers, non-creating Test and read-only session override passed")


class Postgres(Driver):
    def url(self):
        self.command("paste url")
        self.find("Connection URL", field).focus()
        self.paste("postgres://test%40user:private%0A@[::1]/report%2F2026?sslmode=verify-full&sslrootcert=%2Fca")
        self.key("Return")
        self.find("Imported line breaks")
        self.without("private")
        self.find("Copy password-free URL", button).press()
        self.find("Password-free connection URL copied")
        expected = "postgresql://test%40user@[::1]:5432/report%2F2026?sslmode=verify%2Dfull&sslrootcert=%2Fca"
        assert self.run("wl-paste", "-n") == expected
        self.snap("copy")
        self.find("Read only", check).press()
        self.find("Copy password-free URL", button).press()
        self.find("cannot preserve read-only policy", Atspi.Role.ALERT)
        assert self.run("wl-paste", "-n") == expected
        self.key("Escape")
        self.key("Escape")
        self.find("SQL editor", field)

    def sessions(self):
        return self.sql("SELECT datname,pid FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
                        "AND backend_type='client backend' ORDER BY pid")

    def exercise(self):
        self.setup(*self.endpoint)
        self.helper("secret-tool", 'echo "$1" >> "$XDG_RUNTIME_DIR/keyring-actions"\nexit 2\n')
        with self.registry():
            self.open("--connection", "Workshop")
            self.find("customers")
            saved, = self.data("state")["connections"]
            original, = self.sessions()
            assert original[0] == "workbench"
            draft = "DELETE FROM customers; -- preserve but never run"
            self.editor(draft)
            self.url()
            self.command("reconnect")
            self.find("Reconnect", dialog)
            self.find("Edit session", button).press()
            self.find("Edit session", dialog)
            self.without("Save & Connect", "Remember in system keyring", "Copy password-free URL")
            assert self.find("Session password", field).text() == "•" * len(self.endpoint[1])
            self.change("Database", "postgres")
            assert not self.find("Session password", field).text()
            self.find("Test connection", button).press()
            self.find("Authentication failed", Atspi.Role.ALERT)
            assert self.sessions() == [original]
            self.change("Session password", self.endpoint[1])
            self.find("Read only", check).press()
            self.find("Test connection", button).press()
            self.find("Connection verified")
            self.snap("verified")
            assert self.sessions() == [original]
            self.find("Reconnect", button).press()
            self.find("Switch database · postgres")
            after, = self.sessions()
            assert after[0] == "postgres" and after[1] != original[1]
            assert self.find("SQL editor", field).text() == draft
            self.history(0)
            assert self.data("state")["connections"] == [saved]
            query = "SELECT current_database() || '/' || current_setting('default_transaction_read_only')"
            assert not self.run_all(query, 1).get("error") and self.first_cell() == "postgres/on"
            self.command("reconnect")
            self.find("Reconnect", dialog)
            self.find(self.endpoint[0] + " / postgres")
            self.key("Escape")
            self.key("Escape")
            self.quit()
            self.open("--connection", "Workshop")
            self.find("Switch database · workbench")
            self.find("customers")
            self.history(1)
            self.quit()
            assert self.data("state")["connections"] == [saved]
            assert not (self.root / "keyring-actions").exists()
            for path in [self.log, *self.state.glob("*.json")]:
                assert self.endpoint[1] not in path.read_text()
        print("PostgreSQL: password-free URL, policy guard, failed/successful probe, one-session override, "
              "unchanged saved profile and restart without keyring access or SQL replay passed")


if __name__ == "__main__":
    grid["run"](SQLite)
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
        Postgres.endpoint = db
        grid["run"](Postgres)
