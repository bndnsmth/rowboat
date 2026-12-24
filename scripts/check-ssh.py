#!/usr/bin/env python3
"""Exercise the private socket and both libpq channels on transport-tests.sh's Linux fixture."""
from contextlib import closing, contextmanager
import json
import os
from pathlib import Path
import runpy
import select
import shlex
import shutil
import signal
import socket
import stat
import subprocess as sp
import sys
import tempfile
import time


def wait(check, message, seconds=5):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if value := check():
            return value
        time.sleep(.04)
    raise AssertionError(message)


def listeners(pid):
    """Only report listeners owned by the test process, never other programs."""
    proc = Path(f"/proc/{pid}")
    owned = {fd.stat().st_ino for fd in (proc / "fd").iterdir() if stat.S_ISSOCK(fd.stat().st_mode)}
    endpoints = []
    for line in (proc / "net/tcp").read_text().splitlines()[1:]:
        cols = line.split()
        if int(cols[9]) in owned and cols[3] == "0A":
            addr, port = cols[1].split(":")
            assert addr == "0100007F", "The fixture listener must be local"
            endpoints.append(("127.0.0.1", int(port, 16)))
    return endpoints


@contextmanager
def running(command, env):
    with sp.Popen(command, env=env, stdout=sp.PIPE, stderr=sp.PIPE, stdin=sp.DEVNULL) as p:
        try:
            yield p
        finally:
            if p.poll() is None:
                p.terminate()
                try:
                    p.communicate(timeout=6)
                except sp.TimeoutExpired:
                    p.kill()


def mcp(binary, env, trust, fixture, tmp, sleeper, sleeping):
    """Keep the stdio server alive across success, cancellation and the next tool."""
    with sp.Popen([binary, "--ssh-known-hosts", trust, "mcp"], env=env,
                  stdout=sp.PIPE, stderr=sp.PIPE, stdin=sp.PIPE) as child:
        def send(method, params, rid=None):
            frame = dict(jsonrpc="2.0", method=method, params=params)
            if rid is not None:
                frame["id"] = rid
            child.stdin.write(json.dumps(frame).encode() + b"\n")
            child.stdin.flush()

        def read(rid):
            assert select.select([child.stdout], [], [], 8)[0], "No MCP response"
            msg = json.loads(child.stdout.readline())
            assert msg["id"] == rid and "error" not in msg, msg
            return msg["result"]

        def query(rid, sql):
            send("tools/call", dict(name="query", arguments=dict(connection_id=fixture, sql=sql)), rid)

        try:
            send("initialize", dict(protocolVersion="2025-11-25", capabilities={},
                                    clientInfo=dict(name="private-ssh", version="1")), 1)
            assert read(1)["serverInfo"]["name"] == "rowboatctl"
            send("notifications/initialized", {})
            query(2, "SELECT ssl::int FROM pg_stat_ssl WHERE pid=pg_backend_pid()")
            assert read(2)["structuredContent"]["results"][0]["rows"] == [["1"]]
            assert not list(tmp.iterdir())
            query(3, sleeper)
            wait(sleeping, "MCP did not open the SSH connection")
            send("notifications/cancelled", dict(requestId=3))
            wait(lambda: not list(tmp.iterdir()) and not sleeping(), "MCP did not release its cancelled tunnel")
            query(4, "SELECT 42")
            assert read(4)["structuredContent"]["results"][0]["rows"] == [["42"]]
            assert not list(tmp.iterdir())
            child.stdin.close()
            assert child.wait(6) == 0 and not child.stdout.read() and not child.stderr.read()
        finally:
            if child.poll() is None:
                child.kill()
    print("MCP: SSH opened per tool, cancelled SQL stopped, subsequent query succeeded, no idle tunnels.")


