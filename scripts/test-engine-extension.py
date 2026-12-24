#!/usr/bin/env python3
"""After make deps, run this offline extension probe (optionally with --full)."""
import argparse
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]

# Small edits to the registration points only. Fail closed if their shape changes.
EDITS = [
    ('enum Engine {', '''enum Engine {
    @cli.Value(name: "trialfile") TrialFile
    @cli.Value(name: "trialnet") TrialNet
    @cli.Value(name: "trialroles") TrialRoles'''),
    ('enum ProfileEngine {', 'enum ProfileEngine { TrialFile, TrialNet, TrialRoles,'),
    ('match e { .Postgres => "Postgres",', '''match e {
        .TrialFile => "TrialFile", .TrialNet => "TrialNet", .TrialRoles => "TrialRoles",
        .Postgres => "Postgres",'''),
    ('[Engine; 2] { [FILE_ENGINE, URL_ENGINE]',
     '[Engine; 5] { [.TrialFile, .TrialNet, .TrialRoles, FILE_ENGINE, URL_ENGINE]'),
    ('.Sqlite => .SQLite', '''.TrialFile => .TrialFile
        .TrialNet => .TrialNet
        .TrialRoles => .TrialRoles
        .Sqlite => .SQLite'''),
    ('.SQLite => EngineInfo {', '''.TrialFile => EngineInfo { key: "tf",label: "Trial File",schema: "main" }
        .TrialNet => EngineInfo { key: "tn",label: "Trial Net",schema: "public" }
        .TrialRoles => EngineInfo { key: "tr",label: "Trial Roles",schema: "public" }
        .SQLite => EngineInfo {'''),
    ('.SQLite => EngineDescriptor {', '''.TrialFile => EngineDescriptor { profile: .TrialFile, ..Engine.SQLite.descriptor() }
        .TrialNet => EngineDescriptor {
            profile: .TrialNet, transport: ConnectionFeatures {}, selection: .Fixed,
            analyze: false, origin: .None, tools: ServerTools {}, ..Engine.PostgreSQL.descriptor()
        }
        .TrialRoles => EngineDescriptor {
            profile: .TrialRoles, analyze: false, selection: .Fixed,
            connection: .Network(NetworkDefaults { port: 6543,database: "work",username: "reader",tls_mode: "disable" }),
            transport: ConnectionFeatures { credentials: true,
                url: .Some(UrlRegistration { parser: .PgUrl,scheme: "trialroles" }) },
            tools: ServerTools { roles: .Some(.PgCatalog(RoleFeatures { directory: true })) },
            changes: SchemaFeatures {}, ..Engine.PostgreSQL.descriptor()
        }
        .SQLite => EngineDescriptor {'''),
]

PROBE = '''

test "private engine extension preserves provider reuse and independent admission" {
    provide { std.sys.Host } {
        let local = Engine.TrialFile.bind_file("fixture","trial.db",.Existing)?
        assert local.kind()? == .TrialFile && local.kind()?.dialect() is .Sqlite
        let remote = parse_url("trialroles://reader@host/work")?.profile
        assert remote.kind()? == .TrialRoles && remote.port == 6543 && remote.ssl_mode == "disable"
        assert remote.url()?.starts_with("trialroles://")
        assert (try Engine.PostgreSQL.parse_connection_url(remote.url()?)).is_err()
        assert Engine.TrialRoles.descriptor().has_role(.Directory)
        assert !Engine.TrialRoles.descriptor().has_role(.Grant)
        assert !Engine.TrialRoles.supports(.AlterColumn) && Engine.TrialRoles.supports(.SchemaReview)
        let plain = Engine.TrialNet
        assert plain.dialect() is .Postgres && plain.descriptor().plans_schema(.CreateTable)
        assert !plain.supports(.SchemaReview) && !plain.supports(.ConnectionUrl) && !plain.supports(.Roles)
        for e in [plain,Engine.TrialRoles] {
            assert !e.supports(.Tls) && !e.supports(.Ssh) && !e.supports(.SwitchDatabase)
            assert (try QueryGuard.Plan(.Analyze).check("SELECT 1",e)) is .Err(.Unsupported(_))
        }
    }
}
'''

FOCUSED = (
    'private engine extension', 'the executable registry', 'registry lookup,', 'object discovery covers',
    'all comparisons require', 'dialect ', 'identifier comparison', 'browse projections', 'default inserts',
    'schema admission', 'schema menu,', 'connection drafts', 'connection chooser', 'registered URL spellings',
    'a file operand uses', 'engine-specific menu', 'direct callbacks reject', 'backup clients, images',
)


def snapshot(dest):
    inventory = runpy.run_path(str(ROOT / 'scripts/package-source.py'))
    for path in inventory['sources']():
        (dest / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(ROOT / path, dest / path)
    # Copy prepared artifacts, never the live compiler store or shared writable caches.
    paths = ['.deps/drivers', '.deps/pkg-cache', 'pkg/ui/upstream', 'pkg/ui-app/upstream', 'pkg/pg/upstream']
    if sys.platform == 'linux':
        paths.append('pkg/ui/wgpu')
    for path in paths:
        if not (ROOT / path).is_dir():
            raise SystemExit(f'Missing {path}; run make deps first')
        shutil.copytree(ROOT / path, dest / path)
    shutil.copy2(ROOT / '.deps/upstream', dest / '.deps/upstream')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--full', action='store_true', help='run the whole Blood suite instead of focused tests')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix='rowboat-extension-') as tmp:
        project = Path(tmp).resolve()
        snapshot(project)
        registry = project / 'engines.blood'
        source = registry.read_text()
        for anchor, replacement in EDITS:
            if source.count(anchor) != 1:
                raise SystemExit(f'Update the extension fixture: expected one {anchor!r} in engines.blood')
            source = source.replace(anchor, replacement)
        registry.write_text(source + PROBE)
        env = {k: v for k, v in os.environ.items() if not k.startswith(('ROWBOAT_', 'KEEL_', 'PG'))}
        env.update(ROWBOAT_OFFLINE='1', BLOOD_JOBS='2', BLOOD_NO_VERDICT_CACHE='1',
                   BLOOD_PKG_CACHE=str(project / '.deps/pkg-cache'))
        subprocess.run(['make', 'deps', 'check'], cwd=project, env=env, check=True)
        flags = [] if args.full else [arg for text in FOCUSED for arg in ('-k', text)]
        subprocess.run(['blood', 'test', *flags], cwd=project, env=env, check=True)


if __name__ == '__main__':
    main()
