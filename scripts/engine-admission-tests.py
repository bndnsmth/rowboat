#!/usr/bin/env python3
"""Check live selectors, comparison admission and exact write targets on private fixtures."""
import json
import os
from pathlib import Path
import runpy
import select
import socket
import subprocess as sp
import tempfile

HERE = Path(__file__).resolve().parent
CTL = Path(os.environ.get("ROWBOAT_TEST_CTL", HERE.parent / "bin/rowboatctl")).resolve()
postgres = runpy.run_path(str(HERE / "connection-tests.py"))["postgres"]
mcp = runpy.run_path(str(HERE / "test-package-client.py"))["client"]
NAMES = ("x" * 63, "雪" * 21)


def run(env, *args, expected=0, data=None):
    p = sp.run([CTL, *args], env=env, input=data, capture_output=True, timeout=8)
    if "ROWBOAT_PASSWORD" in env:
        assert env["ROWBOAT_PASSWORD"].encode() not in p.stdout + p.stderr
    assert p.returncode == expected, (args, p.returncode, p.stderr[:150])
    return p


def preflight(root, env):
    """No real helper can be invoked, and even the local test endpoint must remain untouched."""
    assert os.uname().sysname == "Linux", "This fixture uses a private Secret Service helper"
    stubs = root / "stubs"
    stubs.mkdir()
    for helper in ("secret-tool", "ssh"):
        path = stubs / helper
        path.write_text('#!/bin/sh\nprintf "%s\\n" "$0" >> "$HOME/helper-called"\nexit 1\n')
        path.chmod(0o700)
    env = dict(env, PATH=str(stubs))
    with socket.socket() as endpoint:
        endpoint.bind(("127.0.0.1", 0))
        endpoint.listen()
        url = f"postgres://fixture@127.0.0.1:{endpoint.getsockname()[1]}/workbench?sslmode=disable"
        file = root / "absent.sqlite"
        run(env, "profiles", "add-file", file, "--name", "offline")
        for name in ("network", "tunnel"):
            run(env, "profiles", "add-url", "--name", name, "--stdin", data=url.encode())
        state = root / "state.json"
        saved = json.loads(state.read_text())
        by_name = {p["name"]: p for p in saved["connections"]}
        by_name["tunnel"]["ssh"] = dict(host="127.0.0.1", username="fixture", port=22)
        state.write_text(json.dumps(saved))
        before = state.read_bytes()
        assert len(json.loads(run(env, "connections").stdout)) == 3
        for name in ("offline", "network", "tunnel"):
            target = ["--connection", name, "explain"]
            p = run(env, *target, "SELECT 1; SELECT 2", expected=1)
            assert b"Expected only one SQL statement" in p.stderr and not p.stdout, p.stderr
            p = run(env, *target, "SELECT * FROM items FOR UPDATE", "--analyze", expected=1)
            reason = b"ANALYZE unavailable" if name == "offline" else b"Query does not allow"
            assert reason in p.stderr and not p.stdout, p.stderr
            assert p.stderr.startswith(b"EXPLAIN ANALYZE executes the query once;") == (name != "offline")
            with mcp(CTL, env) as call:
                key = by_name[name]["id"]
                for tool in ("query", "explain"):
                    for sql, reason in (("SELECT 1; SELECT 2", "Expected only one SQL statement"),
                                        ("DELETE FROM items", "Expected a SELECT, WITH, TABLE or VALUES query")):
                        result = call(tool, key, sql=sql)
                        assert result == dict(ok=False, connection_id=key,
                                              error=dict(code="database_error", message=reason)), result
        compare = ["compare-live", "--source-schema", "public", "--destination-schema", "public"]
        for name in ("network", "tunnel"):
            for src, dst in (("offline", name), (name, "offline")):
                p = run(env, "--connection", dst, *compare, "--source-connection", src, expected=1)
                assert b"compatible connections" in p.stderr or b"unavailable for SQLite" in p.stderr, p.stderr
            target = ["--connection", name]
            for full in NAMES:
                long = full + "!"
                assert len(long.encode()) == 64
                for args in [
                    ["structure", long], ["relationships", "items", "--schema", long],
                    ["browse", long], ["constraints", long], ["export", long],
                    ["export-stream", long, "--output", root / "output"],
                    ["import", long, file, "--format", "csv", "--apply"],
                    ["import-stream", long, file, "--format", "csv", "--apply"],
                    ["complete-sql", "SELECT ", "--schema", long],
                    ["object-definition", "sequence", long], ["grants", long],
                    ["account-info", long], ["access", "fixture", "--table", "items", "--column", long],
                    ["schema-snapshot", "--schema", long],
                    [*compare, "--source-connection", "tunnel", "--object-kind", "function", "--object-name", long],
                ]:
                    p = run(env, *target, *args, expected=1)
                    assert b"63 UTF-8 bytes" in p.stderr and not p.stdout, (args, p.stderr)
                with mcp(CTL, env) as call:
                    for tool, selectors in [
                        ("list_tables", dict(schema=long)),
                        ("table_structure", dict(schema="public", table=long)),
                        ("relationships", dict(schema=long, table="items")),
                        ("list_objects", dict(schema=long, kind="View")),
                        ("object_definition", dict(schema="public", kind="Function", name=long)),
                    ]:
                        result = call(tool, by_name[name]["id"], **selectors)
                        assert not result["ok"] and result["error"]["code"] == "database_error", result
        assert not select.select([endpoint], [], [], 0)[0], "A preflight made a network connection"
        assert not (root / "helper-called").exists(), "A preflight ran the credential or SSH helper"
        assert state.read_bytes() == before and not file.exists() and not (root / "output").exists()
    print("CLI and MCP: invalid SQL, incompatible endpoints and long names rejected before helpers or connections")