def gui(cert, trust, admin, sleeper, sleeping):
    transaction = runpy.run_path(str(Path(__file__).with_name("transaction-tests.py")))
    desktop = transaction["desktop"]
    # Use the same OpenSSH client as the CLI; isolate its trust files because
    # the desktop normally consults the operating system user's known_hosts.
    ssh = shlex.quote(shutil.which("ssh"))
    with tempfile.TemporaryDirectory(prefix="rb-g-") as temp:
        root = Path(temp)
        with desktop["session"](root) as env:
            env.update(HOME=temp, PATH=temp + ":" + env["PATH"], XDG_CONFIG_HOME=str(root / "config"))
            (root / "ssh").write_text(f"#!/bin/sh\nexec {ssh} -o UserKnownHostsFile={shlex.quote(str(trust))} "
                                      '-o GlobalKnownHostsFile=/dev/null "$@"\n')
            (root / "ssh").chmod(0o700)
            (root / "secret-tool").write_text("#!/bin/sh\nexit 1\n")
            (root / "secret-tool").chmod(0o700)
            d = transaction["Driver"](root, env)
            d.state.mkdir(mode=0o700)
            (d.state / "state.json").write_text(json.dumps({"connections": [cert]}))
            init = root / "start.sql"
            init.write_text("CREATE TEMP TABLE proof AS SELECT pg_backend_pid() AS pid;")
            try:
                d.start("--connection", cert["id"], "--query", init)
                d.history(1)
                assert not d.data("state")["history"][-1].get("error")
                backend = "SELECT pid FROM pg_stat_activity WHERE application_name='Rowboat' AND usename='rowboat_cert'"
                session, = admin(backend)
                channel, = listeners(d.app.pid)
                d.key("a", "ctrl")
                d.paste(sleeper)
                d.key("Return", "ctrl")
                wait(sleeping, "Desktop did not start its long query")
                d.key("Escape")
                d.history(2)
                assert "cancel" in d.data("state")["history"][-1]["error"].lower()
                assert admin(backend) == [session]
                d.execute("SELECT 1 / (pid = pg_backend_pid())::int AS same_session FROM proof;")
                assert admin(backend) == [session] and listeners(d.app.pid) == [channel]
                d.snap("ssh-after-cancel")
                d.key("a", "ctrl")
                d.paste("SELECT pg_terminate_backend(pg_backend_pid());")
                d.key("Return", "ctrl")
                d.history(4)
                assert d.data("state")["history"][-1].get("error")
                wait(lambda: not list(root.glob(".rb.blood-tmp-*")) and not listeners(d.app.pid),
                     "Retired workspace held its SSH master, database socket or listener")
                d.snap("ssh-disconnected")
                d.quit_unverified()
            finally:
                if d.app:
                    desktop["stop"](d.app)
    print("Desktop: cancelled query kept the verified SSH session; terminated backend released all transport resources.")


