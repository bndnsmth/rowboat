#!/usr/bin/env python3
"""Exercise file recovery, offline SQL, login errors and chooser lifetimes.

All helper executables and their logs are private fixtures. The caller's
keyring and file chooser are never used.
"""
import argparse
import json
import os
from pathlib import Path
import runpy
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]


class Driver(grid["GridDriver"]):
    endpoint = ()
    case = ""

    def snap(self, name):
        return desktop["Driver"].snap(self, f"recovery-{self.case}-{name}")

    def helper(self, name, code):
        exe = self.root / name
        exe.write_text("#!/usr/bin/env python3\nimport sys, os, time\nfrom pathlib import Path\n"
                       "base = Path(__file__).parent\n"
                       "assert not any(k.startswith(('PG', 'ROWBOAT_', 'KEEL_', 'DATABASE_', 'DB_')) for k in os.environ)\n" + code)
        exe.chmod(0o700)

    def exercise(self):
        self.env.update(PATH=f"{self.root}:{self.env['PATH']}",
                        PGSERVICE="absent", PGTZ="invalid", ROWBOAT_SOURCE_PASSWORD="secret-sentinel",
                        DATABASE_URL="secret-sentinel",
                        DBUS_SESSION_BUS_ADDRESS=f"unix:path={self.root}/unused")
        self.helper("secret-tool", """
with (base / 'requests').open('a') as f:
    print(sys.argv[1], file=f)
if sys.argv[1] == 'store':
    sys.stdin.buffer.read()
if sys.argv[1] == 'lookup' and (base / 'found').exists():
    sys.stdout.write('private-previous-login')
    sys.exit(0)
if sys.argv[1] == 'clear' and (base / 'absent').exists():
    sys.exit(1)
print("unavailable keyring secret-sentinel", file=sys.stderr)
sys.exit(2)
""")
        self.helper("zenity", """
assert sys.argv[1:] == ['--file-selection','--title=Rowboat']
(base / 'chooser').write_text(str(os.getpid()))
if (base / 'wait').exists():
    time.sleep(45)
if (base / 'choice').exists():
    print((base / 'choice').read_text())
else:
    sys.exit(1)
""")
        self.check()
        for path in [self.log, *self.state.glob("*.json")]:
            text = path.read_text()
            for value in ["private-previous-login", "secret-sentinel", "session-only-pw",
                          "new-destination-pw", *self.endpoint[1:]]:
                assert value not in text, "Credential or private helper output reached disk"
        print(f"Native {self.case} recovery passed", flush=True)

    def launch_sql(self, sql, y=181):
        query = self.root / "recovered.sql"
        query.write_text(sql)
        self.start("--connection", "Workshop", "--query", query)
        self.snap("attention")
        assert not self.data("state").get("history")
        self.click(106, y)

    def verify_manual_run(self):
        self.key("Return", "ctrl")
        wait(lambda: self.data("state").get("last_connection_id"), "Session did not connect")
        time.sleep(.3)
        self.snap("connected")
        assert not self.data("state").get("history"), "Recovery replayed startup SQL"
        self.key("Return", "ctrl")
        self.history(1)
        assert not self.data("state")["history"][-1].get("error")
        self.key("F6")
        self.key("Home", "ctrl")
        assert self.copy() == "North Star"
        self.quit()

    def calls(self):
        path = self.root / "requests"
        return path.read_text().splitlines() if path.exists() else []

    def copied_field(self):
        self.key("a", "ctrl")
        return self.copy()


class Locate(Driver):
    case = "file"

    def check(self):
        self.setup()
        source = self.root / "test.sqlite"
        moved = self.root / "Moved café.sqlite"
        source.rename(moved)
        (self.root / "choice").write_text(str(moved))
        state = self.data("state")
        state["connections"][0]["read_only"] = True
        (self.state / "state.json").write_text(json.dumps(state))
        self.launch_sql("SELECT name FROM customers WHERE id=1")
        wait(lambda: (self.root / "chooser").exists(), "Locate did not open chooser")
        self.snap("chosen")
        assert self.copied_field() == str(moved)
        self.verify_manual_run()
        item, = self.data("state")["connections"]
        assert item["read_only"] and item["file"]["path"] == str(source) and not source.exists()
        assert not self.calls()


class Chooser(Driver):
    case = "chooser"

    def check(self):
        self.start()
        self.key("n", "ctrl")
        path = str(self.root / "uncreated.sqlite")
        self.paste(path)
        self.click(918, 252)  # SQLite -> PostgreSQL
        self.key("a", "ctrl")
        self.text("db.example.com")
        self.click(551, 485)
        self.paste("session-only-pw")
        self.click(625, 167)
        assert self.copied_field() == path
        self.click(930, 252)
        assert self.copied_field() == "db.example.com"
        self.click(546, 485)
        assert self.copied_field() == "•" * len("session-only-pw")
        self.snap("retained")
        self.click(625, 167)
        self.click(1040, 318)
        marker = self.root / "chooser"
        wait(marker.exists, "Browse did not launch the chooser")
        self.click(550, 318)
        assert self.copied_field() == path, "Cancelling erased the draft"
        for how in ("dismiss", "quit"):
            marker.unlink()
            (self.root / "wait").touch()
            self.click(1040, 318)
            wait(marker.exists, "No blocking chooser")
            pid = int(marker.read_text())
            assert Path(f"/proc/{pid}").exists()
            self.snap(how)
            if how == "dismiss":
                self.key("Escape")
                self.key("n", "ctrl")
            else:
                self.run("swaymsg", "[con_id=__focused__]", "kill")
                wait(lambda: not Path(f"/proc/{pid}").exists(), "Closing the form left its chooser running")
                assert self.app.poll() is None, "First close should dismiss the connection form"
                self.quit()
            wait(lambda: not Path(f"/proc/{pid}").exists(), "Chooser process survived cancellation")
        assert not self.calls() and not Path(path).exists() and not self.data("state").get("connections")


