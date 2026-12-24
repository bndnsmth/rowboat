#!/usr/bin/env python3
"""Guard engine registration, driver access and UI, CLI and MCP dispatch boundaries."""
from pathlib import Path
import re
import runpy
import sys

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = (ROOT / "engines.blood").read_text()


def variants(enum, source=REGISTRY):
    """Read the flat tagged enums used by the registry, including annotated members."""
    body = re.search(rf"\benum\s+{enum}\s*\{{([^{{}}]*)\}}", source).group(1)
    plain = re.sub(r"//[^\n]*|@[\w.]+\([^)]*\)|\([^)]*\)", "", body)
    names = plain.replace(",", " ").split()
    if not names or not all(n.isidentifier() for n in names):
        raise ValueError(f"Unsupported registry syntax for {enum}; update the boundary check")
    return set(names)


def member(names):
    return r"\.\s*(?:" + "|".join(sorted(names)) + r")\b"


def modules(*names):
    return {f"src/{name}.blood" for name in names}


# A new registration automatically updates these rules. The profiles and
# dialects are persisted or supplied by packages and have their own spelling.
engines = variants("Engine")
profiles = variants("ProfileEngine") - {"Unsupported"}
drivers = variants("EngineDriver")
# Dispatch belongs to the adapter for that family, even in non-UI code.
# Some enums share a spelling (notably .PgCatalog). Blood infers the type;
# a lexical check can only use the union of those particular adapters.
provider_modules = {
    "CatalogProvider": modules("catalog/adapter_catalog", "catalog/catalog_policy"),
    "PlanProvider": modules("query/explain"),
    "SchemaProvider": modules("schema/schema_adapter", "schema/schema_types"),
    "EditProvider": modules("edit/edit_adapter", "transfer/edit_import_adapter"),
    "BackupProvider": modules("transfer/backup_provider", "transfer/client"),
    "OriginProvider": modules("admin/admin"),
    "InspectionProvider": modules("admin/admin"),
    "MetricsProvider": modules("admin/metrics", "admin/dashboards"),
    "RoleProvider": modules("admin/access", "admin/access_review", "admin/admin", "admin/role_adapter", "objects/objects"),
    "ObjectProvider": modules("objects/object_adapter", "objects/objects"),
    "ComparisonProvider": modules("comparison/comparison_adapter"),
    "OriginalComparison": modules("edit/value_adapter"),
    "ValueModel": modules("edit/value_adapter"),
    "CatalogNames": modules("catalog/catalog", "admin/role_adapter", "comparison/comparison_adapter",
                            "objects/object_adapter", "schema/pg_ddl"),
    "LiteralSyntax": modules("edit/value_adapter", "objects/objects", "schema/schema_types"),
    "UrlProvider": modules("connections/connection_adapters"),
    "TlsProvider": modules("connections/connection_adapters"),
    "FilePathRules": modules("connections/connection_adapters"),
}
provider_sites = {}
for enum, sites in provider_modules.items():
    for variant in variants(enum):
        provider_sites.setdefault(variant, {"engines.blood"}).update(sites)
defaults = r"\b(?:FILE_ENGINE|URL_ENGINE)\b"
identity = r'"(?i:' + "|".join(sorted(engines | profiles)) + r')"'
driver_files = {"src/database/" + name + ".blood" for name in ("drivers", "postgres", "sqlite", "pg_control")}
snapshot = {"src/transfer/snapshot.blood"}
role = {"src/admin/role_adapter.blood"}
native = (ROOT / "src/database/native.blood").read_text()
# Derive native calls from the actual FFI signatures. General IO, cancellation
# tickets and Keychain calls in the same service are not database operations.
binding = (r'\bfn\s+(\w+)\s*\([^()]*\)\s*(?:->\s*\w+\s*)?=\s*"'
           r'(?:PQ\w+|sqlite3_\w+|rb_(?:prepare|bind|guard_\w+|epoch|private_notices|pg_\w+))"')
native_db = re.findall(binding, native)
if not native_db:
    raise ValueError("No native driver bindings found")
frontends = ("desktop", "ctl", "src/cli", "src/mcp")
entry_modules = {"src/connections/portable.blood", "src/connections/connection_jobs.blood",
                 "src/workbench/jobs.blood", "src/assistant/assistant_jobs.blood", "src/transfer/transfers.blood"}
