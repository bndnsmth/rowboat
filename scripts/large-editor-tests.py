#!/usr/bin/env python3
"""Check large editor ownership and horizontal navigation on a private Wayland seat."""
import json
from pathlib import Path
import runpy
import time

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
grid, desktop, Atspi, wait = (stream[k] for k in ("grid", "desktop", "Atspi", "wait"))
MIB = 1024 * 1024
crop = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["crop"]


def memory(pid):
    lines = Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
    vals = {k: int(v.split()[0]) for line in lines[1:] for k, v in [line.split(":", 1)]}
    return {"rss_mib": vals["Rss"] / 1024, "pss_mib": vals["Pss"] / 1024,
            "private_mib": (vals["Private_Dirty"] + vals["Private_Clean"]) / 1024}


class Driver(stream["Driver"]):
    endpoint = ()
    engine = "sqlite"

    def snap(self, name):
        return desktop["Driver"].snap(self, f"editor-{self.engine}-{name}")

    def load(self, text):
        self.find("SQL editor", Atspi.Role.ENTRY).focus()
        self.key("a", "ctrl")
        self.paste(text)
        field = self.find("first 16 KiB", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
        assert field.text() == text.encode()[:16384].decode("utf-8", "ignore")
        self.key("End", "ctrl")

    def blocked(self, command, reason, count):
        self.command(command)
        self.find("Command Palette", Atspi.Role.DIALOG)
        self.find(reason)
        self.key("Escape")
        self.history(count)

    def wide(self):
        # Each unit is four graphemes after the initial ASCII character:
        # a four-cell tab, wide CJK, a combining sequence and one ZWJ emoji.
        unit = "a\t雪e\u0301🧑‍💻"
        prefix = "-- " + unit * 8192
        selected = "SELECT 42 AS answer;"
        text = f"{prefix}\n{selected}\nINSERT INTO guard VALUES (1);"
        self.load(text)
        self.key("Home", "ctrl")
        self.key("End")
        self.run("wtype", "-M", "shift", *["-k", "Left", "-s", "35"] * 5, "-m", "shift")
        assert self.copy() == unit
        self.snap("wide")
        self.paste("updated")
        self.key("z", "ctrl")
        assert self.copy() == unit
        self.command("mirror sql")
        self.find("SQL editor · second pane", Atspi.Role.ENTRY).focus()
        self.key("Home", "ctrl")
        self.key("Down")
        self.key("End", "shift")
        assert self.copy() == selected
        self.snap("mirror")
        self.key("Return", "ctrl")
        assert self.entry(1)["sql"] == selected
        self.find("SQL editor · first 16 KiB", Atspi.Role.ENTRY).focus()
        assert self.copy() == unit
        self.command("mirror sql")
        self.key("a", "ctrl")
        assert self.copy() == text
        assert self.sql("SELECT count(*) FROM guard") == [["0"]]
        self.run("swaymsg", "output", "*", "mode", "960x640")
        self.key("Home", "ctrl")
        self.key("End")
        self.key("Right", "shift")
        assert self.copy() == "\n"
        self.key("Down")
        self.key("Home")
        self.snap("narrow")
        self.run("swaymsg", "output", "*", "mode", "1280x800")
        self.typography()

    def typography(self):
        # Changing the advance without another editor input must reveal the
        # caret. A stale scroll offset can otherwise show a completely blank line.
        self.key("Home", "ctrl")
        self.key("End")
        for points in (24, 11, 15):
            self.key("comma", "ctrl")
            field = self.find("SQL · 10–32", Atspi.Role.ENTRY)
            field.focus()
            self.key("a", "ctrl")
            self.paste(str(points))
            self.find("Save changes", Atspi.Role.PUSH_BUTTON).press()
            field = self.find("SQL editor", Atspi.Role.ENTRY, Atspi.StateType.FOCUSED)
            wait(lambda: self.data("state")["preferences"]["editor_font_size"] == points, "Font size not saved")
            x, y, w, _ = field.bounds()
            image = crop(self.env, x+w-40, y+12, 40, points+8)
            # The vertical caret is accent blue. Comment text is muted grey.
            assert max(sum(image[i+2]-image[i] > 85 for i in range(c*3, len(image), 120))
                       for c in range(40)) >= points, points
            self.snap(f"size-{points}")

    def retention(self):
        # Vary line count and token density for the same sized replacement.
        # Close each scratch document so its bounded undo history is released.
        # Measure the surviving process after every return to the starting tab.
        readings = []
        for i in range(6):
            self.key("t", "ctrl")
            prefix = f"-- pass {i}\n"
            self.load(prefix + "SELECT 1;\n" * 100000)
            self.load(prefix + "SELECT '" + "z" * 999991 + "'")
            self.editor(" ")
            self.key("w", "ctrl")
            wait(lambda: self.find("SQL editor", Atspi.Role.ENTRY).text() == "SELECT 1",
                 "Did not return to the original editor")
            time.sleep(.3)
            readings.append(memory(self.app.pid))
        delta = readings[-1]["private_mib"] - readings[1]["private_mib"]
        print("Replacement private MiB:", [round(x["private_mib"], 2) for x in readings], flush=True)
        assert delta < 24, f"Retained {delta:.1f} MiB after four closed scratch editors"
        desktop["OUT"].mkdir(exist_ok=True, parents=True)
        (desktop["OUT"] / "editor-retention.json").write_text(json.dumps(readings, indent=2) + "\n")

    def execute(self, start):
        sql = "SELECT id, name FROM customers WHERE id=1;"
        first = "INSERT INTO guard VALUES (2);\n-- "
        text = first + "z" * (MIB - len(first) - len(sql) - 1) + "\n" + sql
        assert len(text.encode()) == MIB
        self.load(text)
        self.key("Home", "shift")
        assert self.copy() == sql
        self.key("Return", "ctrl")
        assert self.entry(start+1)["sql"] == sql
        self.find("Query actions · Rerun this SELECT for editing")
        self.find("Query timing").press()
        assert "L3:1" in self.details()
        self.load(" " + text)
        self.key("Return", "ctrl")
        self.find("Locate issue")
        self.history(start+1)
        self.key("Home", "shift")
        self.key("Return", "ctrl")
        assert self.entry(start+2)["sql"] == sql
        self.find("No editor link")
        self.find("Query timing").press()
        details = self.details("selection")
        assert "Editor exceeds 1 MiB" in details and "SQL changed" not in details, details
        self.blocked("rerun for editing", "No matching single-table SELECT", start+2)
        self.blocked("rerun select", "No editor link", start+2)
        self.command("pin result")
        self.find("Pinned results", Atspi.Role.DIALOG)
        self.find("Source…").press()
        self.find("Copy exact execution source").press()
        assert self.run("wl-paste", "-n") == sql
        self.key("Escape")
        assert self.sql("SELECT count(*) FROM guard") == [["0"]]
        # Explicit All submits the complete document. The large literal is
        # read by the engine but never needs to be painted in full.
        value = "x" * (MIB + 7)
        whole = f"SELECT length('{value}') AS bytes;"
        self.load(whole)
        self.snap("literal")
        self.key("Return", "ctrl", "shift")
        result = self.entry(start+3)
        assert result["sql"] == whole and not result.get("error")
        self.find("No editor link")
        self.find("Query timing").press()
        assert "Submitted SQL exceeds 1 MiB" in self.details("all")
        self.blocked("pin result", "Submitted SQL exceeds 1 MiB", start+3)
        self.find("SQL editor", Atspi.Role.ENTRY).focus()
        self.key("F6")
        self.key("Home", "ctrl")
        assert self.copy() == str(len(value))
        self.key("F6")
        self.editor("SELECT 1")
        self.key("Return", "ctrl")
        assert self.entry(start+4)["sql"] == "SELECT 1" and self.first_cell() == "1"
        assert not any("No editor link" in n.name for n in self.tree())
        assert self.sql("SELECT count(*) FROM guard") == [["0"]]
        self.snap("short")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("CREATE TABLE guard(id INTEGER PRIMARY KEY)")
        with self.window():
            if not self.pg:
                self.wide()
            self.execute(0 if self.pg else 1)
            if not self.pg:
                self.retention()
                self.history(5)
        assert "SELECT 1" in json.dumps(self.data())
        print(f"{self.engine}: 1 MiB cutoff, selected pin, disabled reruns, exact oversized Run all, "
              "short replacement and zero adjacent writes passed")


class PostgreSQL(Driver):
    engine = "postgres"


if __name__ == "__main__":
    grid["run"](Driver)
    with grid["edit"]["fixtures"]["postgres"]() as db:
        PostgreSQL.endpoint = db
        grid["run"](PostgreSQL)
