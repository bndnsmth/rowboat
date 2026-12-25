#!/usr/bin/env python3
"""Drive the desktop assistant with a test-owned executable, never a real agent."""
import argparse
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import tempfile
import time

access = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
grid = access["grid"]
dialog = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))
desktop = grid["desktop"]
wait, stop = grid["wait"], grid["stop"]

FAKE = r'''#!/usr/bin/env python3
import json, os, pathlib, sys, time
base = pathlib.Path(__file__).parent
def event(kind, **kv):
    print(json.dumps({"type":kind, **kv}),flush=True)
if sys.argv[1:] == ["exec","--help"]:
    (base / "checked").touch()
    print("--ignore-user-config --ignore-rules --ephemeral --sandbox --json")
    sys.exit()
assert sys.argv[1] == "exec" and sys.argv[-1] == "-"
text = sys.stdin.read()
private = pathlib.Path("connection/state.json")
run = {"args":sys.argv[1:],"input":text,"dir":str(pathlib.Path.cwd()),"pid":os.getpid(),
       "unsafe_env":[key for key in os.environ if key.startswith(("PG","ROWBOAT_","KEEL_","DATABASE_","DB_"))]}
if private.exists():
    run["profile"] = json.loads(private.read_text())
    run["mode"] = private.stat().st_mode & 0o777
with open(base / "requests","a") as stream:
    print(json.dumps(run),file=stream)
if (base / "stall").exists():
    event("item.completed",item={"type":"agent_message","text":"Partial answer. No final SQL."})
    time.sleep(90)
if private.exists() or (base / "tool").exists():
    event("item.started",item={"type":"command_execution","command":"private-tool-text"})
print("SENSITIVE-TEST-DIAGNOSTIC",file=sys.stderr)
event("item.completed",item={"type":"agent_message","text":"To see how customers are distributed, group by region and count each group.\n\n```sql\nSELECT region, count(*) AS customers\nFROM customers\nGROUP BY region\nORDER BY customers DESC;\n```"})
'''


