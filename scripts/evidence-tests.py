#!/usr/bin/env python3
"""Exercise plan handoff and evidence changes with isolated databases and a fake agent."""
import argparse
import json
from pathlib import Path
import runpy

agents = runpy.run_path(str(Path(__file__).with_name("assistant-tests.py")))
at = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
grid, wait, Atspi = at["grid"], at["wait"], at["Atspi"]
button, field, dialog = Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY, Atspi.Role.DIALOG
box, focused, checked = Atspi.Role.CHECK_BOX, Atspi.StateType.FOCUSED, Atspi.StateType.CHECKED


class Driver(at["Driver"]):
    endpoint = ()
    setup_agent = agents["Driver"].setup_agent
    requests = agents["Driver"].requests
    request = agents["Driver"].request
    private = agents["Driver"].private
    message = staticmethod(agents["Driver"].message)

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return at["desktop"]["Driver"].snap(self, f"evidence-{engine}-{name}")

    def context(self):
        self.find("Review shared context", dialog)
        return self.find("Shared context", field).text()

    def redaction(self, text):
        self.find("Shared context", field).focus()
        self.key("a", "ctrl")
        self.paste(text)
        assert self.context() == text

    def evidence(self):
        self.find("Assistant question", field, focused)
        self.key("Escape")
        self.table()
        self.find("Structure", button).press()
        self.find("Copy DDL", button)
        if self.pg:
            self.command("server metrics")
            self.find("Server metrics", dialog)
            self.find("Copy JSON", button).press()
            sample = json.loads(self.run("wl-paste", "-n"))
            self.key("Escape")
        self.command("show sql editor")
        original = self.find("SQL editor", field).text()
        self.command("open AI assistant")
        for name, fragment in [("Help write SQL", "Help me write SQL"),
                               ("Explain current SQL", "Explain the selected"),
                               ("Understand these results", "Explain these results")]:
            self.find(name, button).press()
            assert self.find("Assistant question", field, focused).text().startswith(fragment)
        self.find("Selected cells", box).press()
        self.find("Context · Values", button).press()
        self.find("Values · Advice only", Atspi.Role.LABEL)
        assert not any(n.role == box and n.name == "Selected cells" for n in self.tree())
        self.find("Context · Values", button).press()
        self.find("Selected cells", box, checked).press()
        assert self.find("SQL editor", field).text() == original
        self.snap("shortcuts")
        self.find("Load query plan", button).press()
        self.find("Estimated plan" if self.pg else "Query strategy")
        self.find("AI review", button).press()
        plain = json.loads(self.context())
        assert "SELECT id" in plain["sql"] and "FROM customers" in plain["sql"]
        assert plain["schema_and_indexes"] is None and plain["existing_metric_sample"] is None
        self.find("Schema and indexes", box).press()
        self.find("Schema and indexes", box, checked)
        with_schema = json.loads(self.context())
        assert with_schema["schema_and_indexes"]["selected_table"]["name"] == "customers"
        assert with_schema["schema_and_indexes"]["structure"]["columns"][0]["name"] == "id"
        if self.pg:
            self.find("Last metric sample", box).press()
            self.find("Last metric sample", box, checked)
            current = json.loads(self.context())["existing_metric_sample"]
            assert current["sampled_at_unix_ms"] == sample["sampled_at_unix_ms"]
            assert current["metrics"] == sample["metrics"]
            self.find("Last metric sample", box).press()
        else:
            self.find("No metric sample")
        self.snap("preview")
        private = "Only my redaction · Δ"
        self.redaction(private)
        self.find("Schema and indexes", box).press()
        self.find("Evidence changed", Atspi.Role.ALERT)
        assert not any(n.role == button and "Send" in n.name for n in self.tree())
        assert self.context() == private
        self.snap("redaction")
        self.key("Escape")
        self.find("Review context", button).press()
        assert self.context() == private
        self.find("Update preview (replaces edits)", button).press()
        assert json.loads(self.context()) == plain
        assert "North Star" not in self.context()
        assert not self.requests() and not (self.root / "checked").exists()
        self.history(1)
        message = "Look for an index. Review only."
        self.redaction(message)
        self.find("Send to Codex", button).press()
        request = self.request(1)
        assert self.message(request) == message and "profile" not in request
        wait(lambda: not Path(request["dir"]).exists(), "The agent still owns its private directory")
        self.find("Copy SQL suggestion 1", button).press()
        sql = self.run("wl-paste", "-n")
        assert sql == ("SELECT region, count(*) AS customers\nFROM customers\n"
                       "GROUP BY region\nORDER BY customers DESC;"), sql
        self.find("Full answer", button).press()
        self.find("Agent answer", dialog)
        self.find("Open SQL 1 of 1", button).press()
        result = self.find("SQL editor", field, focused).text()
        assert result.startswith("-- AI-generated suggestion: unverified.") and result.endswith(sql)
        self.history(1)
        assert len(self.requests()) == 1
        self.quit()
        self.private(private, message, "Explain these results", "sampled_at_unix_ms")
        print("Local presets, explicit estimate, frozen schema and metrics, redaction, exact send and passive SQL passed")

    def exercise(self):
        with at["accessibility"](self.root, self.env) as registry:
            self.setup_agent(*self.endpoint, enabled=True)
            self.observe(*registry)
            try:
                self.evidence()
            except Exception:
                if self.app and self.app.poll() is None:
                    self.dump()
                raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Driver)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
            Driver.endpoint = db
            grid["run"](Driver)
