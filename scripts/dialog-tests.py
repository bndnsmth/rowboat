#!/usr/bin/env python3
"""Use real pointer and key events, then measure the rendered dialog edges."""
import json
from pathlib import Path
import runpy
import subprocess as sp
import time

grid = runpy.run_path(str(Path(__file__).with_name("grid-tests.py")))
desktop, wait = grid["desktop"], grid["wait"]


def pixels(env):
    image = sp.check_output(["grim", "-t", "ppm", "-"], env=env, timeout=6)
    tag, dims, top, rgb = image.split(b"\n", 3)
    width, height = map(int, dims.split())
    assert tag == b"P6" and top == b"255" and len(rgb) == width * height * 3
    return width, height, rgb


def crop(env, x, y, w, h):
    width, height, rgb = pixels(env)
    assert 0 <= x <= width - w and 0 <= y <= height - h
    return b"".join(rgb[i:i + w * 3] for i in
                    ((row * width + x) * 3 for row in range(y, y + h)))


def portal(driver, *, reduced=False, light=False):
    """A private desktop observation. All requests stay in the test's directory."""
    program = driver.root / "gdbus"
    if not program.exists():
        program.write_text("""#!/usr/bin/env python3
from pathlib import Path
import sys
root = Path(__file__).parent
assert sys.argv[-2:] == ["org.freedesktop.portal.Settings.ReadAll", "['org.freedesktop.appearance']"]
value = (root / "appearance").read_text()
print(value)
(root / "observed").write_text(value)
""")
        program.chmod(0o700)
        driver.env.update(PATH=f"{driver.root}:{driver.env['PATH']}",
                          DBUS_SESSION_BUS_ADDRESS=f"unix:path={driver.root}/test-bus")
    settings = "({'org.freedesktop.appearance': {'color-scheme': <uint32 %d>, 'reduced-motion': <uint32 %d>}},)" % (
        2 if light else 1, int(reduced))
    (driver.root / "appearance").write_text(settings)
    return settings


def observed(driver, expected):
    log = driver.root / "observed"
    wait(lambda: log.exists() and log.read_text() == expected,
         "The simulated system preferences were not requested")
    time.sleep(.3)


def dialog_size(env):
    width, height, rgb = pixels(env)
    background = rgb[:3]

    def inside(x, y):
        start = (y * width + x) * 3
        return rgb[start:start + 3] != background

    xs = [x for x in range(width) if inside(x, height // 2)]
    ys = [y for y in range(height) if inside(width // 2, y)]
    if not xs or not ys:
        return 0, 0
    assert abs(xs[0] + xs[-1] + 1 - width) <= 2
    assert abs(ys[0] + ys[-1] + 1 - height) <= 2
    return xs[-1] - xs[0] + 1, ys[-1] - ys[0] + 1


def resolution(driver, w, h):
    driver.run("swaymsg", "output", "*", "mode", f"{w}x{h}")
    wait(lambda: pixels(driver.env)[:2] == (w, h), "Display mode did not change")
    time.sleep(.4)


class Driver(grid["GridDriver"]):
    def snap(self, name):
        return desktop["Driver"].snap(self, "dialog-" + name)

    def expect(self, width, height):
        actual = dialog_size(self.env)
        assert all(abs(a - b) < 3 for a, b in zip(actual, (width, height))), (
            "Rendered dialog size", actual, "expected", width, height)

    def settings(self):
        self.key("comma", "ctrl")

    def exercise(self):
        self.setup()
        self.start("--connection", "Workshop")
        self.settings()
        self.snap("initial")
        self.expect(866, 734)
        self.drag(1062, 756, 982, 676)
        self.snap("drag")
        self.expect(706, 574)
        self.click(982, 676)
        self.key("Left")
        self.key("Down", "shift")
        self.snap("keyboard")
        self.expect(674, 582)
        self.click(904, 146)
        self.snap("maximized")
        self.expect(1248, 768)
        resolution(self, 840, 560)
        self.expect(808, 528)
        self.click(750, 54)
        self.expect(674, 528)
        resolution(self, 1280, 800)
        self.expect(674, 582)
        self.key("Escape")
        self.key("p", "ctrl")
        self.expect(793, 734)
        self.text("customers")
        self.key("a", "ctrl")
        assert self.copy() == "customers"
        self.key("Escape")
        self.settings()
        self.expect(674, 582)
        self.drag(965, 680, 757, 471)
        self.snap("minimum")
        self.expect(420, 240)
        header = crop(self.env, 430, 280, 420, 78)
        body = crop(self.env, 433, 360, 415, 94)
        actions = crop(self.env, 431, 460, 399, 57)
        self.click(740, 318)
        self.snap("panned")
        self.expect(420, 240)
        panned = crop(self.env, 433, 360, 415, 94)
        assert body != panned, "Horizontal pan did not reveal the other controls"
        self.scroll(589, 380, 160)
        self.snap("scrolled")
        assert crop(self.env, 433, 360, 415, 94) != panned, "Long forms do not scroll"
        assert actions == crop(self.env, 431, 460, 399, 57), "Footer moved during scrolling"
        self.click(704, 318)
        self.run("swaymsg", "seat", "seat0", "cursor", "set", "600", "502")
        time.sleep(.2)
        assert header == crop(self.env, 430, 280, 420, 78), "Header moved during scrolling"
        self.click(669, 488)  # Cancel beside Save
        self.command("move to separate window")
        wait(lambda: self.windows() == 2, "No independent window")
        self.run("swaymsg", '[title="^Rowboat — Workshop$"]', "focus")
        self.run("swaymsg", "fullscreen", "enable")
        time.sleep(.35)
        self.settings()
        self.snap("separate")
        self.expect(866, 734)
        self.key("Escape")
        self.command("move to main window")
        wait(lambda: self.windows() == 1, "Window was not reattached")
        time.sleep(.35)
        self.settings()
        self.expect(420, 240)
        self.key("Escape")
        self.quit()
        for path in self.state.glob("*.json"):
            assert "dialog" not in json.dumps(json.loads(path.read_text())).lower()
        self.start("--connection", "Workshop")
        self.settings()
        self.expect(866, 734)
        self.key("Escape")
        self.quit()
        print("Native dialogs: centered grip, keyboard, maximize, viewport, focused picker, minimum, window isolation and reset passed")


if __name__ == "__main__":
    grid["run"](Driver)
