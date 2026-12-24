#!/usr/bin/env python3
"""Verify assistant keyboard, privacy and lifetime behavior with a stalled local fixture."""
import json
from pathlib import Path
import runpy
import time

evidence = runpy.run_path(str(Path(__file__).with_name("evidence-tests.py")))
at, grid, wait = evidence["at"], evidence["grid"], evidence["wait"]
Atspi = at["Atspi"]
button, field, dialog = Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY, Atspi.Role.DIALOG
box, focused, checked = Atspi.Role.CHECK_BOX, Atspi.StateType.FOCUSED, Atspi.StateType.CHECKED
resolution = evidence["agents"]["dialog"]["resolution"]


class Driver(evidence["Driver"]):
    def snap(self, name):
        return at["desktop"]["Driver"].snap(self, "conversation-" + name)

    def policy(self):
        return self.data("state")["preferences"]["ai"]

    def check_shortcuts(self):
        self.find("Assistant question", field, focused)
        self.paste("Explain only what I attached.")
        sql = self.find("SQL editor", field).text()
        self.find("SQL & errors", box, checked).press()
        self.find("Selected cells", box).focus()
        self.key("Return", "ctrl")
        self.key("Return", "ctrl", "shift")
        self.find("Selected cells", box, focused)
        self.key("space")
        self.find("Selected cells", box, checked)
        self.find("Context · Values", button).focus()
        self.key("Return")
        assert not any(n.role == box for n in self.tree())
        self.key("Return")
        assert not self.find("SQL & errors", box).has(checked)
        self.find("Context · Values", button).press()
        self.find("Close AI sidebar", button).press()
        self.command("open AI assistant")
        assert self.find("Assistant question", field, focused).text() == "Explain only what I attached."
        assert not any(n.role == box for n in self.tree())
        self.find("Context · Values", button).press()
        self.find("Selected cells", box, checked)
        assert not self.find("SQL & errors", box).has(checked)
        self.find("Allow investigation", button).press()
        self.find("Cancel", button, focused)
        self.key("Return", "ctrl")
        self.find("Trust this agent")
        assert not self.policy()["investigation_connections"]
        self.key("Escape")
        self.find("Assistant question", field, focused)
        assert not self.policy()["investigation_connections"]
        self.find("Allow investigation", button).press()
        self.find("Allow investigation", button).press()
        assert self.policy()["investigation_connections"] == ["workshop-test"]
        self.find("Assistant question", field, focused)
        self.key("Return", "ctrl")
        value = json.loads(self.context())
        assert value["query"]["sql"] is None and value["result"]["source"] is None
        assert value["result"]["selected_cells"][0]["value"] == {"Text": "North Star"}
        self.redaction("Only this evidence · 雪")
        self.key("Escape")
        assert self.find("SQL editor", field).text() == sql
        self.history(1)
        assert not self.requests()

    def check_summary(self):
        resolution(self, 960, 640)
        context = self.find("Context · Pinned · Values · Trusted", button)
        x, y, w, h = context.bounds()
        label = self.find("Pinned · Values · Trusted", Atspi.Role.LABEL)
        a, b, c, d = label.bounds()
        assert x + w <= a and a + c <= 960 and abs((y + h / 2) - (b + d / 2)) < 4
        self.run("swaymsg", "seat", "seat0", "cursor", "set", str(a + c // 2), str(b + d // 2))
        self.find("Pinned context.", Atspi.Role.LABEL)
        self.snap("narrow")
        self.run("swaymsg", "seat", "seat0", "cursor", "set", "20", "20")
        wait(lambda: not any(n.role == Atspi.Role.LABEL and "Pinned context." in n.name
                             for n in self.tree()), "Context hint stayed open")
        self.find("Revoke investigation", button).press()
        assert not self.policy()["investigation_connections"]
        self.find("Review context", button).press()
        assert self.context() == "Only this evidence · 雪"
        resolution(self, 1280, 800)

    def check_request(self):
        (self.root / "stall").touch()
        self.find("Review full request", button).press()
        request = self.find("Assistant message", field).text()
        assert "North Star" not in request and "Only this evidence" in request
        self.find("Send to Codex", button).press()
        req = self.request(1)
        assert self.message(req) == request and "profile" not in req
        self.find("Stop request", button, focused)
        self.find("Partial answer.")
        assert not any("View sent request" in n.name for n in self.tree())
        self.find("Context · Values", button).focus()
        self.key("Return")
        self.find("Request in progress.", Atspi.Role.LABEL)
        self.find("Waiting for Codex")
        self.snap("streaming")
        self.find("View sent request", button).press()
        self.find("Sent request", dialog)
        self.find("Assistant message", field, focused)
        self.key("a", "ctrl")
        self.paste("Do not edit a submitted message")
        self.key("Return", "ctrl")
        assert self.find("Assistant message", field).text() == request
        assert len(self.requests()) == 1 and Path(req["dir"]).exists()
        self.key("Escape")
        self.find("Stop request", button, focused)
        self.key("Escape")
        wait(lambda: not Path(req["dir"]).exists() and not Path(f'/proc/{req["pid"]}').exists(),
             "Escape left the agent or temporary files behind")
        self.find("Request cancelled.")
        self.find("Assistant question", field, focused)
        assert not any(n.role == button and "Copy SQL" in n.name for n in self.tree())
        self.key("Escape")
        self.history(1)
        assert len(self.requests()) == 1

    def check_provider(self):
        self.command("open AI assistant")
        self.find("Settings", button).press()
        self.find("Preferences", dialog)
        assert self.find("Executable", field).text() == str(self.agent)
        assert self.find("Model ID", field).text() == "fixture"
        self.find("Codex").press()
        assert self.find("Executable", field).text() == str(self.agent)
        self.find("Claude Code").press()
        assert self.find("Executable", field).text() == self.find("Model ID", field).text() == ""
        self.key("Escape")
        assert self.policy()["executable"] == str(self.agent) and self.policy()["model"] == "fixture"
        assert self.policy()["provider"] == "codex" and len(self.requests()) == 1

    def evidence(self):
        try:
            self.check_shortcuts()
            self.check_summary()
            self.check_request()
            self.check_provider()
        except Exception:
            if self.app and self.app.poll() is None:
                self.snap("failure")
            raise
        self.quit()
        self.private("Explain only", "Only this evidence", "Partial answer", "Do not edit")
        print("Assistant focus, collapsed exclusions, consent, narrow badges, locked request, cancellation and provider draft passed")


if __name__ == "__main__":
    grid["run"](Driver)
