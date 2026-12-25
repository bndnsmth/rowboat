#!/usr/bin/env python3
"""Deliver genuine Wayland preedit and commit events to the native editor."""
from pathlib import Path
import json
import re
import runpy
import select
import subprocess as sp
import time

completion = runpy.run_path(str(Path(__file__).with_name("completion-tests.py")))
grid, wait = completion["grid"], completion["wait"]
crop = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))["crop"]


class Driver(completion["Driver"]):
    case = "ime"

    def ime(self, line="?"):
        self.client.stdin.write(line + "\n")
        self.client.stdin.flush()
        assert select.select([self.client.stdout], [], [], 3)[0], "IME test seat timed out"
        reply = self.client.stdout.readline()
        if not reply:
            raise RuntimeError(f"Input method exited: {self.client.wait(2)}")
        if line != "?":
            time.sleep(.2)
        return tuple(map(int, reply.split()))

    def cursor(self):
        rects = re.findall(r"set_cursor_rectangle\((-?\d+), (-?\d+), (\d+), (\d+)\)",
                           self.log.read_text())
        assert rects, "No candidate rectangle advertised"
        return tuple(map(int, rects[-1]))

    def check(self):
        program = self.root / "input-method"
        self.run("cc", "-Wall", "-Wextra", "scripts/test-ime.c", "-lwayland-client", "-o", program)
        self.client = sp.Popen([program], env=self.env, stdin=sp.PIPE, stdout=sp.PIPE, text=True)
        try:
            assert self.ime()[0] == 0
            self.env["WAYLAND_DEBUG"] = "client"
            self.start("--connection", "Workshop")
            del self.env["WAYLAND_DEBUG"]
            wait(lambda: self.ime()[0], "No IME activation on focused SQL editor")
            self.editor()
            self.quit()
            assert not self.ime()[0], "Input method remained active after close"
        finally:
            grid["stop"](self.client)

    def editor(self):
        prefix = "-- 🦆 café\n"
        self.paste(prefix)
        before = self.cursor()
        x, y, _, _ = self.find("SQL editor", completion["access"]["Atspi"].Role.ENTRY).bounds()
        assert 48 < before[0] - x < 80 and 25 < before[1] - y < 50 and before[3] > 10, before
        initial = self.ime()[1]
        self.ime("msel")
        moved = self.cursor()
        assert 20 < moved[0] - before[0] < 40 and moved[1] == before[1], (before, moved)
        for key, mods in [("slash", ["ctrl"]), ("f", ["ctrl", "shift"]),
                          ("space", ["ctrl"]), ("Return", ["ctrl"])]:
            self.key(key, *mods)
        self.expect(False)
        assert not self.data("state").get("history")
        assert "sel" not in json.dumps(self.data()).lower().replace("selected", "")
        assert self.ime()[1] == initial, "Cursor movement restarted composition"
        self.snap("marked")
        self.ime("csel")
        self.expect(False)
        self.key("space", "ctrl")
        self.expect(True)
        self.snap("suggest")
        self.click(moved[0] + 60, moved[1] + 43)
        self.check_text(prefix + "SELECT")
        self.key("z", "ctrl")
        self.check_text(prefix + "sel")
        self.key("End", "ctrl")
        self.key("space", "ctrl")
        self.expect(True)
        self.ime("czz")
        self.key("Return")
        self.check_text(prefix + "selzz\n")
        self.paste("SELECT 'replace' AS value;")
        self.key("Home")
        self.run("wtype", *["-k", "Right", "-s", "32"] * len("SELECT '"))
        self.run("wtype", "-M", "shift", *["-k", "Right", "-s", "32"] * len("replace"), "-m", "shift")
        self.ime("m京都駅")
        self.snap("unicode")
        self.ime("c京都駅")
        self.key("Return", "ctrl")
        self.history(1)
        assert self.data("state")["history"][0]["sql"] == "SELECT '京都駅' AS value;"
        self.key("z", "ctrl")
        assert self.copy() == "replace"
        self.ime("m未確定")
        self.key("t", "ctrl")
        self.ime("cSELECT 42;")
        self.check_text("SELECT 42;")
        assert "未確定" not in json.dumps(self.data(), ensure_ascii=False)
        assert self.ime()[1] > initial, "Document change did not reset the input method"
        self.wide()

    def wide(self):
        prefix = "-- " + "雪\tcafe\u0301 🧑‍💻 " * 1024
        self.fill(prefix)
        before = self.cursor()
        assert 1150 < before[0] < 1280, before
        original = crop(self.env, before[0]-260, before[1]-2, 260, before[3]+4)
        phrase = "今日の京都駅"
        self.ime("m" + phrase)
        marked = self.cursor()
        self.snap("wide-marked")
        assert 1100 < marked[0] < 1280, (before, marked)
        self.underline(marked, 120, 96)
        self.ime("m" + phrase * 20)
        extended = self.cursor()
        self.snap("wide-long")
        assert 1150 < extended[0] <= 1260, extended
        self.underline(extended, 930, 920)
        self.ime("m")
        assert before == self.cursor(), "Cancel did not restore the document caret"
        assert original == crop(self.env, before[0]-260, before[1]-2, 260, before[3]+4)
        self.ime("m" + phrase)
        assert phrase not in json.dumps(self.data(), ensure_ascii=False)
        self.ime("c" + phrase)
        self.check_text(prefix + phrase)
        self.key("z", "ctrl")
        self.check_text(prefix)
        self.history(1)
        self.glyphs()

    def underline(self, cursor, width, minimum):
        # A host can silently keep the last in-bounds rectangle if the next
        # update falls outside the window. Check the native underline, too.
        x, y, _, h = cursor
        ink = crop(self.env, x-width, y+h-2, width, 8)
        stride = width * 3
        extent = max(sum(ink[i+2] > 210 and ink[i+2] - ink[i] > 70
                         for i in range(row, row + stride, 3))
                     for row in range(0, len(ink), stride))
        assert extent >= minimum, f"Only {extent}px of the preedit is visible"

    def glyphs(self):
        # Three distinct shapes in adjacent two-cell boxes. A missing-glyph
        # rectangle also draws pixels; the repeated run must match exactly.
        self.fill("-- 雪e\u0301🧑‍💻🛶🦆🧑‍💻🛶🦆")
        x, y, _, h = self.cursor()
        boxes = [crop(self.env, x-18*i, y, 18, h) for i in range(6, 0, -1)]
        assert boxes[:3] == boxes[3:] and len(set(boxes)) == 3
        assert all(sum(b > 70 for b in box[::3]) >= 15 for box in boxes)
        self.snap("glyphs")


if __name__ == "__main__":
    grid["run"](Driver)
