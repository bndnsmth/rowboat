#!/usr/bin/env python3
"""Exercise native Wayland events in an isolated headless Sway compositor.

All state lives under the temporary directory. No messages are sent to the
user's compositor, even if launching the test compositor fails.
"""
from contextlib import contextmanager
from html import escape
import json
import os
from pathlib import Path
import subprocess as sp
import tempfile
import time

BASE = Path(__file__).resolve().parents[1]
GUI = BASE / os.getenv("ROWBOAT_TEST_GUI", "bin/rowboat")
CTL = BASE / os.getenv("ROWBOAT_TEST_CTL", "bin/rowboatctl")
OUT = BASE / os.getenv("ROWBOAT_TEST_OUT", ".deps/captures")


def wait(test, reason, timeout=8):
    limit = time.monotonic() + timeout
    while time.monotonic() < limit:
        value = test()
        if value:
            return value
        time.sleep(0.075)
    raise AssertionError(reason)


def stop(p):
    if p.poll() is None:
        p.terminate()
        try:
            p.wait(3)
        except sp.TimeoutExpired:
            p.kill()
            p.wait()


def private_bus(root, env, *, accessibility=False, log=None):
    """Limit activation to the services used by this fixture.

    A stock session bus lets an appearance probe start the desktop portal
    and mount a document filesystem at $XDG_RUNTIME_DIR/doc. That filesystem
    can still be disconnecting when the temporary directory is removed.
    """
    services = root / "services"
    services.mkdir(mode=0o700)
    if accessibility:
        launcher = Path("/usr/share/dbus-1/services/org.a11y.Bus.service")
        (services / launcher.name).write_bytes(launcher.read_bytes())
    config = root / "session.conf"
    config.write_text(f"""<busconfig>
      <type>session</type>
      <listen>{escape(env["DBUS_SESSION_BUS_ADDRESS"])}</listen>
      <auth>EXTERNAL</auth>
      <servicedir>{escape(str(services))}</servicedir>
      <policy context="default">
        <allow send_destination="*"/>
        <allow receive_sender="*"/>
        <allow own="*"/>
      </policy>
    </busconfig>""")
    return sp.Popen(["dbus-daemon", "--nofork", f"--config-file={config}"],
                    env=env, stdout=log, stderr=sp.STDOUT)


@contextmanager
def session(root, *, x11=False):
    conf = root / "sway.conf"
    conf.write_text("""output * mode 1280x800
default_border none
default_floating_border none
seat seat0 hide_cursor 500
focus_follows_mouse no
""" + ('xwayland force\nexec printenv DISPLAY > "$XDG_RUNTIME_DIR/x-display"\n'
       if x11 else 'xwayland disable\n'))
    var = {k: v for k, v in os.environ.items() if k in
           ("PATH", "HOME", "USER", "LANG", "LC_ALL", "TZ", "LD_LIBRARY_PATH", "VK_ICD_FILENAMES")}
    var.update(XDG_RUNTIME_DIR=str(root), TMPDIR=str(root), WLR_BACKENDS="headless",
               WLR_LIBINPUT_NO_DEVICES="1", WLR_RENDERER="gles2",
               WLR_RENDER_DRM_DEVICE=os.getenv("ROWBOAT_RENDER_DEVICE", "/dev/dri/renderD128"),
               ROWBOAT_DATA_DIR=str(root / "state"))
    with (root / "sway.log").open("w") as log:
        compositor = sp.Popen(["sway", "-c", conf], env=var, stdout=log, stderr=sp.STDOUT)
        try:
            def socket():
                if compositor.poll() is not None:
                    raise RuntimeError((root / "sway.log").read_text())
                return next(root.glob("sway-ipc.*.sock"), None)
            var["SWAYSOCK"] = str(wait(socket, "No test compositor socket"))
            var["WAYLAND_DISPLAY"] = wait(lambda: next(
                (p.name for p in root.glob("wayland-*") if p.is_socket()), None),
                "No test Wayland display")
            if x11:
                info = root / "x-display"
                display = wait(lambda: info.is_file() and info.read_text().strip(),
                               "No Xwayland DISPLAY from private Sway")
                assert display.startswith(":") and display[1:].isdigit(), display
                var["DISPLAY"] = display
            helper = root / "mouse"
            sp.run(["cc", BASE / "scripts/test-pointer.c", "-lwayland-client", "-o", helper],
                   env=var, check=True)
            mouse = sp.Popen([helper], env=var)
            # Keep the keyboard capability advertised across individual
            # wtype commands, including before the first key reaches the app.
            keyboard = sp.Popen(["wtype", "-s", "300000", ""], env=var)
            try:
                def has_mouse():
                    if mouse.poll() is not None:
                        raise RuntimeError("Could not create a virtual test pointer")
                    seats = json.loads(sp.check_output(["swaymsg", "-rt", "get_seats"], env=var))
                    return any(s["capabilities"] & 3 == 3 for s in seats)
                wait(has_mouse, "Test compositor has no keyboard or pointer")
                yield var
            finally:
                stop(keyboard)
                stop(mouse)
        finally:
            stop(compositor)