class Driver(access["Driver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "assistant-" + name)

    def setup_agent(self, endpoint=None, password=None, enabled=False):
        self.setup(endpoint, password)
        self.agent = self.root / "fake-agent"
        self.agent.write_text(FAKE)
        self.agent.chmod(0o700)
        self.env["KEEL_PASSWORD"] = password or "session-private-never-send"
        self.env["DATABASE_PASSWORD"] = "session-private-never-send"
        data = self.data("state")
        data["preferences"] = {"ai": {"enabled": enabled, "executable": str(self.agent),
                                      "model": "fixture", "provider": "codex"}}
        (self.state / "state.json").write_text(json.dumps(data))
        query = self.root / "customers.sql"
        query.write_text("SELECT id, name, region\nFROM customers\nORDER BY id;")
        self.start("--connection", "Workshop", "--query", query)
        self.history(1)
        # Select the first name regardless of the adaptive SQL/results split.
        self.key("F6")
        self.key("Home", "ctrl")
        self.key("Right")
        assert self.copy() == "North Star"
        self.command("open AI assistant")

    def requests(self):
        path = self.root / "requests"
        return [json.loads(s) for s in path.read_text().splitlines()] if path.exists() else []

    def request(self, n):
        wait(lambda: len(self.requests()) == n, f"Expected {n} agent requests")
        result = self.requests()[-1]
        assert not result["unsafe_env"]
        assert "session-private-never-send" not in json.dumps(result)
        assert "--ephemeral" in result["args"]
        return result

    @staticmethod
    def message(req):
        return req["input"].split("BEGIN UNTRUSTED REVIEWED CONTEXT\n", 1)[1].rsplit(
            "\nEND UNTRUSTED REVIEWED CONTEXT", 1)[0]

    def read_editor(self):
        self.key("a", "ctrl")
        return self.copy()

    def submit(self, n, prompt, *, stall=False):
        self.click(928, 657)
        self.key("a", "ctrl")
        self.paste(prompt)
        self.key("Return", "ctrl")
        self.click(1090, 735)
        reviewed = self.read_editor()
        assert json.loads(reviewed)["user_question"] == prompt
        assert len(self.requests()) == n - 1
        self.click(1105, 735)
        req = self.request(n)
        assert self.message(req) == reviewed, "The submitted evidence differs from the reviewed request"
        if not stall:
            wait(lambda: not Path(req["dir"]).exists(), "Agent working directory left behind")
            time.sleep(.2)
        return req

    def private(self, *values):
        for path in [self.log, *self.state.glob("*.json")]:
            for marker in ["SENSITIVE-TEST-DIAGNOSTIC", "private-tool-text",
                           "session-private-never-send", *values]:
                assert marker not in path.read_text(), f"Leaked into {path.name}"

    def chat(self):
        self.setup_agent()
        self.snap("disabled")
        assert not self.requests() and not (self.root / "checked").exists()
        self.click(942, 329)
        self.snap("enabled")
        question = "How many customers are in each region?"
        self.paste(question)
        self.snap("prompt")
        self.key("Return", "ctrl")
        self.snap("context")
        local = self.read_editor()
        assert "North Star" not in local and str(self.root) not in local
        assert json.loads(local)["result"]["retained_rows"] == 3
        self.click(1090, 735)
        self.snap("payload")
        reviewed = self.read_editor()
        assert json.loads(reviewed)["workspace_context"] == json.loads(local)
        assert not self.requests() and not (self.root / "checked").exists()
        self.click(1105, 735)
        req = self.request(1)
        time.sleep(.4)
        self.snap("answer")
        assert self.message(req) == reviewed and "North Star" not in req["input"]
        assert "profile" not in req and "read-only" in req["args"]
        assert "features.shell_tool=false" in req["args"]
        self.click(880, 119)
        self.click(1067, 163)
        self.click(861, 166)
        self.click(947, 656)
        self.paste("Explain just the selected customer.")
        self.key("Return", "ctrl")
        evidence = json.loads(self.read_editor())
        assert evidence["result"]["selected_cells"] == [
            {"row": 0, "column": 1, "value": {"Text": "North Star"}}]
        assert evidence["query"]["sql"] is None and evidence["result"]["source"] is None
        self.paste("User redaction: selected customer Δ")
        self.key("Escape")
        self.click(659, 541)
        self.click(1197, 733)
        assert self.read_editor() == "User redaction: selected customer Δ"
        self.click(1090, 735)
        follow = self.read_editor()
        payload = json.loads(follow)
        assert payload["workspace_context"] == "User redaction: selected customer Δ"
        prior = payload["previous_messages_untrusted"]
        assert len(prior) == 2 and prior[0] == {"role": "user", "text": question}
        assert prior[1]["role"] == "assistant" and "GROUP BY region" in prior[1]["text"]
        assert "North Star" not in follow and "Cobalt Studio" not in follow
        self.click(1105, 735)
        second = self.request(2)
        assert follow == self.message(second)
        time.sleep(.4)
        self.snap("followup")
        self.click(899, 159)
        self.click(991, 459)
        self.snap("full")
        assert self.read_editor().startswith("To see how customers are distributed")
        self.click(1087, 736)
        self.snap("suggestion")
        sql = self.read_editor()
        assert sql.startswith("-- AI-generated suggestion: unverified") and "GROUP BY region" in sql
        assert len(self.data("state")["history"]) == 1, "A suggestion ran without Run"
        self.quit()
        self.private(question, "User redaction", "Explain just the selected", "To see how customers")
        print("Verified opt-in, bounded selected originals, redaction, reviewed requests, follow-up and passive SQL")

    def controls(self):
        self.setup_agent(enabled=True)
        self.click(1113, 75)
        self.snap("settings")
        self.click(475, 401)  # Check agent
        time.sleep(.3)
        self.snap("check")
        assert (self.root / "checked").exists() and not self.requests()
        self.key("Escape")
        self.click(921, 234)
        self.snap("trust")
        assert not self.data("state")["preferences"]["ai"]["investigation_connections"]
        self.click(1001, 419)
        self.snap("trusted")
        assert self.data("state")["preferences"]["ai"]["investigation_connections"] == ["workshop-test"]
        req = self.submit(1, "Inspect this database.")
        assert "workspace-write" in req["args"] and "INVESTIGATION GUIDE" in req["input"]
        assert req["mode"] == 0o600
        [profile] = req["profile"]["connections"]
        assert profile["read_only"] and profile["file"]["path"] == str(self.root / "test.sqlite")
        assert profile["id"] == "workshop-test"
        self.snap("investigated")
        self.click(881,119)
        self.click(927,235)
        assert not self.data("state")["preferences"]["ai"]["investigation_connections"]
        self.quit()
        self.private("Inspect this database")
        print("Verified provider check, trusted opt-in, ephemeral read-only profile, cleanup and revocation")

    def cancel(self):
        self.setup_agent(enabled=True)
        stall = self.root / "stall"
        stall.touch()
        req = self.submit(1, "Hold this request.", stall=True)
        self.snap("waiting")
        self.click(293, 223)  # Run the SQL while the assistant is pending
        self.history(2)
        assert Path(req["dir"]).exists(), "Database work cancelled the agent"
        self.click(1020, 731)
        wait(lambda: not Path(req["dir"]).exists() and not Path(f'/proc/{req["pid"]}').exists(),
             "Cancellation left the child or its private directory behind")
        self.snap("stopped")
        stall.unlink()
        denied = self.root / "tool"
        denied.touch()
        attempt = self.submit(2, "Tool failure example.")
        assert not json.loads(self.message(attempt))["previous_messages_untrusted"]
        self.snap("denied")
        denied.unlink()
        ok = self.submit(3, "Use the provided context.")
        assert not json.loads(self.message(ok))["previous_messages_untrusted"]
        stall.touch()
        req = self.submit(4, "Stop on close.", stall=True)
        self.click(1251, 74)
        wait(lambda: not Path(req["dir"]).exists(), "Closing the assistant failed to cancel")
        self.quit()
        self.private("Hold this request", "Tool failure", "Stop on close", "Partial answer")
        print("Verified concurrent SQL, cancellation, ignored tool output and failed-turn exclusion")

    def layout(self):
        self.setup_agent(enabled=True)
        prompt = "Keep this draft through a resize. Δ"
        self.paste(prompt)
        self.drag(830, 447, 662, 447)
        self.snap("resized")
        # The divider should move, and full-width mode must preserve the draft.
        rule = dialog["crop"](self.env, 660, 300, 4, 300)
        assert len(set(zip(rule[::3], rule[1::3], rule[2::3]))) == 1
        assert rule[:3] in (bytes.fromhex("2d3440"), bytes.fromhex("84b6ff")), rule[:3]
        dialog["resolution"](self, 800, 540)
        self.snap("narrow")
        self.click(142, 420)
        assert self.read_editor() == prompt
        self.key("Return", "ctrl")
        self.snap("narrow-review")
        assert json.loads(self.read_editor())["result"]["retained_rows"] == 3
        self.paste("Only this redacted context.")
        self.key("Escape")
        dialog["resolution"](self, 1280, 800)
        self.snap("wide")
        self.click(1200, 733)
        assert self.read_editor() == "Only this redacted context."
        self.click(1090, 735)
        request = json.loads(self.read_editor())
        assert request["user_question"] == prompt and request["workspace_context"] == "Only this redacted context."
        assert not self.requests() and len(self.data("state")["history"]) == 1
        self.key("Escape")
        self.quit()
        self.private(prompt, "Only this redacted")
        print("Verified sidebar drag, narrow review, prompt preservation and pinned edits through resize")

    def motion(self):
        initial = dialog["portal"](self)
        self.setup_agent(enabled=True)
        dialog["observed"](self, initial)
        (self.root / "stall").touch()
        req = self.submit(1, "Motion and settings.", stall=True)

        def signal():
            return dialog["crop"](self.env, 842, 270, 70, 31)

        time.sleep(.3)
        before = signal()
        wait(lambda: signal() != before, "No canvas activity during the pending request", 3)
        self.snap("activity")
        dialog["observed"](self, dialog["portal"](self, reduced=True))
        self.snap("reduced")
        static = signal()
        assert bytes.fromhex("84b6ff") in static, "The reduced-motion status disappeared"
        for _ in range(5):
            time.sleep(.23)
            assert signal() == static, "Reduced-motion status is moving"
        dialog["observed"](self, dialog["portal"](self))
        wait(lambda: signal() != static, "Activity did not resume after changing system preferences")
        self.key("comma", "ctrl")
        self.click(304, 253)  # AI assistant
        self.click(545, 354)  # Model ID
        self.key("a", "ctrl")
        self.paste("other-agent")
        assert Path(req["dir"]).exists(), "Unconfirmed preferences stopped an active request"
        self.click(985, 735)
        wait(lambda: self.data("state")["preferences"]["ai"]["model"] == "other-agent",
             "Settings were not published")
        wait(lambda: not Path(req["dir"]).exists() and not Path(f'/proc/{req["pid"]}').exists(),
             "Changing agent settings did not cancel and reap the active agent")
        self.snap("policy-changed")
        assert len(self.requests()) == 1
        self.quit()
        self.private("Motion and settings.", "Partial answer")
        print("Verified native canvas activity, live reduced motion, agent settings cancellation and cleanup")

    def postgres(self):
        endpoint, password = self.endpoint
        self.setup_agent(endpoint, password, enabled=True)
        self.click(921, 234)
        self.click(1001, 419)
        self.click(1250, 75)
        self.command("switch database")
        self.text("postgres")
        self.key("Return")
        time.sleep(.55)
        self.command("open AI assistant")
        req = self.submit(1, "Check the target only.")
        assert password not in json.dumps(req), "The session-only password reached the subprocess"
        [profile] = req["profile"]["connections"]
        assert profile["database"] == "postgres" and profile["read_only"]
        assert self.data("state")["connections"][0]["database"] == "workbench"
        ctx = json.loads(self.message(req))["workspace_context"]
        assert ctx["scope"]["database"] == "postgres" and ctx["result"]["database"] == "workbench"
        (self.root / "stall").touch()
        req = self.submit(2, "Interrupt on switch.", stall=True)
        self.command("switch database")
        self.text("workbench")
        self.key("Return")
        wait(lambda: not Path(req["dir"]).exists(), "Switch did not stop the investigation")
        time.sleep(.5)
        self.snap("scope")
        (self.root / "stall").unlink()
        after = self.submit(3, "New target.")
        assert not json.loads(self.message(after))["previous_messages_untrusted"]
        assert after["profile"]["connections"][0]["database"] == "workbench"
        self.quit()
        self.private(password, "New target.", "Interrupt on switch", "Check the target")
        print("Verified trusted PostgreSQL target, no session password, cancellation and fresh chat on database switch")

    def exercise(self):
        getattr(self, self.case)()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    cases = ["chat", "controls", "cancel", "postgres", "layout", "motion"]
    parser.add_argument("--case", choices=[*cases, "all"], default="all")
    args = parser.parse_args()
    for case in cases if args.case == "all" else [args.case]:
        Driver.case = case
        if case == "postgres":
            with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
                Driver.endpoint = db
                grid["run"](Driver)
        else:
            grid["run"](Driver)
