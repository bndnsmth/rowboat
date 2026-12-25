#!/usr/bin/env python3
"""Real desktop and Secret Service round trip in a private Wayland session.

The D-Bus socket, keyring, home, profile directory and PostgreSQL volume
are all test-owned. No keyring operation is sent to the caller's bus.
"""
from contextlib import contextmanager
import os
from pathlib import Path
import runpy
import secrets
import subprocess as sp
import tempfile
import time
from urllib.parse import quote

desktop = runpy.run_path(str(Path(__file__).with_name("desktop-tests.py")))
BASE, CTL = desktop["BASE"], desktop["CTL"]
wait, stop = desktop["wait"], desktop["stop"]


@contextmanager
def service(root, env):
    for folder in ("home", "data", "config", "control"):
        (root / folder).mkdir(mode=0o700)
    addr = f"unix:path={root}/bus"
    env.update(HOME=str(root / "home"), XDG_DATA_HOME=str(root / "data"),
               XDG_CONFIG_HOME=str(root / "config"), DBUS_SESSION_BUS_ADDRESS=addr,
               GTK_THEME="Adwaita:dark", NO_AT_BRIDGE="1")
    bus = desktop["private_bus"](root, env)
    try:
        wait(lambda: (root / "bus").is_socket(), "No private D-Bus socket")
        daemon = sp.Popen(["gnome-keyring-daemon", "--foreground", "--components=secrets",
                           "--unlock", "--control-directory", root / "control"],
                          env=env, stdin=sp.PIPE, stdout=sp.DEVNULL)
        try:
            daemon.stdin.write(secrets.token_bytes(32).hex().encode())
            daemon.stdin.close()

            def ready():
                if daemon.poll() is not None:
                    raise RuntimeError("Private keyring exited")
                return "true" in sp.check_output([
                    "gdbus", "call", "--session", "--dest", "org.freedesktop.DBus",
                    "--object-path", "/org/freedesktop/DBus",
                    "--method", "org.freedesktop.DBus.NameHasOwner", "org.freedesktop.secrets"],
                    env=env, text=True)
            wait(ready, "Private keyring not ready")
            yield
        finally:
            stop(daemon)
    finally:
        stop(bus)


@contextmanager
def postgres(*, multiline=True, database="workbench", ctl=CTL):
    if database not in ("workbench", "rowboat"):
        raise ValueError("Expected a disposable fixture database")
    password = secrets.token_hex(13)
    assert sp.check_output(["podman", "info", "--format", "{{.Host.Security.Rootless}}"],
                           text=True).strip() == "true"
    container = sp.check_output([
        "podman", "run", "-d", "--pull=never", "--label", "io.rowboat.fixture=blood-gui",
        "-p", "127.0.0.1::5432", "-e", "POSTGRES_PASSWORD", "-e", f"POSTGRES_DB={database}",
        "--tmpfs", "/var/lib/postgresql", "docker.io/library/postgres:18"],
        env={**os.environ, "POSTGRES_PASSWORD": password}, text=True).strip()
    try:
        endpoint = sp.check_output(["podman", "port", container, "5432"], text=True).strip()
        assert endpoint.startswith("127.0.0.1:")
        clean = f"postgres://postgres@{endpoint}/{database}?sslmode=disable"
        var = {"PATH": os.environ["PATH"], "ROWBOAT_PASSWORD": password}
        wait(lambda: sp.run([ctl, "--url", clean, "ping"], env=var,
                             capture_output=True).returncode == 0, "Postgres unavailable", 25)
        if not multiline:
            yield endpoint, password
            return
        # initdb's password-file format stops at the first line. Change the
        # disposable role over a private file so the fixture includes Unicode
        # and a trailing line break without putting the password in argv.
        password = password + "Δ🦀\n"
        with tempfile.NamedTemporaryFile(mode="w", suffix=".sql") as sql:
            sql.write(f"ALTER USER postgres PASSWORD '{password}';")
            sql.flush()
            sp.run([ctl, "--url", clean, "query", "--file", sql.name], env=var,
                   check=True, capture_output=True)
        yield endpoint, password
    finally:
        sp.run(["podman", "rm", "-f", container], check=True, stdout=sp.DEVNULL)