class Driver:
    def __init__(self, root, env):
        self.root = root
        self.env = env
        self.app = None
        self.log = root / "desktop.log"
        self.state = root / "state"

    def run(self, *args):
        if self.app and self.app.poll() is not None:
            raise RuntimeError(f"Desktop exited with {self.app.returncode}: {self.log.read_text()}")
        return sp.run(args, env=self.env, check=True, text=True, stdout=sp.PIPE,
                      timeout=10).stdout

    def windows(self):
        def count(node):
            return int(node.get("pid") == self.app.pid) + sum(count(n) for n in
                        node.get("nodes", []) + node.get("floating_nodes", []))
        return count(json.loads(self.run("swaymsg", "-r", "-t", "get_tree")))

    def start(self, *args):
        with self.log.open("a") as log:
            self.app = sp.Popen([GUI, *args], env=self.app_env(), stdout=log, stderr=sp.STDOUT)
        wait(self.windows, "Native window failed to open")
        time.sleep(0.45)

    def app_env(self):
        return self.env

    def quit(self):
        self.run("swaymsg", "[con_id=__focused__]", "kill")
        assert self.app.wait(10) == 0, self.log.read_text()
        self.app = None

    def confirm_quit(self, capture, *, discard=False):
        """Require a close prompt. The rightmost action keeps any saved edits."""
        self.run("swaymsg", "[con_id=__focused__]", "kill")
        time.sleep(.3)
        assert self.app.poll() is None, "Expected a guarded close"
        self.snap(capture)
        rect = json.loads(self.run("swaymsg", "-rt", "get_outputs"))[0]["rect"]
        self.click(rect["width"] // 2 + (27 if discard else 208), rect["height"] // 2 + 126)
        assert self.app.wait(10) == 0, self.log.read_text()
        self.app = None

    def key(self, key, *mods):
        args = ["wtype", "-s", "55", "-d", "45"]
        for m in mods:
            args.extend(["-M", m])
        args.extend(["-k", key])
        for m in reversed(mods):
            args.extend(["-m", m])
        self.run(*args)
        time.sleep(0.16)

    def text(self, value):
        self.run("wtype", "-s", "55", "-d", "30", "--", value)
        time.sleep(0.14)

    def click(self, x, y, button="button1"):
        self.run("swaymsg", "seat", "seat0", "cursor", "set", str(x), str(y))
        self.run("swaymsg", "seat", "seat0", "cursor", "press", button)
        self.run("swaymsg", "seat", "seat0", "cursor", "release", button)
        time.sleep(0.17)

    def scroll(self, x, y, distance):
        self.run("swaymsg", "seat", "seat0", "cursor", "set", str(x), str(y))
        sp.run([self.root / "mouse", "scroll"], input=f"{distance}\n",
               env=self.env, text=True, check=True, timeout=5)
        time.sleep(.35)

    def snap(self, name):
        OUT.mkdir(exist_ok=True, parents=True)
        path = OUT / f"native-{name}.png"
        self.run("grim", path)
        return path

    def command(self, text):
        self.key("p", "ctrl", "shift")
        self.text(text)
        self.key("Return")

    def data(self, name="session"):
        path = self.state / f"{name}.json"
        return json.loads(path.read_text()) if path.exists() else {}

    def exercise(self):
        self.run("python3", BASE / "scripts/recovery-demo.py", self.state)
        db = self.root / "Shop.sqlite"
        self.run(CTL, "--database-file", db, "--create", "query", "--file", BASE / "docs/examples/shop.sql")
        state = self.data("state")
        state["connections"][0]["file"]["path"] = str(db)
        (self.state / "state.json").write_text(json.dumps(state))
        self.start("--connection", "Shop", "--query", BASE / "docs/examples/orders.sql")
        wait(lambda: len(self.data("state")["history"]) == 4, "Initial file was not run exactly once")
        self.snap("startup")
        self.key("t", "ctrl")
        self.text("select 42;")
        self.key("Return", "ctrl")
        wait(lambda: len(self.data("state")["history"]) == 5, "Keyboard SQL execution failed")
        entry = self.data("state")["history"][-1]
        assert entry["sql"].strip().lower() == "select 42;" and not entry.get("error"), entry
        self.snap("executed")
        self.click(335, 488)
        self.key("Return", "ctrl")
        assert len(self.data("state")["history"]) == 5
        self.key("F6")
        self.key("s", "ctrl")
        self.text("Keyboard test")
        self.snap("save")
        self.key("Return")
        wait(lambda: len(self.data("state")["snippets"]) == 4, "Keyboard save failed")
        assert self.data("state")["snippets"][-1]["name"] == "Keyboard test"
        self.text(" ")
        self.key("w", "ctrl")
        self.key("Escape")
        self.key("p", "ctrl", "shift")
        self.text("run")
        self.key("Return", "ctrl")
        self.snap("commands")
        assert len(self.data("state")["history"]) == 5
        self.key("Escape")
        self.key("p", "ctrl")
        self.text("orders")
        self.snap("quick")
        self.key("Escape")
        self.command("split")
        self.snap("split")
        self.click(900, 180)
        self.key("a", "ctrl")
        self.text("select 89;")
        self.key("Return", "ctrl")
        wait(lambda: len(self.data("state")["history"]) == 6, "Split pane did not run")
        assert self.data("state")["history"][-1]["sql"].strip() == "select 89;"
        self.click(470, 180)
        self.key("Return", "ctrl")
        wait(lambda: len(self.data("state")["history"]) == 7, "Left split lost focus")
        assert self.data("state")["history"][-1]["sql"].strip() == "select 42;"
        self.command("split")
        self.key("t", "ctrl")
        self.text("select * from customers")
        self.key("F12", "ctrl")
        self.snap("definition")
        self.key("Escape")
        self.key("a", "ctrl")
        self.text("select :value;")
        self.key("Return", "ctrl")
        self.text("temporary-input-1234")
        self.snap("parameters")
        self.click(943, 737)
        wait(lambda: len(self.data("state")["history"]) == 8, "Parameter run did not finish")
        entry = self.data("state")["history"][-1]
        assert entry["sql"] == "select :value;" and not entry.get("error"), entry
        self.command("theme")
        self.text("latte")
        self.key("Return")
        self.snap("preview")
        assert self.data("state")["preferences"]["theme"] == "system"
        self.click(975, 734)
        wait(lambda: self.data("state")["preferences"]["theme"] == "catppuccin-latte", "Theme did not persist")
        self.snap("theme")
        self.quit()
        archive = self.data()
        assert any(t["sql"].strip().lower() == "select 42;" for t in archive["tabs"])
        assert any(t["sql"] == "select 89;" for t in archive["tabs"])
        for path in self.state.glob("*.json"):
            assert "temporary-input-1234" not in path.read_text()
        self.start()
        self.snap("relaunch")
        self.quit()
        assert len(self.data("state")["history"]) == 8


def main():
    os.chdir(BASE)
    OUT.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(prefix="rowboat-sway-") as folder:
        root = Path(folder)
        with session(root) as env:
            driver = Driver(root, env)
            try:
                driver.exercise()
            except Exception:
                if driver.app and driver.app.poll() is None:
                    driver.snap("failure")
                if driver.log.exists():
                    print(driver.log.read_text()[-3000:])
                raise
            finally:
                if driver.app:
                    stop(driver.app)
    print("Native desktop checks passed")


if __name__ == "__main__":
    main()
