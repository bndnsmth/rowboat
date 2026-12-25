# Features and limits

Rowboat supports PostgreSQL and SQLite. The desktop, `rowboatctl` and
the stdio MCP server share the same [Blood library](ARCHITECTURE.md).

## Workbench

| Task | Available | Limits and safeguards |
| --- | --- | --- |
| Connect | Search saved profiles, open a SQLite file, set up PostgreSQL, paste a connection URL or write SQL offline | One workspace per saved profile. Use separate profiles for independent sessions. Testing and portable profile import/export are separate actions. |
| Navigate | Workspace and document tabs, hover and middle-click close, collapsible Explorer, icon hints and anchored menus with shortcuts | Hiding Explorer preserves the filter and divider position. Unsaved drafts still require review. |
| Find objects | Quick Open, Command Palette, Explorer, table structure, indexes, constraints, relationships and diagrams | Up to 80 search results. Cross-schema discovery falls back to the current scope when unavailable or over 10,000 names. |
| Write SQL | Split editors, snippets, formatting, completion, named parameters, error navigation, go to definition | Selection, current statement and Run all have different scopes. Direct SQL can write. |
| Inspect results | Streaming progress, timing summaries, Query details, per-result grids, sorting, Find, record and JSON inspectors, foreign-key navigation, pinned snapshots and comparison | The results bar flags changed SQL, changed parameters and earlier sessions. The grid retains a bounded result. A new streaming export of a query executes it again. |
| Edit rows | Stage inserts, updates, deletes and paste. Preview SQL and check for conflicting changes. | Use a base table or an eligible single-table editing run. Updates and deletes require a complete key and unchanged row. Ordinary query grids are read-only. |
| Manage transactions | Autocommit, explicit transactions, savepoints for guarded operations, cancellation and Jobs | Stopping a request cannot undo earlier commits. Verify uncertain outcomes independently before attempting another change. |
| Return to work | Searchable Saved queries and History with SQL previews, offline drafts, reopened tabs, layout and staged-edit recovery | Opening a library entry never executes it. Results, passwords, parameter values and transactions are excluded from recovery. Validate recovered intent and explicitly apply it. |
| Customize | Separate UI and code fonts, 22 palettes, desktop appearance, Omarchy themes and shortcut overrides | Rendering depends on platform fonts and drivers. Complete screen-reader and input-method walkthroughs remain open. |

See [daily work](USAGE.md#daily-work) and [connections and recovery](USAGE.md#connections-and-recovery).

## Database tools

| | PostgreSQL | SQLite |
| --- | --- | --- |
| Connection | libpq, TLS including mTLS, OpenSSH tunnels, database and schema selection | Local files, explicit creation, read-only access, attached database discovery |
| Plans | EXPLAIN and explicit EXPLAIN ANALYZE | EXPLAIN QUERY PLAN |
| Schema | Catalog snapshots, object definitions, reviewed DDL and live comparison | Catalog snapshots, ordinary table, column and index design; limited operations requiring a rebuild |
| Administration | Activity, metrics, dashboards, roles, memberships, grants and effective access | File and schema information; no server administration |
| Backup and restore | Plain SQL via `pg_dump` and `psql`; CLI uses a cached Podman image | Online backup API for `main`; restore replaces its contents |

PostgreSQL tools depend on role privileges and server version. ANALYZE
executes the query. SQLite main databases must be files; URI and in-memory
targets are unsupported. Reconnect does not recreate attachments or temporary
tables. SQLite recovery can restage edits only in `main`.

## Automation and external tools

- [CLI](USAGE.md#automation-and-data-movement): bounded query output, streaming
  NDJSON, CSV/JSON/JSON Lines imports, exports, schema tools and offline guides.
  `query` defaults to 1,000 retained rows per result. Check truncation and exit status.
- [MCP](MCP.md): ten read-only tools. Each database call selects a saved ID,
  opens a session and closes it afterward. No shared transactions, HTTP
  listener, arbitrary connection URLs or write tools.
- [Optional AI](USAGE.md#optional-ai): installed Codex, Claude Code or OpenCode V2.
  Check the selected context before sending. Trusted investigation can give an
  agent shell access. Use restricted accounts.

## Platform coverage

The distribution targets Linux x86-64 and ARM64 (glibc 2.35+) and macOS 15+
on Apple Silicon and Intel. Windows is outside this release. macOS bundles
are ad hoc signed; Developer ID signing and notarization remain open.
See [requirements](DISTRIBUTION.md#platform-requirements), [testing](TESTING.md) and the
[workflow run for the revision you use](https://github.com/bndnsmth/rowboat/actions/workflows/distribution.yml).
