#!/usr/bin/env python3
"""Launch the installed desktop entry through GLib inside private Sway."""
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import sys
import tempfile

desktop = runpy.run_path(str(Path(__file__).with_name("desktop-tests.py")))
prefix = Path(sys.argv[1])
app_id = "dev.bndnsmth.rowboat"
entry = prefix / "share/applications" / f"{app_id}.desktop"
with tempfile.TemporaryDirectory(prefix="rb-app-") as d:
    root = Path(d)
    with desktop["session"](root) as env:
        env.update(HOME=str(root), XDG_CONFIG_HOME=str(root / "config"), XDG_DATA_HOME=str(prefix / "share"))
        env.pop("ROWBOAT_DATA_DIR")
        # Installing under the XDG prefix must not hide the fallback store.
        old = prefix / "share/keel"
        old.mkdir(mode=0o700)
        (old / "state.json").write_bytes((Path(os.environ["ROWBOAT_DATA_DIR"]) / "state.json").read_bytes())
        sp.run(["gio", "launch", entry], env=env, check=True, timeout=5)

        def window():
            def find(node):
                if node.get("app_id") == app_id:
                    return node
                for n in node.get("nodes", []) + node.get("floating_nodes", []):
                    if result := find(n):
                        return result
            return find(json.loads(sp.check_output(["swaymsg", "-rt", "get_tree"], env=env)))

        wait = desktop["wait"]
        first = wait(window, "Desktop entry did not open the installed window")
        assert os.path.samefile(f"/proc/{first['pid']}/exe", prefix / "bin/rowboat")
        assert (old / "session.lock").exists() and not (prefix / "share/rowboat").exists()
        sp.run(["swaymsg", f"[con_id={first['id']}]", "kill"], env=env, check=True, stdout=sp.DEVNULL)
        wait(lambda: not window(), "Installed GUI did not close")
        print("Desktop entry launched the installed executable and found the fallback profile store.")
