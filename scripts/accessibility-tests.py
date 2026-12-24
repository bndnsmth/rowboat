#!/usr/bin/env python3
"""Query the real AT-SPI registry and controls in an isolated Wayland session."""
from contextlib import contextmanager
import json
from pathlib import Path
import runpy
import subprocess as sp
import sys
import time

import dbus
import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait, stop = grid["desktop"], grid["wait"], grid["stop"]
PREFIX = "org.a11y.atspi."
ROOT = "/org/a11y/atspi/accessible/root"


@contextmanager
def accessibility(root, env):
    for directory in ("home", "data", "config"):
        (root / directory).mkdir(mode=0o700)
    address = f"unix:path={root}/bus"
    env.update(HOME=str(root / "home"), XDG_DATA_HOME=str(root / "data"),
               XDG_CONFIG_HOME=str(root / "config"), DBUS_SESSION_BUS_ADDRESS=address,
               GIO_USE_VFS="local", GSETTINGS_BACKEND="memory")
    with (root / "bus.log").open("w") as log:
        service = desktop["private_bus"](root, env, accessibility=True, log=log)
        try:
            wait(lambda: (root / "bus").is_socket(), "No private session bus")
            bus = dbus.bus.BusConnection(address)
            assert set(bus.list_activatable_names()) == {"org.freedesktop.DBus", "org.a11y.Bus"}
            status = bus.get_object("org.a11y.Bus", "/org/a11y/bus", introspect=False)
            endpoint = str(status.GetAddress(dbus_interface="org.a11y.Bus"))
            assert endpoint != address and endpoint.startswith("unix:")
            a11y = dbus.bus.BusConnection(endpoint)
            # Some dbus-broker builds expect a systemd user instance for
            # activation. Own the registry directly inside this fixture.
            daemon = sp.Popen(["/usr/lib/at-spi2-registryd"], env={**env, "AT_SPI_BUS_ADDRESS": endpoint},
                              stdout=log, stderr=sp.STDOUT)
            try:
                wait(lambda: a11y.name_has_owner(PREFIX + "Registry"), "Registry did not start", 3)
                registry = a11y.get_object(PREFIX + "Registry", ROOT, introspect=False)
                assert not registry.GetChildren(dbus_interface=PREFIX + "Accessible")
                events = a11y.get_object(PREFIX + "Registry", "/org/a11y/atspi/registry", introspect=False)
                events.RegisterEvent("object:state-changed", dbus.Array([], signature="s"), "",
                                     dbus_interface=PREFIX + "Registry")
                yield a11y, registry
            finally:
                stop(daemon)
                a11y.close()
                bus.close()
        finally:
            stop(service)


class Node:
    def __init__(self, item, bus):
        (name, path), _, _, self.index, self.children, self.interfaces, self.name, role, self.description, bits = item
        self.role = Atspi.Role(role)
        self.bits = sum(int(v) << (32 * i) for i, v in enumerate(bits))
        self.proxy = bus.get_object(name, path, introspect=False)

    def has(self, state):
        return bool(self.bits & (1 << state))

    def press(self):
        assert PREFIX + "Action" in self.interfaces
        assert self.proxy.DoAction(0, dbus_interface=PREFIX + "Action")
        time.sleep(.18)

    def focus(self):
        assert self.proxy.GrabFocus(dbus_interface=PREFIX + "Component")
        time.sleep(.18)

    def text(self):
        assert PREFIX + "Text" in self.interfaces
        return self.proxy.GetText(0, -1, dbus_interface=PREFIX + "Text")

    def bounds(self):
        return tuple(self.proxy.GetExtents(dbus.UInt32(Atspi.CoordType.WINDOW), dbus_interface=PREFIX + "Component"))

    def __repr__(self):
        flags = [state.value_nick for state in (Atspi.StateType.FOCUSED, Atspi.StateType.CHECKED,
                 Atspi.StateType.SELECTED, Atspi.StateType.EXPANDED) if self.has(state)]
        return f"{self.role.value_nick} {self.name!r} {' '.join(flags)}"