def live(root, env, endpoint, password):
    env = dict(env, ROWBOAT_PASSWORD=password, ROWBOAT_SOURCE_PASSWORD=password)
    url = f"postgres://postgres@{endpoint}/workbench?sslmode=disable"
    target = ["--url", url]
    run(env, "profiles", "add-url", "--name", "live", "--stdin", data=url.encode())
    saved = json.loads((root / "state.json").read_text())
    key, = [p["id"] for p in saved["connections"] if p["name"] == "live"]
    csv = root / "rows.csv"
    output = root / "out.csv"

    def sql(text):
        return run(env, *target, "query", "--sql", text, "--format", "json").stdout

    with mcp(CTL, env) as call:
        for full in NAMES:
            table = f'"{full}"."{full}"'
            sql(f'CREATE SCHEMA "{full}"; CREATE TABLE {table}(id integer PRIMARY KEY);'
                f'CREATE TABLE "{full}".child (parent integer REFERENCES {table}(id));')
            for i, command in enumerate(("import", "import-stream"), 1):
                csv.write_text(f"id\n{i}\n")
                run(env, *target, command, full, csv, "--schema", full, "--format", "csv", "--apply")
                # Preview never grants execution rights, even when an identifier
                # would be shortened by PostgreSQL.
                csv.write_text("id\n99\n")
                assert run(env, *target, command, full + "x", csv, "--schema", full, "--format", "csv").stdout
                for schema, name in ((full + "x", full), (full, full + "x")):
                    run(env, *target, command, name, csv, "--schema", schema, "--format", "csv", "--apply", expected=1)
            assert json.loads(sql(f"SELECT id FROM {table} ORDER BY id")) == [{"id": "1"}, {"id": "2"}]
            for command in ("structure", "relationships", "constraints", "browse", "export", "export-stream"):
                extra = ["--format", "csv", "--output", output] if command.startswith("export") else []
                result = run(env, *target, command, full, "--schema", full, *extra)
                if extra:
                    assert sorted(output.read_text().splitlines()) == ["1", "2", "id"]
                    output.unlink()
                else:
                    assert result.stdout
                for schema, name in ((full + "x", full), (full, full + "x")):
                    run(env, *target, command, name, "--schema", schema, *extra, expected=1)
                    assert not output.exists()
            assert call("list_tables", key, schema=full)["total_visible"] == 2
            for tool in ("table_structure", "relationships"):
                result = call(tool, key, schema=full, table=full)
                assert result["ok"] and result["table"] == {"schema": full, "name": full}
                if tool == "relationships":
                    assert result["relationships"][0]["referenced"] == result["table"]
                for schema, name in ((full + "x", full), (full, full + "x")):
                    assert not call(tool, key, schema=schema, table=name)["ok"]
    print("PostgreSQL: exact 63-byte ASCII and Unicode tables, transfers, relationships and MCP; no aliased writes")

    sql("CREATE SCHEMA src; CREATE SCHEMA dst;"
        "CREATE PROCEDURE src.example() LANGUAGE SQL AS 'SELECT 1';"
        "CREATE PROCEDURE dst.example() LANGUAGE SQL AS 'SELECT 2';"
        "COMMENT ON PROCEDURE src.example() IS 'before';")
    comparison = [*target, "compare-live", "--source-url", url, "--source-schema", "src",
                  "--destination-schema", "dst", "--object-kind", "procedure", "--object-name", "example"]
    review = json.loads(run(env, *comparison).stdout)
    assert review["differences"] == ["routine comment"]
    assert len(review["edit"]["plan"]["statements"]) == 1
    scope = ["--definition-scope", "routine-body"]
    evidence = json.loads(run(env, *comparison, *scope, expected=1).stdout)
    for side, schema in (("source", "src"), ("destination", "dst")):
        assert evidence[side]["object"]["identity"]["schema"] == schema and evidence[side]["blockers"]
    assert evidence["blockers"] and not evidence["plan"]["statements"] and evidence["edit"] is None
    assert not run(env, *comparison, *scope, "--format", "sql", expected=1).stdout
    assert json.loads(sql("SELECT obj_description('dst.example()'::regprocedure, 'pg_proc') AS comment")) == [{"comment": None}]
    print("PostgreSQL: procedure attributes reviewed, body evidence preserved, blocked SQL withheld")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="rowboat-admit-") as home:
        settings = dict(PATH=os.environ["PATH"], HOME=home, ROWBOAT_DATA_DIR=home,
                        DBUS_SESSION_BUS_ADDRESS=f"unix:path={home}/no-bus", LANG="C.UTF-8")
        preflight(Path(home), settings)
        with postgres(multiline=False, ctl=CTL) as fixture:
            live(Path(home), settings, *fixture)
