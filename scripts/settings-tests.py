#!/usr/bin/env python3
"""Drive preferences from the workspace and connection manager with native keyboard input."""
import fcntl
from pathlib import Path
import runpy

prefs = runpy.run_path(str(Path(__file__).with_name("preference-tests.py")))
at, grid = prefs["access"], prefs["grid"]
resolution = prefs["dialogs"]["resolution"]
Atspi = at["Atspi"]
button, field, dialog = Atspi.Role.PUSH_BUTTON, Atspi.Role.ENTRY, Atspi.Role.DIALOG
focused, selected = Atspi.StateType.FOCUSED, Atspi.StateType.SELECTED


class Driver(prefs["Driver"]):
    case = "input"

    def expect(self, title):
        self.find("Preferences", dialog)
        return self.find(title, state=selected)

    def save(self):
        self.find("Save changes", button).press()

    def change(self, name, text):
        self.find(name, field).focus()
        self.key("a", "ctrl")
        self.paste(text)
        assert self.find(name, field, focused).text() == text

    def palettes(self):
        resolution(self, 800, 480)
        for accept in (False, True):
            self.settings()
            self.find("Browse palettes", button).press()
            self.find("Find palette", field, focused)
            self.expect("System ·")
            self.key("End")
            last = self.expect("White")
            x, y, w, h = last.bounds()
            back = self.find("Back", button).bounds()
            assert 0 < x < x+w <= 800 and 0 < y < y+h <= back[1] < 480 and h >= 40, (last, last.bounds(), back)
            self.key("Up")
            self.expect("Vantablack")
            self.key("Prior")
            assert not any(n.has(selected) and "Vantablack" in n.name for n in self.tree())
            self.key("Next")
            self.key("Down")
            self.expect("White")
            self.snap("palettes")
            self.key("Return")
            self.find("White   ·   Preview")
            self.find("Browse palettes", button, focused)
            assert self.preferences().get("theme", "system") == "system"
            bx, by, bw, bh = self.find("Save changes", button).bounds()
            assert bx+bw <= 800 and by+bh <= 480
            if accept:
                self.save()
                assert self.preferences()["theme"] == "white"
            else:
                self.key("Return")
                self.expect("White · Current")
                self.key("Home")
                self.expect("System ·")
                self.key("Escape")
                self.find("White   ·   Preview")
                self.key("Escape")
                self.find("SQL editor", field, focused)
        self.settings()
        self.find("Browse palettes", button).press()
        self.expect("White · Current")
        self.key("Home")
        self.key("Return")
        self.save()
        assert self.preferences()["theme"] == "system"

    def shortcuts(self):
        resolution(self, 640, 480)
        self.settings()
        self.find("Shortcuts").press()
        self.find("Search action or shortcut", field, focused)
        self.paste("run")
        assert not any("Shortcut · Format" in n.name for n in self.tree())
        row = self.find("Shortcut · Run selection", field)
        x, y, w, h = row.bounds()
        sx, sy, sw, sh = self.find("Save changes", button).bounds()
        assert y + h <= sy and sy + sh <= 480 and x + w <= 640 and sx + sw <= 640, (row.bounds(), sx, sy, sw, sh)
        self.change("Shortcut · Run selection", "ctrl-shift-r")
        self.change("Search action or shortcut", "ctrl-shift-f")
        assert not any("Shortcut · Run selection" in n.name for n in self.tree())
        self.find("Shortcut · Format SQL", field)
        assert not self.preferences()["shortcuts"]
        self.snap("compact")
        self.save()
        assert self.preferences()["shortcuts"] == {"run_query": "ctrl-shift-r"}
        resolution(self, 1280, 800)

    def limits(self):
        self.settings()
        self.find("Results").press()
        before = self.preferences()
        for text in ("15", "513", "wrong"):
            self.change("Retained result data", text)
            self.save()
            self.find("", Atspi.Role.ALERT)
            assert self.preferences() == before
        for value in (16, 512, 64, 256):
            self.change("Retained result data", f" {value} ")
            self.save()
            self.find("next execution")
            assert self.preferences() == {**before, "query_result_limit_mib": value}
            self.history(1)
            self.key("F6")
            self.key("Home", "ctrl")
            assert self.copy() == "keep this result"
            self.key("F6")
            self.settings()
            self.find("Results").press()
        self.change("Retained result data", "384")
        self.key("Escape")
        assert self.preferences() == before

    def manager(self):
        self.start()
        self.observe(*self.registry)
        self.find("Preferences", button).press()
        self.find("Interface  ·", button).press()
        self.find("Find installed family", field, focused)
        self.key("Home")
        self.key("Down")
        self.expect("System interface")
        self.key("Return")
        self.find("System interface", button, focused)
        self.find("SQL & grid", button).press()
        self.paste("no-such-family-465338")
        self.find("No matches")
        self.key("Return")
        self.find("Find installed family", field, focused)
        self.key("Escape")
        self.find("SQL & grid", button, focused)
        self.save()
        assert self.preferences()["interface_font"] == ".SystemUIFont" and self.preferences()["mono_font"] == ""
        self.quit()

    def locked(self):
        before = (self.state / "state.json").read_bytes()
        with (self.state / "session.lock").open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            self.start("--connection", "Workshop")
            self.observe(*self.registry)
            self.find("SQL editor", field)
            self.settings()
            self.find("Preferences are read-only")
            self.find("Browse palettes", button).press()
            self.paste("nord")
            self.expect("Nord")
            self.key("Return")
            self.find("Nord   ·   Preview")
            assert not any(n.name == "Save changes" for n in self.tree())
            self.key("Escape")
            self.command("open AI assistant")
            self.find("Preferences are read-only")
            self.find("Close AI sidebar", button, focused)
            assert not any("Enable AI" in n.name or "Allow investigation" in n.name for n in self.tree())
            self.key("Escape")
            self.run("swaymsg", "[con_id=__focused__]", "kill")
            self.find("Close without saving", button).press()
            assert self.app.wait(10) == 0, self.log.read_text()
            self.app = None
        assert (self.state / "state.json").read_bytes() == before

    def exercise(self):
        self.setup()
        with at["accessibility"](self.root, self.env) as self.registry:
            try:
                self.start("--connection", "Workshop")
                self.observe(*self.registry)
                sql = "SELECT 'keep this result' AS example;"
                self.paste(sql)
                self.key("Return", "ctrl")
                self.history(1)
                self.palettes()
                self.shortcuts()
                self.limits()
                self.history(1)
                assert self.find("SQL editor", field, focused).text() == sql
                self.quit()
                self.manager()
                self.locked()
            except Exception:
                if self.app and self.app.poll() is None:
                    self.snap("failure")
                    self.dump()
                raise
        print("Preferences: keyboard choices, compact shortcuts, retained results, system font and read-only storage passed")


if __name__ == "__main__":
    grid["run"](Driver)