class Keyring(Driver):
    case = "keyring"

    def check(self):
        self.setup(*self.endpoint)
        self.env.pop("ROWBOAT_PASSWORD")
        self.launch_sql("SELECT name FROM customers WHERE id=1")
        assert self.calls() == ["lookup"]
        self.paste(self.endpoint[1])
        self.snap("session")
        self.verify_manual_run()
        assert self.calls() == ["lookup"], "Entering a session password made another keyring call"
        (self.state / "session.json").unlink()
        (self.root / "found").touch()
        self.start()
        self.click(92, 180)
        self.click(490, 572)
        wait(lambda: self.calls() == ["lookup", "lookup"], "Edit did not request the saved credential")
        time.sleep(.2)
        self.click(522, 443)
        assert self.copied_field() == "•" * len("private-previous-login")
        self.click(500, 299)
        self.key("a", "ctrl")
        self.paste("changed.example")
        self.click(517, 443)
        self.paste("new-destination-pw")
        assert self.copied_field() == "•" * len("new-destination-pw"), "Old password stayed after changing host"
        self.click(788, 485)
        self.click(929, 718)
        wait(lambda: self.calls()[-1:] == ["clear"], "Existing keyring entry was left in place")
        time.sleep(.3)
        self.snap("blocked")
        assert self.calls() == ["lookup", "lookup", "clear"]
        assert self.data("state")["connections"][0]["host"] == "127.0.0.1"
        self.key("Escape")
        self.click(92, 180)
        self.click(555, 572)
        self.click(1014, 570)
        wait(lambda: self.calls()[-2:] == ["clear", "clear"], "Forget was not attempted")
        time.sleep(.25)
        self.snap("kept")
        assert len(self.data("state")["connections"]) == 1, "Failed Forget removed the saved profile"
        self.key("Escape")
        self.quit()


class Retry(Driver):
    case = "retry"

    def check(self):
        fault = runpy.run_path(str(Path(__file__).with_name("transaction-tests.py")))["ReplyFault"](self.endpoint[0])
        self.setup(*self.endpoint)
        with fault.serve() as port:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            fault.refuse.set()
            self.launch_sql("SELECT name FROM customers WHERE id=1", 197)
            assert fault.refused.is_set()
            wait(lambda: self.data("state").get("last_connection_id"), "Retry did not reconnect")
            self.snap("retried")
            assert not self.data("state").get("history") and fault.accepted == 2
            self.key("Return", "ctrl")
            self.history(1)
            self.key("F6")
            self.key("Home", "ctrl")
            assert self.copy() == "North Star" and not self.calls()
            self.quit()


class Settings(Driver):
    case = "settings"

    def check(self):
        self.setup(*self.endpoint)
        (self.root / "absent").touch()
        state = self.data("state")
        state["connections"][0]["database"] = "absent_workshop"
        (self.state / "state.json").write_text(json.dumps(state))
        self.launch_sql("SELECT name FROM customers WHERE id=1")
        self.snap("review")
        assert self.copied_field() == "absent_workshop", "Review settings did not focus the failed database"
        self.paste("workbench")
        self.click(522, 423)
        self.paste(self.endpoint[1])
        self.click(481, 509)  # Explicitly forget the previous database login.
        assert self.data("state")["connections"][0]["database"] == "absent_workshop"
        self.verify_manual_run()
        assert self.data("state")["connections"][0]["database"] == "workbench"
        assert self.calls() == ["clear"], self.calls()


class Transport(Driver):
    case = "transport"

    def check(self):
        self.setup(*self.endpoint)
        self.env.pop("ROWBOAT_PASSWORD")
        state = self.data("state")
        state["connections"][0]["ssh"] = {"host": "bastion.example", "username": "test", "port": 22}
        (self.state / "state.json").write_text(json.dumps(state))
        (self.root / "found").touch()
        self.start()
        for i, (name, section, y) in enumerate([("ca", 692, 288), ("cert", 692, 355),
                                                 ("key", 692, 425), ("identity", 844, 395)]):
            self.click(92, 180)
            self.click(490, 572)
            wait(lambda: self.calls() == ["lookup"] * (i + 1), "No keyring lookup")
            time.sleep(.25)
            self.click(522, 443)
            assert self.copied_field() == "•" * len("private-previous-login")
            path = self.root / f"new {name}.pem"
            (self.root / "choice").write_text(str(path))
            marker = self.root / "chooser"
            marker.unlink(missing_ok=True)
            self.click(section, 167)
            self.snap(name)
            self.click(1041, y + 20)
            wait(marker.exists, "No chooser for " + name, timeout=2)
            time.sleep(.25)
            self.snap(name + "-selected")
            self.click(590, y + 20)
            assert self.copied_field() == str(path)
            self.click(549, 167)
            self.click(522, 443)
            self.paste("session-only-pw")
            assert self.copied_field() == "•" * len("session-only-pw"), "Loaded credential survived a transport change"
            self.key("Escape")
        self.quit()
        assert self.calls() == ["lookup"] * 4 and "new " not in json.dumps(self.data("state"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    cases = (Locate, Chooser, Keyring, Retry, Settings, Transport)
    parser.add_argument("--case", choices=["all", *(c.case for c in cases)], default="all")
    args = parser.parse_args()
    for cls in cases:
        if args.case not in ("all", cls.case):
            continue
        if cls not in (Locate, Chooser):
            with grid["edit"]["fixtures"]["postgres"](multiline=False) as db:
                cls.endpoint = db
                grid["run"](cls)
        else:
            grid["run"](cls)
