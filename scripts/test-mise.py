#!/usr/bin/env python3
"""Exercise mise's GitHub backend with a disposable loopback release and home."""
import argparse
from contextlib import contextmanager
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
from threading import Thread
from urllib.parse import urlsplit


TARGETS = [f"{cpu}-{os_name}" for cpu in ("aarch64", "x86_64")
           for os_name in ("unknown-linux-gnu", "apple-darwin")]


@contextmanager
def release(archive, version):
    data = archive.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    checksum = archive.with_suffix(".gz.sha256").read_bytes()
    assert checksum == f"{digest}  {archive.name}\n".encode(), "Archive checksum mismatch"
    routes = {}
    fetched = set()

    class Fixture(BaseHTTPRequestHandler):
        def serve(self, body):
            path = urlsplit(self.path).path
            if path not in routes:
                self.send_error(404)
                return
            content, mime = routes[path]
            self.send_response(200)
            self.send_header("Content-Type", mime)
            self.send_header("Content-Length", str(len(content)))
            self.end_headers()
            if body:
                fetched.add(path)
                self.wfile.write(content)

        def do_GET(self):
            self.serve(True)

        def do_HEAD(self):
            self.serve(False)

        def log_message(self, *_):
            pass

    with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server:
        base = f"http://127.0.0.1:{server.server_port}"
        assets = []
        # Every platform is advertised. Only the archive under test is served.
        for target in [*TARGETS, "source"]:
            name = f"rowboat-{version}-{target}.tar.gz"
            for file, payload, mime in [(name, data, "application/gzip"),
                                        (name + ".sha256", checksum, "text/plain")]:
                idx = len(assets) + 1
                asset = dict(id=idx, name=file, size=len(payload), content_type=mime,
                             url=f"{base}/assets/{idx}", browser_download_url=f"{base}/{file}")
                if name == archive.name:
                    routes[f"/assets/{idx}"] = routes["/" + file] = (payload, mime)
                    if file == name:
                        asset["digest"] = "sha256:" + digest
                        download = {f"/assets/{idx}", "/" + name}
                assets.append(asset)
        tag = "v" + version
        item = dict(id=1, tag_name=tag, assets=assets, draft=False, prerelease=False,
                    created_at="2026-01-01T00:00:00Z", published_at="2026-01-01T00:00:00Z")
        api = "/repos/rowboat-fixture/rowboat/releases"
        for suffix in ("", "/latest", "/tags/" + tag, "/tags/" + version):
            routes[api + suffix] = (json.dumps(item if suffix else [item]).encode(), "application/json")
        worker = Thread(target=server.serve_forever)
        worker.start()
        try:
            yield base
            assert download.intersection(fetched), "mise did not fetch the expected asset"
        finally:
            server.shutdown()
            worker.join()


def check(archive, root):
    match = re.fullmatch(r"rowboat-([\w.+-]+)-(" + "|".join(TARGETS) + r")\.tar\.gz", archive.name)
    if not match:
        raise ValueError("Expected a Rowboat release archive with a supported target triple")
    version = match[1]
    env = dict(PATH=os.environ["PATH"], HOME=root, MISE_DATA_DIR=root / "mise-data",
               MISE_STATE_DIR=root / "mise-state", MISE_CACHE_DIR=root / "mise-cache",
               MISE_CONFIG_FILE=root / "mise.toml", MISE_GLOBAL_CONFIG_FILE=root / "global.toml",
               MISE_TRUSTED_CONFIG_PATHS=root, MISE_USE_VERSIONS_HOST="0", MISE_YES="1",
               ROWBOAT_DATA_DIR=root / "profiles", NO_COLOR="1")

    def mise(*args):
        return sp.check_output(["mise", *args], env=env, cwd=root, text=True, timeout=45).strip()

    with release(archive, version) as url:
        (root / "global.toml").touch()
        (root / "mise.toml").write_text(f'[tools."github:rowboat-fixture/rowboat"]\n'
                                       f'version = "{version}"\napi_url = "{url}"\n')
        mise("install")
        for binary, label in (("rowboat", "Rowboat"), ("rowboatctl", "rowboatctl")):
            # Only the installed commands can satisfy this test.
            exe = Path(mise("which", binary)).resolve(strict=True)
            assert exe.is_relative_to((root / "mise-data").resolve()), exe
            assert mise("exec", "--", binary, "--version") == f"{label} {version}"
        response = json.loads(mise("exec", "--", "rowboatctl", "--database-file", root / "test.sqlite",
                                   "--create", "query", "--sql", "SELECT 42 AS portable", "--format", "json-envelope"))
        assert response["ok"] and response["results"][0]["rows"] == [["42"]]
    print(f"mise selected {archive.name}, installed both commands and ran the SQLite query.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    options = parser.parse_args()
    if not __debug__:
        parser.error("Enable Python assertions")
    with tempfile.TemporaryDirectory(prefix="rowboat-mise-") as folder:
        check(options.archive.resolve(), Path(folder))
