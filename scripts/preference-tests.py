#!/usr/bin/env python3
"""Native font rendering, palette following and keyboard overrides on private Sway."""
import argparse
import json
from pathlib import Path
import runpy
import time

dialogs = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))
access = runpy.run_path(str(Path(__file__).with_name("accessibility-tests.py")))
grid, desktop = dialogs["grid"], dialogs["desktop"]
wait, crop = dialogs["wait"], dialogs["crop"]


class Driver(access["Driver"]):
    case = ""

    def snap(self, name):
        return desktop["Driver"].snap(self, f"preferences-{self.case}-{name}")

    def preferences(self):
        return self.data("state").get("preferences", {})

    def settings(self):
        self.key("comma", "ctrl")

    def save(self):
        self.click(985, 736)
        time.sleep(.22)

    def exercise(self):
        self.env.update(HOME=str(self.root))
        self.setup()
        self.check()
        print(f"Native {self.case} preferences passed", flush=True)


class AccessibleDriver(Driver):
    def exercise(self):
        self.setup()
        with access["accessibility"](self.root, self.env) as self.registry:
            self.check()
        print(f"Native {self.case} preferences passed", flush=True)

    def start(self, *args):
        super().start(*args)
        self.observe(*self.registry)

    def hit(self, title):
        x, y, w, h = self.find(title, access["Atspi"].Role.PUSH_BUTTON).bounds()
        self.click(x + w // 2, y + h // 2)


class Fonts(AccessibleDriver):
    case = "fonts"

    def shapes(self):
        # On restart there are no results, so the toolbar and editor expand.
        # Compare the same glyphs relative to the actual editor origin.
        field = self.find("SQL editor", access["Atspi"].Role.ENTRY)
        assert field.text().startswith("SELECT id, name, region")
        x, y, w, h = field.bounds()
        assert w > 360 and h >= 35
        return (crop(self.env, 76, 8, 116, 30),
                crop(self.env, x + 58, y + 12, 298, 23))

    def family(self, title, name):
        self.hit(title)
        self.find("Find installed family", access["Atspi"].Role.ENTRY, access["Atspi"].StateType.FOCUSED)
        self.text(name)
        option = self.find(name, state=access["Atspi"].StateType.SELECTED)
        bx, by, width, height = option.bounds()
        self.click(bx + width // 2, by + height // 2)

    def disclosure(self):
        # Liberation Sans lacks U+2304. A replacement rectangle also produces
        # nonempty pixels, so check the downward taper of Inter's chevron.
        x, y, w, h = self.find("⌄", access["Atspi"].Role.LABEL).bounds()
        image = crop(self.env, x, y, w, h)
        widths = []
        for j in range(h):
            ink = [i for i in range(w) if image[3 * (j*w + i)] > 52]
            if ink:
                widths.append(ink[-1] - ink[0] + 1)
        assert 3 <= len(widths) <= 7 and max(widths) >= 6 and widths[-1] < 4, widths

    def check(self):
        families = self.run("fc-list", "--format=%{family[0]}\n").splitlines()
        assert {"Liberation Sans", "Liberation Mono"} <= set(families), "Install Liberation fonts for this test"
        self.start("--connection", "Workshop")
        self.paste("SELECT id, name, region, active FROM customers;")
        self.key("Return", "ctrl")
        self.history(1)
        default = self.shapes()
        self.settings()
        preview = crop(self.env, 440, 465, 305, 120)
        self.family("Interface  ·", "Liberation Sans")
        self.family("SQL & grid  ·", "Liberation Sans")
        self.find("Choose a fixed-width font", access["Atspi"].Role.LABEL)
        self.save()
        self.find("Choose a fixed-width font", access["Atspi"].Role.ALERT)
        assert not self.preferences().get("mono_font")
        self.family("SQL & grid  ·", "Liberation Mono")
        self.snap("preview")
        assert preview != crop(self.env, 440, 465, 305, 120)
        assert not self.preferences().get("interface_font")
        self.save()
        assert self.preferences()["interface_font"] == "Liberation Sans"
        assert self.preferences()["mono_font"] == "Liberation Mono"
        selected = self.shapes()
        assert all(a != b for a, b in zip(default, selected)), "Saved families did not change actual glyphs"
        self.disclosure()
        self.snap("saved")
        self.quit()
        self.start("--connection", "Workshop")
        time.sleep(.5)
        assert self.shapes() == selected, "Relaunch did not restore both rendered families"
        self.disclosure()
        self.settings()
        self.hit("Reset fonts")
        self.key("Escape")
        assert self.shapes() == selected
        self.quit()
        state = self.data("state")
        state["preferences"].update(interface_font="Missing user font 1", mono_font="Missing user font 2")
        (self.state / "state.json").write_text(json.dumps(state))
        self.start("--connection", "Workshop")
        time.sleep(.5)
        assert self.shapes() == default, "Unavailable fonts did not fall back to the bundled faces"
        self.settings()
        self.snap("fallback")
        self.save()
        assert self.preferences()["mono_font"] == "Missing user font 2"
        self.settings()
        self.hit("Reset fonts")
        self.save()
        assert self.shapes() == default and not self.preferences()["interface_font"] and not self.preferences()["mono_font"]
        self.quit()


class Palette(Driver):
    case = "palette"

    def background(self, color):
        wait(lambda: crop(self.env, 698, 275, 1, 1).hex() == color,
             f"Editor expected {color}, initially saw {crop(self.env, 698, 275, 1, 1).hex()}")

    def mock_palette(self, base, name, background):
        directory = self.root / name
        directory.mkdir()
        (directory / "colors.toml").write_text(f"""background = "#{background}"
foreground = "#e8eeff"
accent = "#40aedd"
""")
        base.mkdir(parents=True, exist_ok=True)
        (base / "theme.name").write_text(name)
        (base / "pending").symlink_to(directory)
        (base / "pending").replace(base / "theme")

    def check(self):
        portal, observed = dialogs["portal"], dialogs["observed"]
        dark = portal(self, light=False)
        self.start("--connection", "Workshop")
        observed(self, dark)
        self.background("111419")
        observed(self, portal(self, light=True))
        self.background("ffffff")
        self.snap("desktop")
        modern = self.root / ".local/state/omarchy/current"
        legacy = self.root / ".config/omarchy/current"
        self.mock_palette(legacy, "Harbor", "193452")
        self.settings()
        self.click(974, 166)  # Follow Omarchy
        time.sleep(2.3)
        self.snap("preview")
        assert self.preferences()["theme"] == "system"
        self.save()
        self.background("193452")
        self.mock_palette(modern, "River", "202b36")
        self.background("202b36")
        self.mock_palette(modern, "Night", "081924")
        self.background("081924")
        self.snap("replaced")
        (modern / "theme/colors.toml").write_text('background = "invalid"')
        self.background("ffffff")
        assert self.preferences()["theme"] == "omarchy"
        self.settings()
        self.snap("unavailable")
        self.click(816, 180)  # Fixed dark, below the unavailable-theme notice
        self.save()
        self.background("111419")
        self.mock_palette(modern, "Wind", "253447")
        observed(self, portal(self, light=True, reduced=True))
        self.background("111419")
        self.quit()
        self.start("--connection", "Workshop")
        self.background("111419")
        self.quit()


class Keys(AccessibleDriver):
    case = "shortcuts"

    def override(self, value):
        self.find("Shortcut · Run selection", access["Atspi"].Role.ENTRY).focus()
        self.key("a", "ctrl")
        self.text(value)
        self.save()

    def check(self):
        self.start("--connection", "Workshop")
        self.settings()
        self.hit("Shortcuts")
        self.text("Run selection")
        self.override("ctrl-t")
        self.snap("duplicate")
        assert not self.preferences().get("shortcuts")
        self.override("Shift-Ctrl-R")
        assert self.preferences()["shortcuts"] == {"run_query": "ctrl-shift-r"}
        self.paste("SELECT 24680;")
        self.key("Return", "ctrl")
        assert not self.data("state").get("history")
        self.key("r", "ctrl", "shift")
        self.history(1)
        self.snap("run")
        self.quit()
        self.start("--connection", "Workshop")
        self.key("r", "ctrl", "shift")
        self.history(2)
        self.key("F6")
        self.key("r", "ctrl", "shift")
        assert len(self.data("state")["history"]) == 2, "Grid focus ran editor SQL"
        self.key("F6")
        self.settings()
        self.hit("Shortcuts")
        self.text("ctrl-shift-r")
        self.snap("relaunch")
        self.hit("Reset shortcuts")
        self.save()
        assert not self.preferences()["shortcuts"]
        self.key("Return", "ctrl")
        self.history(3)
        self.quit()


if __name__ == "__main__":
    cases = (Fonts, Palette, Keys)
    parser = argparse.ArgumentParser()
    parser.add_argument("--case", choices=["all", *(c.case for c in cases)], default="all")
    args = parser.parse_args()
    for cls in cases:
        if args.case in ("all", cls.case):
            grid["run"](cls)
