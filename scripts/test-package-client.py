#!/usr/bin/env python3
"""Exercise rowboatctl over MCP stdio with a private profile store."""
from contextlib import contextmanager
import itertools
import json
import os
from pathlib import Path
import signal
import subprocess
import sys


def deadline(*_):
    raise TimeoutError("MCP stdio exchange timed out")


@contextmanager
def client(binary, env, version=None):
    """Keep one server alive. Finish each call before occupying its next database slot."""
    ids = itertools.count()
    with subprocess.Popen([binary, "mcp"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as p:
        def request(method, params):
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if not method.startswith("notifications/"):
                msg["id"] = next(ids)
            signal.alarm(15)
            p.stdin.write(json.dumps(msg).encode() + b"\n")
            p.stdin.flush()
            line = p.stdout.readline(1024 * 1024) if "id" in msg else None
            signal.alarm(0)
            if "id" not in msg:
                return
            assert line.endswith(b"\n") and len(line) < 1024 * 1024
            if env.get("ROWBOAT_PASSWORD"):
                assert env["ROWBOAT_PASSWORD"].encode() not in line
            reply = json.loads(line)
            assert reply["id"] == msg["id"] and reply["jsonrpc"] == "2.0" and "error" not in reply
            return reply["result"]

        def call(tool, connection_id, **parameters):
            args = dict(connection_id=connection_id, **parameters)
            result = request("tools/call", dict(name=tool, arguments=args))
            data = result["structuredContent"]
            text, = result["content"]
            assert text["type"] == "text" and json.loads(text["text"]) == data
            assert result["isError"] is (not data["ok"])
            return data

        previous = signal.signal(signal.SIGALRM, deadline)
        try:
            hello = request("initialize", dict(protocolVersion="2025-11-25", capabilities={},
                                               clientInfo=dict(name="rowboat-test", version="1")))
            assert hello["serverInfo"]["name"] == "rowboatctl"
            if version is not None:
                assert hello["serverInfo"]["version"] == version
            request("notifications/initialized", {})
            assert len({t["name"] for t in request("tools/list", {})["tools"]}) == 10
            yield call
            p.stdin.close()
            assert p.wait(timeout=6) == 0
            assert not p.stdout.read() and not p.stderr.read()
        finally:
            signal.alarm(0)
            signal.signal(signal.SIGALRM, previous)
            if p.poll() is None:
                p.kill()


if __name__ == "__main__":
    profile, = json.loads((Path(os.environ["ROWBOAT_DATA_DIR"]) / "state.json").read_text())["connections"]
    assert profile["name"] == "Fixture"
    with client(sys.argv[1], os.environ, sys.argv[2]) as call:
        write = call("query", profile["id"], sql="DELETE FROM portable")
        assert not write["ok"] and write["error"]["code"] == "database_error"
        read = call("query", profile["id"], sql="SELECT value FROM portable")
        assert read["ok"] and read["results"][0]["rows"] == [["portable-ok"]]
    print("Installed MCP: 10 tools, rejected write, verified saved SQLite query.")
