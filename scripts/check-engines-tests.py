#!/usr/bin/env python3
"""Exercise the boundary check without requiring a compiler or a database."""
from pathlib import Path
import runpy
import unittest

scan = runpy.run_path(str(Path(__file__).with_name("check-engines.py")))["violations"]


class EngineBoundaries(unittest.TestCase):
    def test_allowed(self):
        for file, text in [
            ("engines.blood", ".PostgreSQL => EngineDescriptor { driver: .Libpq }"),
            ("engines.blood", 'match e { .Sqlite => "Sqlite" }'),
            ("src/query/dialect.blood", ".Postgres => postgres_syntax()"),
            ("src/database/drivers.blood", ".Sqlite3 => open_file(p)?"),
            ("src/transfer/snapshot.blood", "Native.backup_step(job,64)"),
            ("src/database/native.blood", 'fn step(s: u64) -> i32 = "sqlite3_step"'),
            ("src/admin/role_adapter.blood", "s.pg_handle()?.raw"),
            ("src/admin/metric_wire.blood", "pg.INT4 => read_int(data)"),
            ("src/admin/metrics.blood", ".PgCatalog => pg_sample(s,t,text)?"),
            ("src/admin/role_adapter.blood", "d.origin.is_some() && d.tools.roles is .Some(p) && p.supports(op)"),
            ("src/connections/connection_adapters.blood", "if d.connection is .Network { d.transport.tls }"),
            ("src/catalog/adapter_catalog.blood", "provide { PgCatalog } { Catalog.columns(t)? }"),
            ("src/catalog/catalog_policy.blood", "match p { .Pragma => true, .PgCatalog => false }"),
            ("src/schema/file_ddl.blood", "file_xinfo(t)?"),
            ("src/transfer/backup_provider.blood", ".OnlineSnapshot => snapshot_os(profile,path,restore,t)?"),
            ("src/connections/connection_adapters.blood", ".PgUrl => parse_postgres_url(body,d)?"),
            ("src/state/state.blood", "s.snapshot()"),
            ("src/assistant/agent.blood", 'let instructions = "Review. SQLite uses .Pragma; call pg_plan(x)"'),
            ("desktop/app/lifecycle.blood", 'if flags.connection.is_some() { Native.ready(fd,0,10) }'),
            ("desktop/monitor/metrics.blood", "e.supports(.Metrics) && e.descriptor().tools.metrics == .Some(f.provider)"),
            ("desktop/app/dialog.blood", "if file.kind is .File && panel is .Fixed(5.0) { }"),
            ("desktop/app/dialog.blood", "if width.selection is .Fixed(n) { }"),
            ("desktop/app/navigation.blood", "if d.explorer.namespaces.contains(name) { show(name) }"),
            ("desktop/transfer/transfers.blood", "let provider = d.engine.descriptor().backup"),
            ("desktop/review/panel.blood", "if d.supports(.Roles) { d.has_role(.Grant) }"),
            ("desktop/app/ui_capabilities.blood", "match d.namespaces { .Attached => .Attachment }"),
            ("desktop/app/desktop_view.blood", "let scope = ExplorerScope.for_adapter(e.descriptor())"),
            ("desktop/connections/form.blood", "let e = FILE_ENGINE // e == .SQLite"),
            ("src/connections/portable.blood", "FILE_ENGINE.file_argument(path,mode,true)?"),
            ("src/cli/control.blood", "let e = selected ?? URL_ENGINE"),
            ("src/mcp/tools.blood", "Database.engine().require(.Compare)?"),
            ("src/cli/guides.blood", 'let doc = """\nPostgreSQL. SQLite. // example\n.Native .PgCatalog\n"""'),
            ("src/cli/output.blood", 'let doc = r"${pg_sample(s,t,text)}"'),
            ("src/edit/changes_apply.blood", 'test "example" { if e is .SQLite { pg_plan(p) } }'),
        ]:
            with self.subTest(file=file, text=text):
                self.assertEqual(list(scan(Path(file), text)), [])

    def test_rejected(self):
        for file, text in [
            ("desktop/review/panel.blood", "if e is .SQLite { }"),
            ("model.blood", 'match e { .Sqlite => "Sqlite" }'),
            ("desktop/other/engines.blood", "match d.driver { .Libpq => true }"),
            ("src/cli/command.blood", ".PgCatalog => true"),
            ("src/state/recovery.blood", "match d.catalog { .PgCatalog => true }"),
            ("src/transfer/apply_import.blood", "d.edits is .TableLock"),
            ("src/transfer/backup_provider.blood", "d.plans is .JsonPlan"),
            ("src/catalog/catalog_policy.blood", "d.backup is .PgDump"),
            ("src/other/adapter_catalog.blood", "provide { PgCatalog } { Catalog.columns(t)? }"),
            ("src/catalog/browse.blood", "provide { PragmaCatalog } { Catalog.details(t,c)? }"),
            ("src/catalog/browse.blood", "pg_columns(t)?"),
            ("src/edit/changes.blood", "file_columns(t,true)?"),
            ("src/edit/edit_source.blood", "sqlite_edit_target(t)?"),
            ("src/query/query_text.blood", "pg_plan(p)"),
            ("src/connections/transport.blood", "parse_postgres_url(body,d)?"),
            ("src/assistant/agent.blood", "pg_connection_info()?"),
            ("src/assistant/agent.blood", "pg_inspect_object(id)?"),
            ("src/workbench/jobs.blood", "Database.verifier(role,password)?"),
            ("src/state/recovery.blood", "Database.verify_file(schema,.ReadIdentity)?"),
            ("src/assistant/assistant_context.blood", "Database.sample(text)?"),
            ("src/transfer/transfers.blood", "snapshot_os(profile,path,restore,t)?"),
            ("desktop/transfer/transfers.blood", "snapshot(profile,path,restore,t)?"),
            ("desktop/transfer/transfers.blood", "image_stamp(path)?"),
            ("src/state/recovery.blood", "pg.INT4 => read_int(data)"),
            ("src/database/database.blood", 'fn bypass(s: u64) -> i32 = "sqlite3_step"'),
            ("src/connections/profiles.blood", 'fn bypass(s: u64) = "PQfinish"'),
            ("src/database/database.blood", "Native . step(stmt)"),
            ("desktop/connections/form.blood", "if e is . SQLite { }"),
            ("desktop/connections/form.blood", 'if e.info().key == "pg" { }'),
            ("src/query/format.blood", "let dialect = engines()[1].dialect()"),
            ("desktop/connections/form.blood", "if d.transport.credentials { }"),
            ("desktop/connections/form.blood", "let .Network(n) = d.connection else { return }"),
            ("desktop/app/context.blood", "if d.namespaces == .Schemas { }"),
            ("desktop/app/context.blood", "if d.selection is .Reconnect { }"),
            ("src/mcp/tools.blood", "e.descriptor().tools.objects.is_some()"),
            ("src/assistant/agent.blood", "let roles = d.tools.roles"),
            ("src/catalog/browse.blood", "match d.tools.inspection { .Some(p) => inspect(p) }"),
            ("src/cli/control.blood", "if e.descriptor().analyze { }"),
            ("src/cli/control.blood", "if d.tools.roles != .None { }"),
            ("desktop/review/design.blood", "if d.changes.alter_constraints { }"),
            ("src/mcp/tools.blood", "pg_list_objects(s)"),
            ("src/workbench/jobs.blood", "d.connection is .File"),
            ("desktop/connections/connections_view.blood", "match e.descriptor().connection { .Network => 1 }"),
            ("desktop/other/ui_capabilities.blood", "match d.connection { .File => true }"),
            ("desktop/review/design_view.blood", "if e.descriptor().namespaces is .Attached { }"),
            ("desktop/session/resume.blood", "if d.namespaces is .Schemas { }"),
            ("desktop/app/ui_capabilities.blood", "match d.catalog { .PgCatalog => true }"),
            ("src/transfer/transfers.blood", "if e == FILE_ENGINE { }"),
            ("src/assistant/assistant_jobs.blood", "URL_ENGINE.supports(.Metrics)"),
            ("src/catalog/columns.blood", "FILE_ENGINE.descriptor().catalog"),
            ("src/catalog/survey.blood", 'if e.label() == "PostgreSQL" { }'),
            ("src/catalog/catalog.blood", 'match e.wire() { "sqlite" => skip() }'),
            ("src/other/sqlite.blood", "Native.step(statement)"),
            ("src/query/analyze.blood", "open_postgres(p,secret,t)?"),
            ("src/query/query.blood", "Native.pg_send(db,text)"),
            ("src/database/database.blood", "s.file_handle()?.raw"),
            ("ctl/main.blood", '"postgres://host/${s.pg_handle()?.raw}"'),
        ]:
            with self.subTest(file=file, text=text):
                errors = list(scan(Path(file), "// an example\n" + text))
                self.assertTrue(errors)
                self.assertTrue(all(e.startswith(file + ":2:") for e in errors))

    def test_embedded_code_and_locations(self):
        source = '''test "ignore this" { if e is .SQLite { return } }
test "and this" {
    let s = "}"
    pg_columns(t)?
}
fn production() {
    let doc = """
        .SQLite and .PostgreSQL
        ${if ok { "postgres://host/${Native.step(stmt)}" } else { "" }}
        """
    // .SQLite
    if e is .SQLite { return }
}'''
        errors = list(scan(Path("src/state/reader.blood"), source))
        self.assertEqual(sorted(int(e.split(":")[1]) for e in errors), [9, 12])


if __name__ == "__main__":
    unittest.main()