class Driver(grid["GridDriver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "accessibility-" + name)

    def tree(self):
        data = self.cache.GetItems(dbus_interface=PREFIX + "Cache", timeout=3)
        return [Node(row, self.bus) for row in data]

    def find(self, text, role=None, state=None, *, timeout=2):
        def match():
            return next((n for n in self.tree() if text in n.name and
                         (role is None or n.role == role) and (state is None or n.has(state))), None)
        return wait(match, f"No accessible {text!r} ({role}, {state})", timeout=timeout)

    def observe(self, bus, registry):
        self.bus = bus

        def get_app():
            if self.app.poll() is not None:
                raise RuntimeError("Exited during AT-SPI registration")
            for name, _ in registry.GetChildren(dbus_interface=PREFIX + "Accessible"):
                if bus.call_blocking("org.freedesktop.DBus", "/org/freedesktop/DBus",
                                     "org.freedesktop.DBus", "GetConnectionUnixProcessID",
                                     "s", (name,)) == self.app.pid:
                    return name

        app = wait(get_app, "Rowboat did not register on the private accessibility bus", timeout=5)
        app_root = bus.get_object(app, ROOT, introspect=False)
        assert app_root.GetChildren(dbus_interface=PREFIX + "Accessible")
        self.cache = bus.get_object(app, "/org/a11y/atspi/cache", introspect=False)

    def exercise(self):
        self.setup()
        settings = self.data("state")
        # More choices than fit in a dialog. These aliases are never opened.
        for n in range(75):
            settings["connections"].append({**settings["connections"][0], "group": "Team",
                                            "name": f"Warehouse {n:02d}", "id": f"test-{n}"})
        settings["preferences"] = {"interface_font_size": 16.0}
        (self.state / "state.json").write_text(json.dumps(settings))
        self.run("swaymsg", "output", "*", "mode", "960x640")
        with accessibility(self.root, self.env) as (bus, registry):
            try:
                self.start("--connection", "Workshop")
                self.observe(bus, registry)
                if "--dump" in sys.argv:
                    self.dump()
                elif "--focus" in sys.argv:
                    self.long_form()
                    self.workspaces()
                else:
                    self.controls()
                self.quit()
                assert not any(s in self.log.read_text() for s in ["CRITICAL", "invalid cast", "segmentation fault"])
            except Exception:
                if hasattr(self, "cache") and self.app and self.app.poll() is None and "--dump" not in sys.argv:
                    self.dump()
                raise

    def dump(self):
        for n in self.tree():
            if n.name or n.has(Atspi.StateType.FOCUSED):
                print(n)

    def controls(self):
        focused, checked = Atspi.StateType.FOCUSED, Atspi.StateType.CHECKED
        field, dialog = Atspi.Role.ENTRY, Atspi.Role.DIALOG
        self.find("1 open workspace")
        self.find("customers")
        sql = "SELECT :n AS x, :label AS y, 9 AS count, '雪' AS title /* draft */;"
        self.text(sql)
        self.key("Return", "ctrl")
        self.find("Query parameters", dialog)
        self.find("Value for :n", field, focused)
        self.key("Tab", "shift")
        self.find("Text · :n", state=focused)
        self.key("Right")
        self.find("Text · :n", state=checked)
        assert not self.find("Number · :n", state=focused).has(checked)
        self.snap("type")
        self.key("Return")
        self.find("Number · :n", state=checked)
        self.find("Value for :n", field, focused)
        self.text("bad")
        self.key("Tab")
        self.find("Value for :label", field, focused)
        self.text("Café λ")
        self.find("Done").press()
        self.find("requires a JSON number", Atspi.Role.ALERT)
        assert self.find("Value for :n", field, focused).text() == "bad"
        self.snap("alert")
        self.key("a", "ctrl")
        self.paste(" 1")
        self.find("Done").press()
        self.find("requires a JSON number", Atspi.Role.ALERT)
        assert self.find("Value for :n", field, focused).text() == " 1"
        self.key("a", "ctrl")
        self.text("1.002300")
        assert not any(n.role == Atspi.Role.ALERT for n in self.tree())
        self.find("Raw JSON").press()
        raw = self.find("Query parameters · JSON object", field, focused).text()
        assert json.loads(raw) == {"n": 1.0023, "label": "Café λ"}
        assert "1.002300" in raw
        self.find("Fields").press()
        assert self.find("Value for :label", field).text() == "Café λ"
        self.key("Return", "ctrl")
        self.find("Query parameters", dialog)
        assert not self.data("state").get("history"), "Editor shortcut submitted parameter values"
        self.find("Run current statement", Atspi.Role.PUSH_BUTTON).press()
        wait(lambda: len(self.data("state").get("history", [])) == 1, "Run did not finish")
        assert self.data("state")["history"][0]["sql"] == sql
        assert "Café" not in json.dumps(self.data("state"), ensure_ascii=False)
        self.find("History").press()
        self.find("Query history", dialog)
        self.find("SELECT :n AS x")
        self.find("From · YYYY-MM-DD · UTC inclusive", field).focus()
        self.text("2026-01-01")
        assert self.find("From ·", field, focused).text() == "2026-01-01"
        self.find("Through · YYYY-MM-DD · UTC inclusive", field).focus()
        self.text("2027-01-01")
        assert self.find("Through ·", field, focused).text() == "2027-01-01"
        self.find("All", state=checked)
        self.snap("history")
        self.find("History connection · Local / Workshop", state=Atspi.StateType.EXPANDABLE).press()
        self.find("History connection", dialog)
        self.find("Local / Workshop", state=checked)
        self.find("Search connections", field, focused)
        self.key("End")
        self.find("Warehouse 74", state=Atspi.StateType.SELECTED)
        self.snap("choices")
        self.key("Home")
        self.find("All connections", state=Atspi.StateType.SELECTED)
        self.find("Local / Workshop", state=checked)
        self.key("Return")
        self.find("History connection · All connections", state=focused)
        self.key("Down")
        self.text("house 43")
        self.find("Warehouse 43", state=Atspi.StateType.SELECTED)
        self.key("Escape")
        self.find("History connection · All connections", state=focused)
        self.key("Escape")
        assert self.find("SQL editor", field, focused).text() == sql
        self.key("s", "ctrl")
        self.find("Query name", field, focused)
        self.text("Sales — Réunion")
        self.find("Query association · Local / Workshop").press()
        self.find("No association").press()
        self.find("Query association · No association", state=focused)
        assert self.find("Query name", field).text() == "Sales — Réunion"
        self.find("Save named query").press()
        self.find("Saved queries").press()
        self.find("Saved queries", dialog)
        self.find("Sales — Réunion")
        self.find(sql, state=Atspi.StateType.READ_ONLY)
        self.snap("saved")
        self.key("Escape")
        print("AT-SPI: focus, checked choice, validation, JSON, History dates, association, SQL excerpts passed")
        self.long_form()
        self.backup()
        self.workspaces()

    def long_form(self):
        queries = len(self.data("state").get("history", []))
        self.key("t", "ctrl")
        names = [f"p{n}" for n in range(12)]
        self.paste("SELECT " + ", ".join(":" + name for name in names))
        self.key("Return", "ctrl")
        self.find("Value for :p0", state=Atspi.StateType.FOCUSED)
        self.find("Raw JSON").press()
        self.key("a", "ctrl")
        self.paste(json.dumps({n: "text" for n in names[:-1]}))
        self.find("Fields").press()
        last = self.find("Value for :p11", state=Atspi.StateType.FOCUSED)
        _, y, _, height = last.bounds()
        assert 170 <= y and y + height <= 530, (y, height)
        self.snap("last")
        self.scroll(250, 385, -96)
        assert last.bounds()[1] > y, ("The view should stay where the user scrolled it", y, last.bounds())
        self.find("Value for :p0").focus()
        first = self.find("Value for :p0", state=Atspi.StateType.FOCUSED)
        assert 165 < first.bounds()[1] < 515
        for n in range(1, 12):
            self.key("Tab")
            current = self.find(f"Value for :p{n}", state=Atspi.StateType.FOCUSED)
            _, y, _, h = current.bounds()
            assert 165 < y and y + h <= 530, (n, y, h)
        self.find("Done").press()
        self.find("Enter :p11", Atspi.Role.ALERT)
        self.find("Value for :p11", state=Atspi.StateType.FOCUSED)
        self.key("Tab", "shift")
        self.key("End")
        self.key("Return")
        self.find("SQL NULL · :p11", state=Atspi.StateType.CHECKED)
        self.find("Done").press()
        self.find("SQL editor", state=Atspi.StateType.FOCUSED)
        assert len(self.data("state").get("history", [])) == queries
        print("AT-SPI: scroll to first missing parameter, focus and choose NULL without running passed")

    def backup(self):
        snapshot = self.root / "accessibility.sqlite"
        target = str(self.root / "test.sqlite")
        self.command("backup database")
        self.find("Back up database", Atspi.Role.DIALOG)
        self.find("Backup destination", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        assert target in self.find("Choose file · Back up database").name
        self.paste(str(snapshot))
        self.key("Return", "ctrl")
        wait(snapshot.exists, "Backup failed")
        self.find("SQL editor", state=Atspi.StateType.FOCUSED)
        self.command("restore database")
        self.find("Restore database", Atspi.Role.DIALOG)
        field = self.find("Backup to restore", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        assert target in field.name and "replaces the target" in field.name
        assert target in self.find("Choose file · Restore database").name
        self.paste(str(snapshot))
        self.key("Return", "ctrl")
        confirm = self.find("to confirm restore", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        assert target in confirm.name and "replaces the target" in confirm.name
        self.snap("restore")
        self.key("Escape")
        self.find("SQL editor", state=Atspi.StateType.FOCUSED)
        print("AT-SPI: backup/restore path, file chooser, warning and review without execution passed")

    def workspaces(self):
        queries = len(self.data("state").get("history", []))
        focused, checked = Atspi.StateType.FOCUSED, Atspi.StateType.CHECKED
        self.find("1 open workspace", state=Atspi.StateType.EXPANDABLE).press()
        self.find("Workspaces and windows", state=Atspi.StateType.EXPANDED)
        self.find("Workshop", state=checked)
        self.find("New workspace", state=focused).press()
        self.find("Connections", Atspi.Role.DIALOG)
        self.find("Connection URL… ·").press()
        self.find("Connection URL", Atspi.Role.ENTRY, focused)
        secret = "do-not-expose"
        self.paste(f"postgresql://test:{secret}@localhost/test")
        masked = self.find("Connection URL", Atspi.Role.ENTRY).text()
        assert len(masked) > len(secret) and set(masked) == {"•"}
        assert all(secret not in n.name and secret not in n.description for n in self.tree())
        self.key("Escape")
        self.find("Write SQL offline").press()
        self.find("2 open workspaces")
        self.key("F10")
        self.find("Offline", state=checked)
        self.find("New workspace", state=focused)
        self.key("Down")
        self.find("Move workspace", state=focused)
        self.run("swaymsg", "output", "*", "mode", "2120x768")
        self.run("swaymsg", "focus_on_window_activation", "smart")
        self.key("Return")
        wait(lambda: self.windows() == 2, "Second window failed to open")
        wait(lambda: len([n for n in self.tree() if n.role == Atspi.Role.FRAME]) == 2, "Second frame missing")
        self.find("SQL editor", state=focused)
        assert sum(n.has(focused) for n in self.tree()) == 1
        assert sum(n.role == Atspi.Role.FRAME and n.has(Atspi.StateType.ACTIVE) for n in self.tree()) == 1
        self.key("F10")
        self.find("Move workspace to main window").press()
        wait(lambda: self.windows() == 1, "Reattachment failed")
        wait(lambda: len([n for n in self.tree() if n.role == Atspi.Role.FRAME]) == 1, "Stale accessibility frame")
        self.find("SQL editor", state=focused)
        assert len(self.data("state").get("history", [])) == queries
        print("AT-SPI: private URL masking, two workspaces, menu focus, window creation and retirement passed")


if __name__ == "__main__":
    grid["run"](Driver)
