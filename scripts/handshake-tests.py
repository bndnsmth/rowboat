#!/usr/bin/env python3
"""Hold a private PostgreSQL handshake, cancel, retry and lose the old backend during review."""
import json
from pathlib import Path
import runpy
import threading
import time

quick = runpy.run_path(str(Path(__file__).with_name("quick-login-tests.py")))
grid, wait, Atspi = quick["grid"], quick["wait"], quick["Atspi"]
field, dialog, button = quick["field"], quick["dialog"], quick["button"]
ReplyFault = quick["close"]["stream"]["tx"]["ReplyFault"]


class Driver(quick["Driver"]):
    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, f"handshake-{name}")

    def hold(self):
        self.fault.held.clear()
        self.fault.hold_next.set()

    def held(self):
        wait(self.fault.held.is_set, "Expected a pending handshake")
        sock = self.fault.clients[-1]
        sock.settimeout(3)
        assert sock.recv(4096), "Missing PostgreSQL startup message"
        return sock

    @staticmethod
    def closed(sock, started, limit):
        sock.settimeout(limit)
        try:
            while sock.recv(4096):
                pass
        except ConnectionResetError:
            pass
        assert time.monotonic() - started < limit, "Handshake exceeded deadline"
        sock.close()

    def startup(self):
        # Pause the first server reply without consuming any startup bytes.
        # The same socket must finish authentication after the edits.
        release = threading.Event()
        waiting = threading.Event()

        def barrier(client):
            if not release.is_set():
                waiting.set()
                if not release.wait(12):
                    self.fault.finish(client)

        self.fault.before_reply = barrier
        path = self.root / "startup.sql"
        path.write_text("DELETE FROM customers;")
        edited = "UPDATE customers SET name='Must stay a draft';"
        try:
            self.open("--connection", "Workshop", "--query", path)
            wait(waiting.is_set, "Server did not receive the startup packet")
            self.find("The startup file will run after connecting")
            self.find("SQL editor", field, quick["focused"])
            self.without("Run current", "Run all", "Begin", "Connected")
            self.editor(edited)
            self.key("Return", "ctrl")
            self.find("Run is unavailable")
            self.find("Filter objects", field).focus()
            self.paste("custom")
            assert self.find("Filter objects", field, quick["focused"]).text() == "custom"
            self.history(0)
            self.snap("startup")
        finally:
            release.set()
        self.find("customers")
        assert self.find("Filter objects", field, quick["focused"]).text() == "custom"
        assert self.find("SQL editor", field).text() == edited
        assert self.fault.accepted == 1
        self.history(0)
        print("Startup: editing suppressed autorun, Run unavailable, search and keyboard focus survived authentication")

    def probe(self):
        self.command("connection settings")
        self.find("Connection settings", dialog)
        self.hold()
        self.find("Test connection", button).press()
        sock = self.held()
        started = time.monotonic()
        self.find("Connection name", field).focus()
        self.key("a", "ctrl")
        self.run("wtype", "--", "Still editable")
        self.closed(sock, started, 3)
        wait(lambda: self.find("Connection name", field).text() == "Still editable",
             "Connection name was not preserved during probe cancellation")
        self.without("Connection verified", "Connection failed")
        self.hold()
        self.find("Test connection", button).press()
        sock = self.held()
        started = time.monotonic()
        self.key("Escape")
        self.closed(sock, started, 3)
        self.find("Connections", dialog)
        self.key("Escape")
        self.command("connection settings")
        self.find("Connection settings", dialog)
        assert self.find("Connection name", field).text() == "Workshop"
        self.hold()
        started = time.monotonic()
        self.find("Test connection", button).press()
        self.closed(self.held(), started, 23)
        elapsed = time.monotonic() - started
        assert 18 < elapsed < 23, elapsed
        self.find("Connection timed out", Atspi.Role.ALERT)
        self.snap("timeout")
        self.key("Escape")
        self.key("Escape")
        self.find("customers")
        print(f"Probe: editing and dismissal released sockets; timeout at {elapsed:.2f}s")

    def satellite(self):
        self.run("swaymsg", "output", "*", "mode", "2120x800")
        self.run("swaymsg", "focus_on_window_activation", "smart")
        self.command("move to separate window")
        other = "Rowboat — Workshop"
        self.host(other)
        self.command("reconnect")
        self.host("Rowboat")
        self.find("Reconnect", dialog)
        self.hold()
        self.key("Return", "ctrl")
        sock = self.held()
        self.run("swaymsg", '[title="^Rowboat — Workshop$"]', "focus")
        self.host(other)
        self.find("Connecting…  Cancel")
        self.without("Run current", "Run all", "Begin", "Connected")
        self.key("a", "ctrl")
        self.paste("DELETE FROM customers;")
        self.key("Return", "ctrl")
        self.key("p", "ctrl")
        assert not any(n.role == dialog and "Quick Open" in n.name for n in self.tree())
        assert self.find("SQL editor", field, quick["focused"]).text() == "DELETE FROM customers;"
        self.snap("pending")
        started = time.monotonic()
        self.key("Escape")
        self.closed(sock, started, 3)
        self.find("Connection cancelled")
        self.history(1)
        self.run("swaymsg", '[title="^Rowboat$"]', "focus")
        self.host("Rowboat")
        self.key("Escape")
        self.run("swaymsg", '[title="^Rowboat — Workshop$"]', "focus")
        self.host(other)
        self.key("a", "ctrl")
        assert self.copy() == "DELETE FROM customers;"
        self.paste("SELECT 1 / (value=421)::int FROM marker;")
        self.key("Return", "ctrl")
        assert not self.entry(2).get("error")
        self.command("move to main window")
        self.host("Rowboat")
        assert self.windows() == 1
        print("Satellite: pending reconnect allowed editing, refused Run, cancelled and kept the old temporary table")

    def lose(self, original):
        draft = "DELETE FROM customers;"
        self.editor(draft)
        self.command("reconnect")
        self.find("Reconnect", dialog)
        self.without("I understand")
        self.fault.finish(original)
        before = self.fault.accepted
        self.key("Return", "ctrl")
        self.find("previous session", Atspi.Role.ALERT)
        ack = self.find("I understand")
        assert not ack.has(Atspi.StateType.CHECKED)
        self.key("Return", "ctrl")
        self.find("Acknowledge the unknown outcome", Atspi.Role.ALERT)
        self.snap("lost")
        assert self.fault.accepted == before
        self.find("I understand").press()
        self.key("Return", "ctrl")
        self.find("customers")
        assert self.fault.accepted == before + 1 and self.find("SQL editor", field).text() == draft
        self.history(2)
        assert not self.run_all("SELECT 1 / (to_regclass('marker') IS NULL)::int;", 3).get("error")
        assert self.name() == "North Star"
        print("Lost in form: no automatic session replacement, acknowledgment required, one reconnect and no SQL replay")

    def exercise(self):
        self.setup(*self.endpoint)
        self.fault = ReplyFault(self.endpoint[0])
        with self.fault.serve() as port, self.registry():
            state = self.data("state")
            # Seed the optional fields written as explicit nulls in state.json
            # so the final exact comparison also detects settings changes.
            state["connections"][0].update(port=port, ssl_ca=None, ssl_cert=None, ssl_key=None, ssh=None)
            (self.state / "state.json").write_text(json.dumps(state))
            self.startup()
            original, = self.fault.clients
            assert not self.run_all("CREATE TEMP TABLE marker AS SELECT 421 AS value;", 1).get("error")
            self.probe()
            self.satellite()
            self.lose(original)
            self.quit()
            assert self.data("state")["connections"] == state["connections"]
            for path in (self.log, self.state / "session.json", self.state / "state.json"):
                assert self.endpoint[1] not in path.read_text()


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
        Driver.endpoint = db
        grid["run"](Driver)
