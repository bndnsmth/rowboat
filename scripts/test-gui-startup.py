#!/usr/bin/env python3
"""Launch the extracted workbench on a private test display and verify real SQLite execution."""
import json
import os
from pathlib import Path
import subprocess as sp
import sys
import time

root = Path(os.environ["ROWBOAT_DATA_DIR"])
state = root / "state.json"
saved = json.loads(state.read_bytes())
profile, = saved["connections"]
assert profile["name"] == "Fixture" and profile["engine"] == "Sqlite"
assert Path(profile["file"]["path"]).resolve() == (root.parent / "test.sqlite").resolve()
query = root / "startup.sql"
query.write_text("SELECT value FROM portable WHERE value = 'portable-ok';")
env = {k: v for k, v in os.environ.items() if v}
with sp.Popen([sys.argv[1], "--connection", profile["id"], "--query", query], env=env) as p:
    try:
        until = time.monotonic() + 30
        while time.monotonic() < until:
            if p.poll() is not None:
                raise RuntimeError(f"Desktop exited during startup: {p.returncode}")
            history = json.loads(state.read_bytes()).get("history", [])
            if len(history) > len(saved.get("history", [])):
                assert history[-1]["sql"].strip() == query.read_text()
                assert history[-1]["row_count"] == 1 and not history[-1].get("error")
                assert (root / "session.lock").exists()
                break
            time.sleep(.05)
        else:
            raise TimeoutError("No successful desktop query in History")
        try:
            p.wait(2)
        except sp.TimeoutExpired:
            print("Installed GUI connected to the isolated SQLite file and returned one row.")
        else:
            raise RuntimeError(f"Desktop exited before startup completed: {p.returncode}")
    finally:
        if p.poll() is None:
            p.terminate()
            try:
                p.wait(5)
            except sp.TimeoutExpired:
                p.kill()
