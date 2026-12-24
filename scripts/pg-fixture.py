"""Private loopback PostgreSQL fixtures and reply faults for CLI and GUI tests."""
from contextlib import contextmanager
import os
from pathlib import Path
import runpy
import secrets
import socket
import subprocess as sp
import tempfile
import threading


def postgres(root, ctl):
    """Use rootless Podman by default, or set ROWBOAT_TEST_POSTGRES_BIN to
    the directory containing initdb and pg_ctl for a fresh local cluster.
    """
    tools = os.environ.get("ROWBOAT_TEST_POSTGRES_BIN")
    if tools:
        return local_postgres(Path(root), Path(tools), ctl)
    container = runpy.run_path(str(Path(__file__).with_name("connection-tests.py")))
    return container["postgres"](multiline=False, ctl=ctl)


@contextmanager
def local_postgres(work, tools, ctl):
    """Run a disposable, password-protected cluster without a container runtime."""
    tools = tools.resolve(strict=True)
    data = work / "cluster"
    password = secrets.token_hex(13)
    env = dict(PATH=os.environ["PATH"], HOME=str(work), ROWBOAT_DATA_DIR=str(work / "setup"))
    with tempfile.NamedTemporaryFile(dir=work, mode="w") as secret:
        secret.write(password + "\n")
        secret.flush()
        sp.run([tools / "initdb", "-D", data, "-U", "postgres", "--encoding=UTF8",
                "--locale=C", "--auth=scram-sha-256", "--pwfile=" + secret.name],
               env=env, check=True, stdout=sp.DEVNULL, timeout=60)
    with socket.socket() as reserved:
        reserved.bind(("127.0.0.1", 0))
        port = reserved.getsockname()[1]
    with (data / "postgresql.conf").open("a") as config:
        config.write(f"\nlisten_addresses = '127.0.0.1'\nunix_socket_directories = ''\nport = {port}\n")
    manage = [tools / "pg_ctl", "-D", data, "-w", "-t", "45", "-s"]
    try:
        sp.run([*manage, "-l", work / "server.log", "start"], env=env, check=True)
        endpoint = f"127.0.0.1:{port}"
        sp.run([ctl, "--url", f"postgres://postgres@{endpoint}/postgres?sslmode=disable",
                "query", "--sql", "CREATE DATABASE workbench"], env=dict(env, ROWBOAT_PASSWORD=password),
               stdin=sp.DEVNULL, capture_output=True, timeout=30, check=True)
        yield endpoint, password
    finally:
        if (data / "postmaster.pid").exists():
            sp.run([*manage, "stop", "-m", "fast"], env=env, check=True)


class ReplyFault:
    def __init__(self, endpoint):
        host, port = endpoint.split(":")
        assert host == "127.0.0.1" and 1024 <= int(port) < 65536
        self.backend = host, int(port)
        self.drop = threading.Event()
        self.commit_fault = "disconnect"
        self.lost = threading.Event()
        self.hold_rollback = threading.Event()
        self.rollback_seen = threading.Event()
        self.release_rollback = threading.Event()
        self.drop_rollback = False
        self.hold_next = threading.Event()
        self.held = threading.Event()
        self.refuse = threading.Event()
        self.refused = threading.Event()
        self.stopped = threading.Event()
        self.hold_catalog = threading.Event()
        self.catalog_seen = threading.Event()
        self.release_catalog = threading.Event()
        self.clients = []
        self.accepted = 0

    @staticmethod
    def read(sock, n):
        data = bytearray()
        while len(data) < n:
            part = sock.recv(n - len(data))
            if not part:
                raise EOFError
            data.extend(part)
        return data

    @staticmethod
    def finish(sock):
        try:
            sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        sock.close()

    def requests(self, client, server):
        try:
            while buf := client.recv(65536):
                server.sendall(buf)
        except OSError:
            pass
        finally:
            self.finish(server)

    def command_tag(self, body):
        """Allow a fixture to delay/omit a single CommandComplete frame."""
        return body

    def before_reply(self, client):
        """Optional per-connection protocol timing hook, before forwarding a frame."""

    def data_row(self, body):
        """Optional timing hook for a fixture's DataRow. Never record its contents."""

    def send_reply(self, client, header, body):
        """Forward one complete backend frame; isolated fixtures may inject a fault."""
        client.sendall(header + body)

    def replies(self, client):
        server = socket.create_connection(self.backend, timeout=5)
        server.settimeout(None)
        server.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        client.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        sender = threading.Thread(target=self.requests, args=(client, server), daemon=True)
        sender.start()
        try:
            while True:
                header = self.read(server, 5)
                size = int.from_bytes(header[1:], "big")
                assert 4 <= size <= 1024 * 1024, "Unexpected fixture response size"
                body = self.read(server, size - 4)
                self.before_reply(client)
                if header[:1] == b"D":
                    self.data_row(body)
                if self.hold_catalog.is_set() and header[:1] == b"T" and b"nspname\0" in body:
                    self.hold_catalog.clear()
                    self.catalog_seen.set()
                    if not self.release_catalog.wait(12):
                        return
                if header[:1] == b"C" and body == b"COMMIT\0" and self.drop.is_set():
                    self.drop.clear()
                    self.lost.set()
                    if self.commit_fault == "missing":
                        # Allow ReadyForQuery through without CommandComplete.
                        # The session looks idle, but the commit is unconfirmed.
                        continue
                    if self.commit_fault == "wrong":
                        body = b"ROLLBACK\0"
                        header = b"C" + (len(body) + 4).to_bytes(4, "big")
                    else:
                        return
                elif header[:1] == b"C" and body == b"ROLLBACK\0" and self.hold_rollback.is_set():
                    self.hold_rollback.clear()
                    self.rollback_seen.set()
                    if not self.release_rollback.wait(12):
                        return
                    if self.drop_rollback:
                        continue
                if header[:1] == b"C":
                    body = self.command_tag(body)
                    if body is None:
                        continue
                    header = b"C" + (len(body) + 4).to_bytes(4, "big")
                self.send_reply(client, header, body)
        except (OSError, EOFError):
            pass
        finally:
            self.finish(client)
            self.finish(server)
            sender.join(2)

    def accept(self, listener):
        while not self.stopped.is_set():
            try:
                client, _ = listener.accept()
            except socket.timeout:
                continue
            except OSError:
                break
            self.accepted += 1
            if self.refuse.is_set():
                self.refuse.clear()
                self.refused.set()
                self.finish(client)
                continue
            self.clients.append(client)
            if self.hold_next.is_set():
                self.hold_next.clear()
                self.held.set()
                continue
            threading.Thread(target=self.replies, args=(client,), daemon=True).start()

    @contextmanager
    def serve(self):
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(8)
            listener.settimeout(.3)
            loop = threading.Thread(target=self.accept, args=(listener,), daemon=True)
            loop.start()
            try:
                yield listener.getsockname()[1]
            finally:
                self.stopped.set()
                self.release_catalog.set()
                self.release_rollback.set()
                loop.join(2)
                for client in self.clients:
                    self.finish(client)
