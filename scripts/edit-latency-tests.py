#!/usr/bin/env python3
"""Count PostgreSQL round trips and exercise cancellation on a real workbench."""
from contextlib import contextmanager
from dataclasses import asdict, dataclass, field
import json
from pathlib import Path
import re
import runpy
import subprocess as sp
import threading
import time

stream = runpy.run_path(str(Path(__file__).with_name("stream-tests.py")))
tx, grid, wait = stream["tx"], stream["grid"], stream["wait"]
desktop = stream["desktop"]
RTT_MS = 60
TABLE = '"public"."records"'
SELECT = f"SELECT id,payload FROM {TABLE} ORDER BY id LIMIT 10"


@dataclass
class Probe:
    exchanges: int = 0
    delayed: int = 0
    simple: int = 0
    parse: int = 0
    execute: int = 0
    user_sql: int = 0
    user_executions: int = 0
    context: int = 0
    catalog: int = 0
    columns: int = 0
    phases: dict = field(default_factory=dict)


class Delay(tx["ReplyFault"]):
    """One delay per simple Query or extended Sync/Flush on the local fixture.

    Authentication, cancel packets and values pass through without logging.
    Record classified counts only. A prepared statement is counted again at
    Execute so repeating a prepared query cannot escape the one-execution test.
    """

    def __init__(self, endpoint):
        super().__init__(endpoint)
        self.probe = None
        self.pending = {}
        self.mutex = threading.Lock()
        self.error = None
        self.cancelled = threading.Event()
        self.hold_columns = False
        self.column_client = None
        self.column_reply = threading.Event()
        self.release_column = threading.Event()

    @contextmanager
    def measure(self, delay=False, verification=True):
        with self.mutex:
            assert self.probe is None and not self.pending
            self.probe = probe = Probe()
            self.delay = delay
        try:
            yield probe
        finally:
            with self.mutex:
                self.probe = None
        if self.error:
            raise self.error
        assert not self.pending, probe
        assert bool(probe.context) == verification, probe
        assert probe.delayed == (probe.exchanges + probe.context if delay else 0), probe

    def observe(self, client, frames, prepared):
        with self.mutex:
            p = self.probe
            if p is None:
                return
            for tag, kind in frames:
                if kind == "context" and p.context == 0:
                    p.context = 1
                    break
            else:
                if p.context:
                    p.context += 1
                else:
                    p.exchanges += 1
            for tag, kind in frames:
                if tag == b"Q":
                    p.simple += 1
                if tag == b"P":
                    p.parse += 1
                if tag == b"E":
                    p.execute += 1
                if kind == "user":
                    p.user_sql += 1
                    p.user_executions += tag == b"Q"
                if kind == "catalog":
                    p.catalog += 1
                if kind == "columns":
                    p.columns += 1
                    if self.hold_columns:
                        self.hold_columns = False
                        self.column_client = client
                if tag == b"E" and prepared == "user":
                    p.user_executions += 1
            if self.delay:
                assert client not in self.pending, "Unexpected pipelined exchange"
                self.pending[client] = p

    def before_reply(self, client):
        with self.mutex:
            p = self.pending.pop(client, None)
            hold = self.column_client is client
            if hold:
                self.column_client = None
        if hold:
            self.column_reply.set()
            if not self.release_column.wait(8):
                self.error = AssertionError("Autocomplete never released")
        if p:
            time.sleep(RTT_MS / 1000)
            p.delayed += 1

    @staticmethod
    def classify(tag, body):
        if tag not in (b"P", b"Q"):
            return None
        sql = body.split(b"\0", 2)[int(tag == b"P")].strip().lower()
        if sql.startswith((b'savepoint "rowboat_context"', b"select pg_catalog.current_database(),pg_catalog.current_schema()",
                           b"with visible_names as (")):
            return "context"
        if sql.startswith((b"select pg_catalog.unnest(pg_catalog.current_schemas(true))",
                           b"select n.nspname, c.relname from pg_catalog.pg_class")):
            return "catalog"
        if sql.startswith(b"select attname from pg_catalog.pg_attribute where attrelid="):
            return "columns"
        if b"records" in sql and not sql.startswith(b"lock table "):
            return "user"
        return "internal"

    def requests(self, client, server):
        try:
            size = self.read(client, 4)
            length = int.from_bytes(size, "big")
            assert 8 <= length <= 65536
            startup = self.read(client, length-4)
            if int.from_bytes(startup[:4], "big") == 80877102:
                self.cancelled.set()
            server.sendall(size + startup)
            batch, frames, prepared = bytearray(), [], None
            while True:
                header = self.read(client, 5)
                length = int.from_bytes(header[1:], "big")
                assert 4 <= length <= 1024 * 1024
                body = self.read(client, length-4)
                tag = bytes(header[:1])
                if tag not in (b"Q", b"P", b"B", b"D", b"E", b"C", b"H", b"S"):
                    assert not batch
                    server.sendall(header + body)
                    continue
                kind = self.classify(tag, body)
                if tag == b"P":
                    assert body[0] == 0, "Expected unnamed extended query"
                    prepared = kind
                batch += header + body
                frames.append((tag, kind))
                if tag in (b"Q", b"S", b"H"):
                    self.observe(client, frames, prepared)
                    server.sendall(batch)
                    batch.clear()
                    frames.clear()
        except (OSError, EOFError):
            pass
        except Exception as exc:
            self.error = exc
        finally:
            self.finish(server)