rules = [
    (member(engines), {"engines.blood"}, "resolve an engine through its descriptor"),
    (member(profiles), {"engines.blood", "src/query/dialect.blood"}, "use the profile or dialect adapter"),
    (member(drivers) + r"|\b(?:LiveDriver|EngineDriver)\b|\.\s*driver\b", {"engines.blood"} | driver_files,
     "dispatch in a driver adapter"),
    (rf"(?:==|!=)\s*{defaults}|{defaults}\s*(?:==|!=|=>)|\bis\s+{defaults}",
     set(), "defaults select an initial value; use a capability for decisions"),
    (rf"{defaults}\s*\.\s*(?!file_argument\b)\w+", {"model.blood"},
     "ask the selected engine for behavior, not a default registration"),
    (rf'(?:==|!=)\s*{identity}|{identity}\s*(?:==|!=|=>)', {"engines.blood"},
     "use typed identity instead of matching a display label or wire string"),
    (r'\bengines\s*\(\s*\)\s*\[\s*\d+\s*\]', {"engines.blood"},
     "select a registration by identity or capability, not registry order"),
    (r'\.\s*info\s*\(\s*\)\s*\.\s*key\s*(?:==|!=)\s*"',
     {"engines.blood"}, "chooser keys are not engine capabilities"),
    (r"\b(?:open_postgres|open_file|run_postgres|run_sqlite|sqlite_control|pg_control|pg_begin|"
     r"pg_read|pg_verify_idle|pg_start|pg_reply|pg_inspect|postgres_transaction|verify_sqlite_file)\s*\(",
     driver_files | {"src/database/native.blood"}, "use a session or database operation"),
    (r"\b(?:FileHandle|SqliteOpen)\b|\b(?:open_local|file_handle)\s*\(", driver_files | snapshot,
     "keep file handles in the driver and online snapshot adapter"),
    (r"\bPgHandle\b|\b(?:pg_handle|pg_verifier)\s*\(", driver_files | role,
     "keep server handles in the driver and password adapter"),
    (binding, {"src/database/native.blood"}, "declare database bindings in the native service"),
    (r"\bNative\s*" + member(native_db), driver_files | snapshot, "call native database functions inside an adapter"),
    (r"\bpg\s*\.\s*(?:[A-Z]\w*|\w+\s*\()", driver_files | modules("admin/metric_wire"),
     "keep PostgreSQL protocol operations in the driver or metric decoder"),
    (r"\bprovide\s*\{[^{}]*\b(?:PgCatalog|PragmaCatalog)\b", modules("catalog/adapter_catalog"),
     "bind the catalog layer through catalog dispatch"),
    (r"\bpg_(?:columns|details|relationships|name_index|explorer|catalog_relations|search_relations|constraints|databases)\s*\(",
     modules("catalog/pg_catalog", "catalog/adapter_catalog_pg"), "use the catalog service"),
    (r"\bfile_(?:columns|xinfo|identity|relations|namespaces|relationships|details|indexes|constraints|foreign_keys)\s*\(",
     modules("catalog/file_catalog", "edit/edit_adapter", "schema/file_ddl"), "use the catalog service"),
    (r"\bDatabase\s*\.\s*verify_file\b",
     modules("catalog/file_catalog", "edit/edit_adapter", "schema/file_ddl", "transfer/edit_import_adapter"),
     "verify file identity in the file provider"),
    (r"\bDatabase\s*\.\s*verifier\b", role, "use the role adapter"),
    (r"\bDatabase\s*\.\s*sample\b", modules("admin/metrics"), "use the metrics adapter"),
    (r"\bpg_sample\s*\(", modules("admin/metrics", "database/postgres"), "use the metrics adapter"),
    (r"\bpg_(?:activity|connection_info|connection_origin|account_info|grants|memberships)\s*\(",
     modules("admin/admin"), "use the inspection or role adapter"),
    (r"\bpg_(?:read_schema|read_definition|survey|survey_locks)\s*\(",
     modules("comparison/comparison_adapter", "comparison/live_review", "comparison/live_apply",
             "comparison/definition_review", "schema/schema_catalog"), "use the comparison adapter"),
    (r"\bpg_(?:object_\w+|inspect_object|resolve_object|objects)\s*\(",
     modules("objects/objects", "objects/object_review", "objects/object_adapter"), "use the object adapter"),
    (r"\b(?:pg|sqlite)_plan\s*\(", modules("query/explain"), "use the plan provider"),
    (r"\b(?:pg|sqlite)_edit_target\s*\(", modules("edit/edit_adapter", "transfer/edit_import_adapter"),
     "use the edit provider"),
    (r"\b(?:parse_postgres_url|postgres_url)\s*\(", modules("connections/connection_adapters", "connections/profiles"),
     "resolve URL ownership through the connection adapter"),
    (r"(?<!\.)\b(?:snapshot|snapshot_os|snapshot_preview|image_stamp|transfer_image)\s*\(", snapshot | modules("transfer/backup_provider"),
     "use the backup provider"),
    (r"\bpostgres_backup\s*\(", modules("transfer/client", "transfer/backup_provider"), "use the backup provider"),
    (r"\.\s*transport\s*\.\s*(?:url|credentials|tls|ssh)\b",
     {"engines.blood"} | provider_modules["UrlProvider"], "resolve transport through the connection adapter"),
    (r"\.\s*selection\s*(?:is|==|!=)\s*\.\s*(?:Reconnect|Fixed)\b(?!\s*\()",
     {"engines.blood"}, "use the database switching capability"),
]
for variant, sites in sorted(provider_sites.items()):
    rules.append((member([variant]), sites, "dispatch in the corresponding provider adapter"))