class Driver(desktop["Driver"]):
    @contextmanager
    def clipboard_offer(self, content):
        sp.run(["wl-copy", "--type", "text/plain;charset=utf-8"], input=content,
               env=self.env, check=True, stdout=sp.DEVNULL)
        # wl-copy forks before the compositor necessarily has the selection.
        # Check the actual bytes on this private seat before sending Ctrl+V;
        # do not print them (the URL may contain a fixture password).
        def offered():
            result = sp.run(["wl-paste", "-n", "--type", "text/plain;charset=utf-8"],
                            env=self.env, capture_output=True, timeout=5)
            return result.returncode == 0 and result.stdout == content
        try:
            wait(offered, "Clipboard offer did not reach the private compositor")
            yield
        finally:
            self.run("wl-copy", "--clear")

    def paste(self, text):
        with self.clipboard_offer(text.encode()):
            self.key("v", "ctrl")

    def history(self, n):
        return wait(lambda: len(self.data("state").get("history", [])) == n,
                    f"Expected {n} history entries")

    def exercise(self, endpoint, password):
        self.start()
        self.click(690, 489)
        url = f"postgresql://postgres:{quote(password, safe='')}@{endpoint}/workbench?sslmode=disable"
        self.paste(url)
        self.snap("url")
        self.key("Return")
        self.snap("url-parsed")
        self.click(828, 529)
        self.click(540, 717)
        time.sleep(.6)
        self.snap("tested")
        assert not self.data("state").get("connections"), "Test saved a profile"
        self.click(1029, 717)
        wait(lambda: self.data("state").get("last_connection_id"), "Save & Connect failed")
        profile, = self.data("state")["connections"]
        assert profile["database"] == "workbench" and profile["host"] == "127.0.0.1"
        credential = ["secret-tool", "lookup", "--", "application", "keel", "connection-id", profile["id"]]
        assert self.run(*credential) == password, "Private keyring did not remember the password"
        self.snap("connected-postgres")
        self.text("select current_database();")
        self.key("Return", "ctrl")
        self.history(1)
        self.quit()
        startup = self.root / "verification.sql"
        startup.write_text("SELECT 'Connected again' AS status;")
        self.start("--connection", profile["id"], "--query", startup)
        self.history(2)
        assert not self.data("state")["history"][-1].get("error")
        self.snap("keyring-reopen")
        self.command("switch database")
        self.snap("databases")
        self.text("postgres")
        self.key("Return")
        time.sleep(.5)
        self.snap("switched")
        assert self.data("state")["connections"] == [profile], "Switched the stored default"
        assert len(self.data("state")["history"]) == 2, "SQL replayed on switch"
        self.key("t", "ctrl")
        self.paste("select 1 / (current_database() = 'postgres')::int;")
        self.key("Return", "ctrl")
        self.history(3)
        assert not self.data("state")["history"][-1].get("error"), "Database switch failed"
        self.key("a", "ctrl")
        self.paste("SET search_path=pg_catalog; SELECT current_schema();")
        self.key("Return", "ctrl", "shift")
        self.history(4)
        self.snap("verified-schema")
        self.key("a", "ctrl")
        self.paste("SELECT i, repeat('a',64) FROM generate_series(1,1000) i; SELECT pg_sleep(20);")
        self.key("Return", "ctrl", "shift")
        time.sleep(.6)
        self.snap("streaming")
        assert len(self.data("state")["history"]) == 4, "Slow query unexpectedly finished"
        self.click(282, 223)  # Stop below the editor
        self.history(5)
        entry = self.data("state")["history"][-1]
        assert "cancel" in entry.get("error", "").lower() and entry["row_count"] == 0, entry
        self.snap("cancelled")
        # The backend can still have the tail in its socket buffer. History
        # records failure, while the last received row remains available.
        self.key("F6")
        self.key("End", "ctrl")
        self.key("Home")
        self.key("c", "ctrl")
        assert 513 <= int(self.run("wl-paste", "-n")) <= 1000
        self.key("F6")
        self.key("a", "ctrl")
        self.paste("SELECT 123;")
        self.key("Return", "ctrl")
        self.history(6)
        assert not self.data("state")["history"][-1].get("error"), "Session did not recover"
        self.quit()
        self.run(CTL, "--connection", profile["id"], "ping")
        for path in [self.log, *self.state.glob("*.json")]:
            assert password not in path.read_text(), "Secret in persistent data"
        # Leave the saved profile but close the retained workspace for removal.
        self.data_path = self.state / "session.json"
        self.data_path.rename(self.state / "closed-backup.json")
        self.start()
        self.key("Down")
        self.key("Return")
        self.snap("connection-detail")
        self.click(577, 572)
        self.snap("remove")
        self.click(994, 572)
        wait(lambda: self.data("state")["connections"] == [], "Profile removal failed")
        assert sp.run(credential, env=self.env, capture_output=True).returncode == 1
        assert len(self.data("state")["history"]) == 6
        self.quit()


def main():
    os.chdir(BASE)
    with postgres() as (endpoint, password), tempfile.TemporaryDirectory(prefix="rb-service-") as tmp:
        root = Path(tmp)
        with desktop["session"](root) as env, service(root, env):
            driver = Driver(root, env)
            try:
                driver.exercise(endpoint, password)
            except Exception:
                if driver.app and driver.app.poll() is None:
                    driver.snap("connection-failure")
                raise
            finally:
                if driver.app:
                    stop(driver.app)
    print("Native connection manager, private keyring and PostgreSQL checks passed")


if __name__ == "__main__":
    main()