class Driver(stream["Driver"]):
    endpoint = ()

    def sql(self, text):
        # Keep all observations and setup off the measured connection.
        return tx["Driver"].sql(self, text)

    def timings(self, number, editing, hot):
        self.editor(SELECT)
        with self.fault.measure(delay=True) as probe:
            if editing:
                self.command("run for editing")
            else:
                self.key("Return", "ctrl", "shift")
            entry = self.entry(number)
            assert entry["row_count"] == 10 and not entry.get("error"), entry
            if editing:
                self.find("Editable snapshot")
            self.find("Query timing").press()
            note = self.details("editing-rtt" if editing and hot else None)
        assert probe.user_sql == probe.user_executions == 1, probe
        assert probe.context == 1, probe
        if editing:
            assert 1 < probe.exchanges <= (11 if hot else 13), probe
        else:
            assert probe.exchanges == 1, probe
        for label in ("queue", "source proof", "execution / streaming", "cleanup", "core total",
                      "namespace verification", "to first result schema", "to first row batch"):
            probe.phases[label] = int(re.search(r"(\d+) ms " + re.escape(label), note)[1])
        phases = probe.phases
        elapsed = sum(phases[k] for k in ("queue", "source proof", "execution / streaming", "cleanup"))
        assert phases["core total"] >= probe.exchanges * RTT_MS, probe
        assert phases["namespace verification"] >= probe.context * RTT_MS, probe
        assert 0 <= phases["core total"] - elapsed <= 5, probe
        assert phases["execution / streaming"] >= RTT_MS, probe
        assert (phases["source proof"] >= RTT_MS) == editing, probe
        assert (phases["cleanup"] >= RTT_MS) == editing, probe
        assert phases["to first row batch"] >= phases["to first result schema"] >= RTT_MS, probe
        label = ("editing" if editing else "ordinary") + (" hot" if hot else " cold")
        print(f"{label} at {RTT_MS} ms RTT: {probe.exchanges} core + {probe.context} verification, "
              f"{phases['core total']} ms core, {phases['to first result schema']} ms to schema", flush=True)
        return label, asdict(probe)

    def rejected(self, text, number):
        self.editor(text)
        self.key("a", "ctrl")
        with self.fault.measure() as probe:
            self.command("run for editing")
            self.find("SQL not submitted")
            self.history(number)
        assert probe.user_sql == probe.user_executions == 0, probe
        assert not any("Editable snapshot" in n.name for n in self.tree())

    def empty_projection(self, number):
        self.editor(f"SELECT id,payload AS label FROM {TABLE} WHERE id=0")
        with self.fault.measure() as probe:
            self.command("run for editing")
            entry = self.entry(number)
            assert entry["row_count"] == 0 and not entry.get("error"), entry
            self.find("Editable snapshot")
            self.find("No rows returned")
            self.find("Query timing").press()
            note = self.details("editing-empty")
            assert f"Update target: {TABLE}" in note and "editing snapshot limit" in note, note
            assert "to first result schema" in note and "to first row batch" not in note, note
        assert probe.user_sql == probe.user_executions == probe.context == 1, probe

    def owner(self):
        return self.sql("SELECT pid FROM pg_stat_activity WHERE pid<>pg_backend_pid() "
                        "AND datname=current_database() AND backend_type='client backend' "
                        "AND state='idle' AND xact_start IS NULL")

    def blocked_proof(self, number, owner):
        url = f"postgres://postgres@{self.endpoint[0]}/workbench?sslmode=disable"
        sql = f"BEGIN; LOCK TABLE {TABLE} IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(30); ROLLBACK"
        hold = sp.Popen([desktop["CTL"], "--url", url, "query", "--sql", sql],
                        env=self.env, stdin=sp.DEVNULL, stdout=sp.DEVNULL, stderr=sp.DEVNULL)
        try:
            wait(lambda: self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event='PgSleep' "
                                  "AND datname=current_database()"), "Missing relation lock")
            self.editor(SELECT)
            with self.fault.measure() as probe:
                self.command("run for editing")
                wait(lambda: self.sql("SELECT pid FROM pg_stat_activity WHERE wait_event_type='Lock' "
                                      "AND datname=current_database() AND query LIKE 'LOCK TABLE %'") == owner,
                     "Editing proof did not block under the owner lock")
                assert probe.user_sql == 0
                self.find("Stop").press()
                wait(self.fault.cancelled.is_set, "No libpq cancellation request")
                self.find("SQL not submitted")
                self.history(number)
            assert probe.user_sql == probe.user_executions == 0, probe
        finally:
            desktop["stop"](hold)
        wait(lambda: self.owner() == owner, "Cancelled capture leaked a transaction or changed session")

    def blocked_cleanup(self, number, owner):
        self.editor(SELECT)
        self.fault.hold_rollback.set()
        with self.fault.measure() as probe:
            self.command("run for editing")
            wait(self.fault.rollback_seen.is_set, "No editing rollback to hold")
            try:
                self.find("Stop").press()
                self.find("Cancelling")
                assert not any("Editable snapshot" in n.name for n in self.tree())
            finally:
                self.fault.release_rollback.set()
            entry = self.entry(number)
            assert entry["sql"] == SELECT and entry["row_count"] == 0 and "cancel" in entry["error"].lower(), entry
            self.find("Previous result kept · read-only")
            assert not any("Editable snapshot" in n.name for n in self.tree())
        assert probe.user_sql == probe.user_executions == 1, probe
        assert self.owner() == owner, "Cleanup did not leave the original backend idle"
        assert not self.run_all("SELECT 42", number+1).get("error")
        assert self.first_cell() == "42"

    def completion_queue(self, number, owner):
        # A quiet draft can warm the shared catalog for hover. A foreground
        # run without relations starts this measurement with a cold cache.
        assert not self.run_all("SELECT 1", number).get("error")
        number += 1
        for action, expected in [("automatic", 2), ("manual", 0), ("refresh", 2)]:
            with self.fault.measure(verification=False) as probe:
                if action == "automatic":
                    self.editor("SELECT * FROM completion_")
                    self.text("f")
                elif action == "manual":
                    self.key("space", "ctrl")
                else:
                    self.command("refresh sql suggestions")
                self.find("SQL suggestions")
                self.find("public.completion_first")
                self.key("Escape")
                assert not any(n.name == "SQL suggestions" for n in self.tree())
            assert probe.exchanges == probe.catalog == expected and probe.columns == 0, (action, probe)

        self.editor("SELECT * FROM completion_first c, completion_second d, completion_third e WHERE c.")
        self.fault.cancelled.clear()
        self.fault.hold_columns = True
        query = "SELECT 901 AS records_queue_marker"
        with self.fault.measure() as probe:
            self.key("space", "ctrl")
            wait(self.fault.column_reply.is_set, "No column read")
            try:
                self.editor(query)
                self.key("Return", "ctrl")
                self.find("Stop")
                time.sleep(.32)  # Force an observable queue wait on this session.
                assert probe.exchanges == probe.columns == 1 and probe.user_sql == 0, probe
            finally:
                self.fault.release_column.set()
            entry = self.entry(number)
            assert entry["sql"] == query and not entry.get("error")
            self.find("Query timing").press()
            note = self.details("queued-completion")
        queued = int(re.search(r"(\d+) ms queue", note)[1])
        assert queued >= 250 and probe.exchanges == 2 and probe.columns == 1, (queued, probe)
        assert probe.user_executions == probe.user_sql == probe.context == 1, probe
        assert not self.fault.cancelled.is_set() and self.owner() == owner
        assert not any(n.name == "SQL suggestions" for n in self.tree())
        assert self.first_cell() == "901"

        # Unqualified names must follow this session's new search path,
        # independent of the Explorer namespace and prior completion cache.
        for offset, (schema, name) in enumerate([("public", "old_label"), ("alternate", "fresh_label")]):
            if offset:
                assert not self.run_all("SET search_path TO alternate, public", number+1).get("error")
            self.editor("SELECT * FROM completion_first c WHERE c.")
            with self.fault.measure(verification=False) as probe:
                self.key("space", "ctrl")
                self.find(f'{name} · "{schema}"."completion_first"', stream["Atspi"].Role.PUSH_BUTTON)
                self.key("Tab")
            assert probe.catalog == 2 and probe.columns == 1, (schema, probe)
            assert self.find("SQL editor", stream["Atspi"].Role.ENTRY).text().endswith(f'c."{name}"')
        self.history(number+1)
        assert self.owner() == owner
        print(f"Autocomplete: 2 cold, 0 warm, 2 explicit refresh reads; Run waited {queued} ms "
              "for one column read, executed once, then followed the changed PostgreSQL search path.")

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql(f"CREATE TABLE {TABLE}(id int PRIMARY KEY, payload varchar(40)); "
                 f"INSERT INTO {TABLE} SELECT i,'value' FROM generate_series(1,10) i; "
                 "CREATE TABLE completion_first(old_label text); CREATE TABLE completion_second(id int); "
                 "CREATE TABLE completion_third(id int); CREATE SCHEMA alternate; "
                 "CREATE TABLE alternate.completion_first(fresh_label text)")
        self.fault = Delay(self.endpoint[0])
        with self.fault.serve() as port:
            state = self.data("state")
            state["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(state))
            with self.window():
                self.find("records")
                owner = self.owner()
                assert len(owner) == 1
                measurements = dict(self.timings(1 + int(editing)*2 + int(hot), editing, hot)
                                    for editing in (False, True) for hot in (False, True))
                (desktop["OUT"] / "latency.json").write_text(json.dumps(
                    {"rtt_ms": RTT_MS, "measurements": measurements}, indent=2) + "\n")
                for text in [f"UPDATE {TABLE} SET payload='wrong'", f"SELECT * FROM {TABLE}; DELETE FROM {TABLE}",
                             f"SELECT id+1,payload FROM {TABLE}", f"SELECT payload FROM {TABLE}",
                             f"WITH x AS (SELECT * FROM {TABLE}) SELECT * FROM x"]:
                    self.rejected(text, 4)
                assert self.sql(f"SELECT count(*) FROM {TABLE} WHERE payload='value'") == [["10"]]
                self.blocked_proof(4, owner)
                self.blocked_cleanup(5, owner)
                assert not self.run_all("CREATE TEMP TABLE records(id int PRIMARY KEY, payload text)", 7).get("error")
                self.rejected("SELECT * FROM records", 7)
                assert not self.run_all("SET standard_conforming_strings = off", 8).get("error")
                self.rejected(SELECT, 8)
                assert not self.run_all("SET standard_conforming_strings = on", 9).get("error")
                self.empty_projection(10)
                assert self.owner() == owner
                self.completion_queue(11, owner)
        print("Exactly one accepted SELECT, zero rejected submissions, proof/cleanup cancellation and backend reuse passed.")


if __name__ == "__main__":
    with grid["edit"]["fixtures"]["postgres"](multiline=False) as endpoint:
        Driver.endpoint = endpoint
        grid["run"](Driver)
