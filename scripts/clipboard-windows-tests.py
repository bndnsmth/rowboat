#!/usr/bin/env python3
"""Paste between separate native windows, then replace the selection externally."""
from pathlib import Path
import runpy
import subprocess as sp


def exercise(self):
    self.setup()
    if self.x11:
        self.run("cc", Path(__file__).with_name("test-x11.c"), "-lXtst", "-lX11",
                 "-o", self.root / "xtest")
    self.run("swaymsg", "focus_on_window_activation", "smart")
    self.run("swaymsg", "output", "*", "mode", "2120x800")
    self.start("--connection", "Workshop")
    self.key("Shift_L")
    self.paste("SELECT 123456789")
    self.command("move to separate window")
    main, other = "Rowboat", "Rowboat — Workshop"

    def focus(title):
        self.wait_for_window(title)
        assert self.hosts()[title]["focused"]

    def copied():
        self.key("a", "ctrl")
        self.key("c", "ctrl")
        return sp.check_output(["wl-paste", "-n"], timeout=5, env=self.env).decode()

    focus(other)
    right = self.hosts()[other]["rect"]
    self.click(right["x"]+24, right["y"]+23)
    focus(main)
    self.key("t", "ctrl")
    self.paste("SELECT '雪' AS label")
    assert copied() == "SELECT '雪' AS label"
    for n, (origin, destination) in enumerate([(main, other), (other, main)]):
        value = "SELECT '雪' AS label"
        if n:
            value = "-- " + "abcd"*40000 + "\nSELECT 'large transfer'"
            self.paste(value)
            assert copied() == value
        rect = self.hosts()[destination]["rect"]
        self.click(rect["x"]+512, rect["y"]+152)
        focus(destination)
        self.key("a", "ctrl")
        self.key("v", "ctrl")
        self.snap(f"clipboard-{n}")
        actual = copied()
        assert actual == value, (origin, destination, len(actual), actual[:50])
        self.paste("SELECT 'external'")
        assert copied() == "SELECT 'external'"
    assert not self.data("state").get("history")
    self.quit()
    print(f"{'X11' if self.x11 else 'Wayland'}: both directions, large Unicode clipboard and external replacement passed")


if __name__ == "__main__":
    for backend in ("window", "x11"):
        suite = runpy.run_path(str(Path(__file__).with_name(backend+"-tests.py")))
        x11 = backend == "x11"
        base = suite["Driver"]
        driver = type("CrossWindow", (base,), {"exercise": exercise, "x11": x11,
                      "wait_for_window": base.focus if x11 else base.focused})
        suite["grid"]["run"](driver, x11=x11)