def check(work, admin_url, binary):
    state = work / "state" / "state.json"
    base, = json.loads(state.read_bytes())["connections"]
    tmp = work / "tmp"
    tmp.mkdir(mode=0o700)
    store = work / "private"
    store.mkdir(mode=0o700)
    fixture = "ssh-" + work.name.split(".")[-1].lower()
    profile = store / "state.json"
    cert = dict(base, id=fixture)
    login = dict(cert, username="rowboat_plain", ssl_cert=None, ssl_key=None)
    trust = work / "client/known_hosts"
    ssh = [binary, "--connection", fixture, "--ssh-known-hosts", trust]
    env = dict(os.environ, ROWBOAT_DATA_DIR=str(store), TMPDIR=str(tmp), ROWBOAT_PASSWORD="")

    def choose(mode, original=cert):
        env["ROWBOAT_PASSWORD"] = "" if original is cert else os.environ["ROWBOAT_PASSWORD"]
        profile.write_text(json.dumps({"connections": [dict(original, ssl_mode=mode)]}))

    def query(*args, fail=False):
        before = profile.read_bytes()
        r = sp.run([*ssh, "query", "--format", "json", "--timeout", "12s", *args],
                   capture_output=True, timeout=22, env=env)
        assert before == profile.read_bytes() and not list(tmp.iterdir())
        assert os.environ["ROWBOAT_PASSWORD"].encode() not in r.stdout + r.stderr
        if fail:
            assert r.returncode in (1, 2) and not r.stdout
            return
        if r.returncode:
            ping = sp.run([*ssh, "ping"], capture_output=True, timeout=15, env=env)
            assert os.environ["ROWBOAT_PASSWORD"].encode() not in ping.stdout + ping.stderr
            raise AssertionError((json.loads(before)["connections"][0]["ssl_mode"],
                                  r.stderr[:300], ping.stderr[:300]))
        return json.loads(r.stdout)

    def admin(sql):
        output = sp.check_output([binary, "--url", admin_url, "query", "--format", "json", "--sql", sql],
                                 stderr=sp.PIPE, timeout=4)
        return json.loads(output)

    tls = "SELECT ssl::int AS tls FROM pg_stat_ssl WHERE pid=pg_backend_pid()"
    for mode in ("verify-full", "verify-ca", "require", "prefer"):
        choose(mode)
        assert query("--sql", tls) == [{"tls": "1"}]
    choose("allow")
    query("--sql", tls, fail=True)
    choose("require", login)
    query("--sql", tls, fail=True)
    for mode in ("disable", "prefer"):
        choose(mode, login)
        assert query("--sql", tls) == [{"tls": "0"}]
    print("SSH: verified TLS, client identity, required TLS, prefer retry, disabled TLS and invalid mode.")

    choose("verify-full")
    data = ("北τ🛶abc" * 400000) + "end"
    sql = work / "big.sql"
    sql.write_text(f"SELECT '{data}'::text AS echoed")
    assert query("--file", sql) == [{"echoed": data}]
    print(f"SSH: {len(data.encode()):,} bytes echoed exactly in both directions over mTLS.")

    # Closing a connection alone leaves pg_sleep running. Observing its prompt
    # disappearance proves the independent cancellation stream reached PostgreSQL.
    sleeper = "SELECT pg_sleep(35) AS ssh_cancel"
    def sleeping():
        return admin("SELECT pid FROM pg_stat_activity WHERE state='active' AND wait_event='PgSleep' "
                     "AND query LIKE 'SELECT pg_sleep(35) AS ssh_cancel%'")

    for mode in ("verify-full", "disable"):
        choose(mode, cert if mode == "verify-full" else login)
        with running([*ssh, "query", "--format", "json-envelope", "--sql", sleeper], env) as p:
            wait(sleeping, "No live SSH query")
            folder, = tmp.iterdir()
            assert folder.is_dir() and stat.S_IMODE(folder.stat().st_mode) == 0o700
            db_socket = folder / ".s.PGSQL.5432"
            assert db_socket.is_socket() and stat.S_IMODE(db_socket.stat().st_mode) == 0o600
            assert (folder / "c").is_socket()
            addresses = listeners(p.pid)
            if mode == "disable":
                assert not addresses, addresses
            else:
                address, = addresses
                with closing(socket.create_connection(address, timeout=.2)) as other:
                    # A normal PostgreSQL SSLRequest on a second local socket
                    # must never elicit a server response or become a cancel.
                    other.sendall(bytes.fromhex("0000000804d2162f"))
                    try:
                        assert not other.recv(1), "A different local client reached the database"
                    except (TimeoutError, ConnectionResetError):
                        pass
            p.send_signal(signal.SIGINT)
            out, err = p.communicate(timeout=4)
            assert p.returncode == 130 and json.loads(out)["status"] == "cancelled", (p.returncode, err[:180])
            wait(lambda: not sleeping(), "Cancelled SQL still executing", seconds=2)
            assert not list(tmp.iterdir()), "SSH files survived interruption"
            for address in addresses:
                with closing(socket.socket()) as s:
                    assert s.connect_ex(address) != 0, "SSH listener leaked"
    choose("verify-full")
    r = sp.run([*ssh, "query", "--format", "json-envelope", "--sql", sleeper, "--timeout", "300ms"],
               env=env, timeout=6, capture_output=True)
    assert r.returncode == 124 and json.loads(r.stdout)["status"] == "timeout"
    assert not list(tmp.iterdir()) and not sleeping()
    print("SSH: private modes, paired client, SIGINT and timeout stopped real queries and released sockets.")
    mcp(binary, env, trust, fixture, tmp, sleeper, sleeping)
    if os.getenv("ROWBOAT_TEST_GUI"):
        gui(cert, trust, admin, sleeper, sleeping)

    # A cancelled restore owns its client container and temporary TCP forward.
    path = work / "slow.sql"
    path.write_text("CREATE TABLE ssh_cancelled(id int);\nSELECT pg_sleep(4);\n")
    with running([*ssh, "restore", path], env) as p:
        def owned_client():
            return sp.check_output(["podman", "ps", "-q", "--filter",
                                    f"label=io.rowboat.connection-id={fixture}"], text=True).strip()
        client = wait(owned_client, "The restore container never started")
        wait(lambda: admin("SELECT pid FROM pg_stat_activity WHERE wait_event='PgSleep' "
                           "AND application_name='Rowboat backup/restore'"), "Missing restore session")
        config = json.loads(sp.check_output(["podman", "inspect", "--format", "{{json .Config.Env}}", client]))
        assert not any(k.startswith("PGPASSWORD=") for k in config)
        port, = [int(v[7:]) for v in config if v.startswith("PGPORT=")]
        p.send_signal(signal.SIGINT)
        out, err = p.communicate(timeout=10)
        assert p.returncode == 130 and not out, (p.returncode, err[:180])
        assert not owned_client() and not list(tmp.iterdir())
        with closing(socket.socket()) as s:
            assert s.connect_ex(("127.0.0.1", port)) != 0, "Restore listener leaked"
        wait(lambda: not admin("SELECT pid FROM pg_stat_activity WHERE application_name='Rowboat backup/restore'"),
             "psql stayed connected", seconds=6)
        assert admin("SELECT to_regclass('ssh_cancelled') AS name") == [{"name": None}]
    print("SSH: interrupted Podman restore left no container, listener, private files or committed table.")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable Python assertions")
    check(Path(sys.argv[1]).resolve(), sys.argv[2], Path(sys.argv[3]).resolve())