# A provider's presence alone may omit prerequisites (e.g. origin evidence).
# Comparing a captured provider to the live one is a freshness check.
for field, enum in (("inspection", "InspectionProvider"), ("metrics", "MetricsProvider"),
                    ("roles", "RoleProvider"), ("objects", "ObjectProvider"), ("comparison", "ComparisonProvider")):
    rules.append((rf"\.\s*tools\s*\.\s*{field}\b(?!\s*(?:==|!=)\s*\.Some\s*\()",
                  {"engines.blood"} | provider_modules[enum], "use the capability or operation-specific admission check"))
ui_rule = (r"\b(?:POSTGRES_CLIENT|(?:pg|sqlite|postgres)_\w+\s*\()",
           set(), "expose a capability or provider operation to the UI, CLI and MCP")
policy_rule = (r"\.\s*changes\s*\.\s*(?:alter_column|rename_index|alter_constraints|schemas|databases|cascade)\b"
               r"|\.\s*descriptor\s*\(\s*\)\s*\.\s*(?:analyze|session\s*\.\s*exports)\b",
               set(), "check the selected capability or operation, including its prerequisites")
presentation_rule = (r"\.\s*descriptor\s*\(\s*\)\s*\.\s*(?:connection|namespaces)\b"
                     r"|\.\s*connection\s*(?:is|==|!=)\s*\.\s*(?:File|Network)\b"
                     r"|\bmatch\s+[\w.]+\s*\.\s*(?:connection|namespaces)\s*\{"
                     r"|\.\s*namespaces\s*(?:is|==|!=)\s*\.\s*(?:Attached|Schemas)\b"
                     r"|\blet\s+\.\s*(?:File|Network|Attached|Schemas)\b(?:\s*\([^()]*\))?\s*=\s*[\w.]+\.(?:connection|namespaces)\b",
                     {"desktop/app/ui_capabilities.blood"}, "use the connection or Explorer presentation adapter")


# Keep expressions in interpolated strings, including nested strings and
# braces. Prose, SQL examples, character literals and comments are not code.
# Leave simple quoted identifiers for wire comparisons and FFI declarations.
code_token = re.compile(r"""//[^\n]*|'(?:\\.|[^'\\\n])'|(?:\br)?"{3}|(?:\br)?"|[{}]|^(?:test|bench)\s+(?=")""", re.M)
string_token = re.compile(r'\\.|"|\$\{')
raw_token = re.compile('"')


def production_code(source):
    parts = []
    start = pos = depth = 0
    strings = []
    test = None
    while match := code_token.search(source, pos):
        token = match[0]
        pos = match.end()
        if token.startswith(("test", "bench")):
            parts.append(source[start:match.start()])
            test = len(parts), match.start()
            start = pos
            continue
        if token == "{":
            depth += 1
            continue
        if token == "}":
            depth -= 1
            if test and depth == 0:
                index, begin = test
                parts[index:] = ["\n" * source.count("\n", begin, pos)]
                test = None
                start = pos
                continue
            if not strings or strings[-1][0] != depth:
                continue
            _, quote, raw = strings.pop()
            parts.append(source[start:pos])
        else:
            parts.append(source[start:match.start()])
            if token.startswith(("//", "'")):
                parts.append(" ")
                start = pos
                continue
            raw = token.startswith("r")
            quote = token.removeprefix("r")
        begin = pos
        while end := (raw_token if raw else string_token).search(source, pos):
            pos = end.end()
            if end[0] == "${" and not raw:
                strings.append((depth, quote, raw))
                depth += 1
                parts.append("\n" * source.count("\n", begin, end.start()) + " {")
                break
            if end[0] == '"' and source.startswith(quote, end.start()):
                pos = end.start() + len(quote)
                body = source[begin:end.start()]
                parts.append('"' + (body if body.isidentifier() else "\n" * body.count("\n")) + '"')
                break
        else:
            raise ValueError(f"Unterminated string at line {source.count(chr(10), 0, begin) + 1}")
        start = pos
    parts.append(source[start:])
    return "".join(parts)


def violations(path, source):
    name = path.as_posix()
    frontend = name in entry_modules or any(name.startswith(d + "/") for d in frontends)
    checks = rules + ([ui_rule, policy_rule, presentation_rule] if frontend else [])
    text = production_code(source)
    for pattern, allowed, message in checks:
        if name in allowed:
            continue
        for match in re.finditer(pattern, text):
            yield f"{path}:{text.count(chr(10), 0, match.start()) + 1}: {match[0].strip()} — {message}"


def main():
    failures = []
    files = 0
    inventory = runpy.run_path(str(ROOT / "scripts/package-source.py"))
    for path in inventory["application_sources"]():
        if path.stem.endswith(("_tests", "_bench")):
            continue
        failures.extend(violations(path, (ROOT / path).read_text()))
        files += 1
    if failures:
        print(*failures, sep="\n", file=sys.stderr)
        return 1
    print(f"Engine boundaries: {len(engines)} registrations, {files} files checked")
    return 0


if __name__ == "__main__":
    sys.exit(main())
