#!/usr/bin/env python3
"""Native portable connections: held I/O, private exports and reviewed imports."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import runpy
import subprocess as sp

forms = runpy.run_path(str(Path(__file__).with_name("session-fields-tests.py")))
grid, wait, Atspi = forms["grid"], forms["wait"], forms["Atspi"]
button, dialog, field = forms["button"], forms["dialog"], forms["field"]


class Driver(forms["Driver"]):
    def snap(self, name):
        return grid["desktop"]["Driver"].snap(self, "profile-files-" + name)

    def app_env(self):
        return dict(super().app_env(), LD_PRELOAD=str(self.fixture))

    def press(self, label, last=False):
        def match():
            items = [n for n in self.tree() if n.role == button and n.name == label]
            if last and items:
                return max(items, key=lambda n: n.bounds()[0])
            return items[0] if items else None
        wait(match, f"Missing button {label!r}", 3).press()

    @contextmanager
    def delayed(self, action):
        hold, waiting = self.state / "hold", self.state / "waiting"
        waiting.unlink(missing_ok=True)
        hold.touch()
        try:
            self.press(action)
            wait(waiting.exists, f"Missing held {action} request")
            yield
            assert hold.exists() and self.app.poll() is None
        finally:
            hold.unlink(missing_ok=True)

    def choose(self, label, path):
        (self.root / "next").write_text(str(path))
        self.press(label + "…")
        self.find(label + " connections", dialog)
        self.find("Browse", button).press()
        wait(lambda: self.find("Connection document", field).text() == str(path), "Incorrect document path")

    def narrow(self):
        """Keep the actual large-font controls reachable at the smallest review size."""
        self.run("swaymsg", "output", "*", "mode", "800x480")
        self.open()
        self.find("Find a connection", field, Atspi.StateType.FOCUSED)
        self.key("End")
        self.find("Reports", button, Atspi.StateType.SELECTED)
        self.key("Return")
        self.find("Open workspace", button, Atspi.StateType.FOCUSED)
        self.snap("large-type")
        grip = self.find("Resize dialog", button)
        grip.focus()
        for _ in range(4):
            self.key("Left")
            self.key("Up")
        self.snap("narrow")
        def inside(*labels):
            x, y, w, h = self.find("", dialog).bounds()
            for label in labels:
                matches = [n for n in self.tree() if n.role == button and label in n.name and n.bounds()[0] >= x]
                assert len(matches) == 1, (label, matches)
                bx, by, bw, bh = matches[0].bounds()
                assert x <= bx < bx+bw <= x+w and y <= by < by+bh <= y+h, (label, (x,y,w,h), matches[0].bounds())
        inside("Edit", "Remove…", "Export…", "Open workspace")
        self.press("Export…", last=True)
        self.find("Selected profile: Reports")
        dest = self.root / "selected.json"
        self.change("Connection document", str(dest))
        self.press("Export")
        self.find("Exported 1 connection")
        assert [p["name"] for p in json.loads(dest.read_bytes())["connections"]] == ["Reports"]
        source = self.root / "paging.json"
        doc = json.loads((self.state / "outgoing.json").read_bytes())
        doc["connections"] = [dict(doc["connections"][1], name=f"Reports {n}", id=f"row-{n}")
                              for n in range(1, 9)]
        source.write_text(json.dumps(doc))
        self.choose("Import", source)
        self.press("Preview")
        self.find("Import 8", button)
        inside("Cancel", "Import 8")
        def visible(n):
            item = self.find(f"{n} of 8 · Reports {n}")
            view = self.find("Import connections", dialog).bounds()
            x, y, w, h = item.bounds()
            assert view[0] <= x < x+w <= view[0]+view[2] and view[1] <= y < y+h <= view[1]+view[3] and h >= 75, item.bounds()
            assert "SSH: jump@jump.example:22" in item.name and "TLS: verify-full" in item.name
        visible(1)
        for n in range(2, 9):
            self.find("Next preview page", button).press()
            visible(n)
        self.snap("narrow-import")
        self.key("Page_Up")
        visible(7)
        self.find("First", button).press()
        visible(1)
        self.key("Page_Down")
        visible(2)
        self.find("Last", button).press()
        visible(8)
        self.key("Escape")
        self.quit()
        print("800x480 at 16 px: resized actions, selected export, keyboard and pointer paging across 8 profiles")

    def export(self):
        path = self.state / "outgoing.json"
        self.choose("Export", path)
        with self.delayed("Export"):
            assert not path.exists()
            self.find("Waiting for the file to be saved")
            self.key("Escape")
            self.find("Export connections", dialog)
            self.run("swaymsg", "[con_id=__focused__]", "kill")
            self.find("Wait for the connections export", Atspi.Role.ALERT)
            self.snap("waiting")
            assert not path.exists()
        self.find("Exported 2 connections")
        raw = path.read_bytes()
        assert path.stat().st_mode & 0o777 == 0o600
        assert b"local-key-" not in raw and b"password" not in raw
        doc = json.loads(raw)
        assert doc["version"] == 2 and doc["format"] == "rowboat-connections"
        local, network = doc["connections"]
        assert local["file"]["path"] == str(self.root / "test.sqlite")
        assert network["host"] == "reports.example" and network["ssl_mode"] == "verify-full"
        assert network["ssh"] == dict(username="jump", host="jump.example", port=22)
        assert network["read_only"]
        self.choose("Export", path)
        self.press("Export")
        self.find("existing files are preserved", Atspi.Role.ALERT)
        assert path.read_bytes() == raw
        self.key("Escape")
        self.find("Reports", button).press()
        self.find("Reports", dialog)
        self.press("Export…", last=True)
        self.find("Selected profile: Reports")
        single = self.root / "single.json"
        self.change("Connection document", str(single))
        self.press("Export")
        self.find("Exported 1 connection")
        assert json.loads(single.read_bytes())["connections"] == [network]
        print("Export: private single/all profiles, TLS/SSH path omission, held publication, close guard and no overwrite")
        return doc

    def reject(self, path, expected):
        self.change("Connection document", str(path))
        self.press("Preview")
        self.find(expected, Atspi.Role.ALERT)
        self.without("hidden-secret", "Import 1")
        assert len(self.data("state")["connections"]) == 2

    def preview(self, doc):
        incoming = self.state / "incoming.json"
        incoming.write_text(json.dumps(doc))
        self.choose("Import", incoming)
        with self.delayed("Preview"):
            self.find("Reading connections")
            self.press("Cancel")
            self.find("Connections", dialog)
            self.press("Import…")
            self.change("Connection document", "unrelated.json")
            assert self.find("Connection document", field).text() == "unrelated.json"
            self.without("Import 2")
        empty = self.root / "empty.json"
        empty.write_text(json.dumps(dict(doc, connections=[])))
        self.reject(empty, "no connections")
        bad = self.root / "bad.json"
        bad.write_text(json.dumps(dict(doc, connections=[dict(doc["connections"][1], password="hidden-secret")])))
        self.reject(bad, "passwords are not permitted")
        bad.write_bytes(b"\xff")
        self.reject(bad, "UTF-8")
        fifo = self.root / "pipe"
        os.mkfifo(fifo)
        self.reject(fifo, "regular")
        boundary = self.root / "limit.json"
        payload = json.dumps(doc).encode().ljust(5 * 1024 * 1024)
        boundary.write_bytes(payload + b" ")
        self.reject(boundary, "5 MiB")
        boundary.write_bytes(payload)
        self.press("Preview")
        self.find("Import 2", button)
        self.change("Connection document", str(incoming))
        self.without("Import 2")
        with self.delayed("Preview"):
            self.change("Connection document", str(empty))
            self.find("Preview", button)
            self.without("Import 2")
        self.press("Preview")
        self.find("no connections", Atspi.Role.ALERT)
        self.without("Import 2")
        self.key("Escape")
        print("Import: cancelled and superseded reads, fresh form input, secret rejection, FIFO, UTF-8 and exact 5 MiB limit")

    def merge(self, doc):
        source = self.root / "portable 雪.json"
        one, two = doc["connections"]
        profiles = [dict(two if i % 2 else one, name=f"Ledger {i:04}", id=f"external{i}") for i in range(1007)]
        source.write_text(json.dumps(dict(doc, connections=profiles)))
        self.choose("Import", source)
        self.press("Preview")
        self.find("Import 1007", button)
        self.find("Ledger 0000")
        self.without("Ledger 1006")
        assert len(self.tree()) < 220
        self.snap("review")
        self.press("Last")
        self.find("Ledger 1006")
        self.without("Ledger 0000")
        self.snap("last")
        self.press("First")
        self.find("Ledger 0000")
        self.run("swaymsg", "output", "*", "mode", "800x540")
        self.find("Last", button).press()
        self.find("Ledger 1006")
        self.snap("compact")
        assert len(self.data("state")["connections"]) == 2
        source.write_text(json.dumps(doc))
        self.press("Import 1007")
        self.find("Imported 1007 connections")
        saved = self.data("state")["connections"]
        assert len(saved) == len({p["id"] for p in saved}) == 1009
        assert not {p["id"] for p in saved}.intersection(p["id"] for p in profiles)
        for p, q in zip(saved[2:], profiles, strict=True):
            assert all(p[k] == q[k] for k in ("engine", "name", "read_only", "group"))
        assert saved[0]["id"] == "workshop-test" and saved[1]["ssl_key"] == "/local-key-client"
        assert (self.state / "state.json").stat().st_mode & 0o777 == 0o600
        assert not self.data("state").get("history")
        assert not self.data().get("workspaces")
        self.quit()
        self.open()
        self.find("Connections", dialog)
        self.browse()
        self.change("Find a connection", "Ledger 1006")
        self.find("Ledger 1006", button).press()
        self.find("Ledger 1006", dialog)
        self.without("Ledger 0000")
        self.snap("search")
        self.find("Edit", button).press()
        self.find("Connection settings", dialog)
        self.change("Connection name", "Keep this field intact")
        self.key("n", "ctrl")
        self.key("t", "ctrl")
        self.find("Connection settings", dialog)
        assert self.find("Connection name", field).text() == "Keep this field intact"
        for name in ("Write SQL offline", "Import…", "Export…", "Local / Ledger 1006"):
            assert not self.find(name).has(Atspi.StateType.ENABLED)
        self.key("Escape")
        self.find("Find a connection", field, Atspi.StateType.FOCUSED)
        self.quit()
        assert self.data("state")["connections"] == saved
        print("Review: virtualized all 1,007 profiles, checked last target, preserved reviewed data across replacement and restart")

    def browse(self):
        self.find("Find a connection", field, Atspi.StateType.FOCUSED)
        self.find("Local / Ledger 0000", button)
        self.without("Ledger 1005", "Ledger 0501")
        assert len(self.tree()) < 150
        self.key("End")
        self.find("Team / Reports", button, Atspi.StateType.SELECTED)
        self.without("Ledger 0000")
        self.key("Up")
        self.find("Team / Ledger 1005", button, Atspi.StateType.SELECTED)
        self.key("Page_Up")
        assert not self.find("Ledger 1005", button).has(Atspi.StateType.SELECTED)
        self.key("Home")
        self.find("Local / Ledger 0000", button, Atspi.StateType.SELECTED)
        self.key("Page_Down")
        self.key("Down")
        self.snap("browse")
        self.key("End")
        self.key("Return")
        self.find("Reports", dialog)
        self.find("Open workspace", button, Atspi.StateType.FOCUSED)
        self.key("Escape")
        self.find("Find a connection", field, Atspi.StateType.FOCUSED)
        self.paste("TEAM reports.example 1005")
        self.find("Ledger 1005", button, Atspi.StateType.SELECTED)
        self.key("Return")
        self.find("Ledger 1005", dialog)
        self.key("Escape")
        self.find("Find a connection", field, Atspi.StateType.FOCUSED)
        self.change("Find a connection", "workshop-test")
        self.find("No matches")
        self.without("Ledger 1005")
        assert not self.data().get("workspaces")
        print("Saved profiles: grouped keyboard browsing and multi-word filtering in 800x540 without opening a session")

    def exercise(self):
        self.setup()
        state = self.data("state")
        state["connections"].append(dict(
            id="reports", name="Reports", group="Team", engine="Postgres", username="reader",
            host="reports.example", database="reporting", port=5432, read_only=True, color="blue",
            ssl_mode="verify-full", ssl_ca="/local-key-ca", ssl_cert="/local-key-cert", ssl_key="/local-key-client",
            ssh=dict(username="jump", host="jump.example", port=22, identity_file="/local-key-jump")))
        (self.state / "state.json").write_text(json.dumps(state))
        self.helper("zenity", 'cat "$XDG_RUNTIME_DIR/next"\n')
        self.helper("secret-tool", 'touch "$XDG_RUNTIME_DIR/credential-access"\nexit 2\n')
        self.fixture = self.root / "hold-profiles.so"
        sp.run(["cc", "-Wall", "-Wextra", "-Werror", "-shared", "-fPIC",
                Path(__file__).with_name("hold-profiles.c"), "-o", self.fixture], check=True)
        with self.registry():
            self.open()
            doc = self.export()
            self.preview(doc)
            self.merge(doc)
            state = self.data("state")
            state["preferences"] = {"interface_font_size": 16.0}
            (self.state / "state.json").write_text(json.dumps(state))
            self.narrow()
            assert self.data("state")["connections"] == state["connections"]
        assert not (self.root / "credential-access").exists()
        assert "hidden-secret" not in self.log.read_text()


if __name__ == "__main__":
    grid["run"](Driver)
