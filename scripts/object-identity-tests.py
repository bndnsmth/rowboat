"""Exercise exact identities and bounded MCP pages on a disposable PostgreSQL fixture."""
import json
import os
from pathlib import Path
import runpy
import subprocess as sp
import tempfile

here = Path(__file__).resolve().parent
ctl = Path(os.environ.get("ROWBOAT_TEST_CTL", here.parent / "bin/rowboatctl")).resolve()
postgres = runpy.run_path(str(here / "connection-tests.py"))["postgres"]
mcp = runpy.run_path(str(here / "test-package-client.py"))["client"]


def exercise(root, endpoint, password):
    env = dict(PATH=os.environ["PATH"], HOME=str(root), ROWBOAT_DATA_DIR=str(root),
               ROWBOAT_PASSWORD=password, DBUS_SESSION_BUS_ADDRESS=f"unix:path={root}/no-bus")
    url = f"postgres://postgres@{endpoint}/workbench?sslmode=disable"
    reader = url.replace("postgres@", "reader@")

    def setup(sql):
        path = root / "fixture.sql"
        path.write_text(sql)
        sp.run([ctl, "--url", url, "query", "--file", path], capture_output=True, env=env, check=True, timeout=40)

    name = "雪" * 21
    parent = "t" * 63
    setup(f"""
        CREATE ROLE reader LOGIN PASSWORD '{password}';
        CREATE SCHEMA hidden;
        CREATE VIEW hidden.secret AS SELECT 1;
        CREATE SCHEMA "{name}";
        GRANT USAGE ON SCHEMA "{name}" TO reader;
        CREATE VIEW "{name}".exact AS SELECT 1;
        CREATE VIEW public."{name}" AS SELECT 2;
        CREATE TABLE public."{parent}" (id integer);
        CREATE TABLE public.other (id integer);
        CREATE FUNCTION hidden.changed() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
        CREATE TRIGGER changed AFTER INSERT ON public."{parent}" FOR EACH ROW EXECUTE FUNCTION hidden.changed();
        CREATE TRIGGER changed AFTER INSERT ON public.other FOR EACH ROW EXECUTE FUNCTION hidden.changed();
        CREATE FUNCTION public.overloaded() RETURNS int LANGUAGE SQL AS 'SELECT 1';
        CREATE FUNCTION public.overloaded(n int) RETURNS int LANGUAGE SQL AS 'SELECT n';
        CREATE SCHEMA many;
        GRANT USAGE ON SCHEMA many TO reader;
        DO $$BEGIN FOR i IN 1..10000 LOOP
            EXECUTE format('CREATE FUNCTION many.f%s() RETURNS int LANGUAGE SQL AS %L',
                           lpad(i::text,5,'0'), 'SELECT 1');
        END LOOP; END$$;
    """)
    sp.run([ctl, "profiles", "add-url", "--stdin", "--name", "fixture"], input=reader.encode(),
           capture_output=True, env=env, check=True, timeout=10)
    key = json.loads((root / "state.json").read_text())["connections"][0]["id"]
    with mcp(ctl, env) as call:
        def objects(schema, kind, **args):
            tool = "object_definition" if "name" in args else "list_objects"
            return call(tool, key, schema=schema, kind=kind, **args)

        assert objects("hidden", "View")["total_visible"] == 0
        assert not objects("hidden", "View", name="secret")["ok"]
        assert objects(name, "View")["items"][0]["schema"] == name
        assert not objects(name + "x", "View")["ok"]
        assert not objects(name + "x", "View", name="exact")["ok"]
        assert objects("public", "View", name=name)["identity"]["name"] == name
        assert not objects("public", "View", name=name + "x")["ok"]
        assert [o["parent"] for o in objects("public", "Trigger")["items"]] == ["other", parent]
        assert objects("public", "Trigger", name="changed", parent=parent)["ok"]
        assert not objects("public", "Trigger", name="changed", parent=parent + "x")["ok"]
        for i, signature in enumerate(["", "n integer"]):
            page = objects("public", "Function", offset=i, limit=1)
            assert page["items"][0]["signature"] == signature and page["total_visible"] == 2
            assert objects("public", "Function", name="overloaded", signature=signature)["ok"]
        for offset in [0, 9999, 2**32 - 1]:
            page = objects("many", "Function", offset=offset, limit=1)
            assert page["total_visible"] == 10000 and page["offset"] == offset
            assert page["next_offset"] == (1 if offset == 0 else None)
            assert page["truncated"] == (offset == 0)
            assert [o["name"] for o in page["items"]] == ([f"f{offset+1:05d}"] if offset < 10000 else [])
        setup("CREATE FUNCTION many.z() RETURNS int LANGUAGE SQL AS 'SELECT 1'")
        assert not objects("many", "Function", limit=1)["ok"]

    def resolve(schema, name, *args):
        return sp.run([ctl, "--url", reader, "object-definition", "function", name, "--schema", schema, *args],
                      capture_output=True, env=env, timeout=10)

    assert resolve("public", "overloaded").returncode != 0
    assert resolve("public", "overloaded", "--signature", "n integer").returncode == 0
    assert json.loads(resolve("many", "z").stdout)["identity"]["name"] == "z"
    views = sp.run([ctl, "--url", reader, "objects", "view"], capture_output=True, env=env, check=True, timeout=10)
    assert "hidden" not in {v["schema"] for v in json.loads(views.stdout)}


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder, postgres(multiline=False, ctl=ctl) as server:
        exercise(Path(folder), *server)
    print("PostgreSQL object identity and paging checks passed")
