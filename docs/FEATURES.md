# Features and limitations

Rowboat is a native database workbench and an independent CLI sharing the same
Rust database engine. Supported engines are PostgreSQL, MySQL and SQLite.
This page describes implemented capabilities, not full parity with other tools.

## Platform status

- **Linux:** x86-64/ARM64 native CI passes builds, tests, packaging, installation,
  mise GitHub-backend checks and isolated GUI startup. Native Wayland workflows
  have also been exercised locally.
- **macOS:** Intel/Apple Silicon native CI passes the same distribution checks,
  including `.app` packaging and GUI startup. The Apple Silicon GUI has also been
  tested on a real Mac. Native Keychain authorization/roundtrip, SSH/TLS and broader
  interactive acceptance remain outstanding. Bundles are ad-hoc signed, not notarized.
- **Windows:** not a launch target.

Linux CI targets glibc 2.35; GUI desktop libraries and graphics drivers remain
system dependencies. These archives are not universal static Linux binaries.
See [distribution](DISTRIBUTION.md) for the exact requirements and release gates.

## Workbench

| Area | Available | Important limits |
| --- | --- | --- |
| Connections | Saved/grouped profiles, concurrent workspaces, connection testing, explicit Reconnect, portable import/export | Reconnect does not restore session-local state; unknown outcomes require confirmation and a recovery checkpoint; no OS deep links or SQLite URI/in-memory profiles |
| MCP | `rowboatctl mcp` stdio server for all saved connections; offline `list_connections`; exact `connection_id` on every database tool; read-only inspection, bounded query and estimate-only EXPLAIN | Added in v0.3.0; sessions/tunnels open on demand and close per tool, no idle pool; no writes, procedure execution, HTTP transport or GUI-state bridge; see [MCP](MCP.md) |
| Security | TLS/CA/hostname/mTLS, SSH key/agent tunnels, optional system keyring, password-free profile JSON | Read-only mode is not a replacement for restricted database roles |
| Workspaces | Independent sessions, split editors and multiple windows. Offline recovery of workspace and document order, SQL carets, Data/Structure, table layouts, sorting, saved filter IDs and pane sizes. **Connect workspace** verifies the target before browsing. **Ctrl+Shift+T** reopens recently closed documents. | Fresh first page on explicit connect or first visit. No results, live sessions, ad hoc filter values or row selection restored. Detached edits require revalidation. Closed-tab undo is memory-only. |
| Navigation | Sidebar Tables/Views and on-demand Procedures/Functions/Triggers/PostgreSQL Sequences, PostgreSQL/MySQL database selection, independent PostgreSQL schema filtering, FK navigation | Search covers loaded groups; PostgreSQL database changes require a fresh session; engine-specific tools depend on catalog permissions |
| [Keyboard search](DAILY-DRIVER.md#quick-open-and-the-command-palette) | Quick Open (`Ctrl+P`) for tabs, relations, saved SQL, snippets and connections. Command Palette (`Ctrl+Shift+P` or `>`) with fuzzy matching, aliases, shortcut hints, disabled reasons and pickers for workspaces, tables, export and theme preview. | First 80 matches. On-demand name index across PostgreSQL schemas, visible MySQL databases and SQLite attachments. Falls back to current scope if unavailable or over 10,000 entries. Recents are in memory. Workspace switching focuses existing sessions only. Some tool-specific actions still require their own menus. |
| Grid | Virtualized rows, hover scrollbars, pagination, typed cell filters, visible predicates, FK history, searchable columns, hide/show, frozen primary keys, multi-column server and per-result local sorting, result-local Find and rectangular/row copy | Local text order differs from database collation. Freeze requires known keys and room for the scrolling area. One Find at a time. |
| Clipboard | Drag rectangles with edge scrolling, TSV with optional headers, CSV, JSON, Markdown, multi-cell TSV paste preview | Visible columns in display order. CSV/JSON reject duplicate or empty headings. 10,000 rows, 1,000 columns, 1 million cells, 16 MiB clipboard limit. Paste requires a contiguous source span. |
| Row editing | Insert, update/delete, NULL/binary/multiline values, paste/fill, adjacent review, Jump, Undo and explicit Apply | One bound batch per workspace; complete original primary keys and optimistic conflict checks for updates/deletes; no dedicated duplicate-row command |
| Conflict inspection | Compare original, staged and current values by complete key, recheck and jump to a newly fetched row. Confirmed rollback offers fresh editing from reverified values. | One row at a time, original profile in known autocommit. Missing/generated keys or changed key definitions require manual reconciliation. Detached Apply evidence cannot be replayed. |
| Query-result editing | Explicit editing run for supported single-table direct projections, aliases and complete keys | Update-only; no joins, CTEs, expressions, temporary sources or caller transactions |
| SQL editor | Highlighting, selection or buffer formatting, line comments, named fields with explicit empty text and SQL NULL, raw JSON, snippets/tabstops, contextual completion | Parameter values are tab-local; non-NULL scalars expand as escaped text. Multiline values and more than 64 names use JSON. No general semantic SQL validation or correlated/LATERAL/type inference |
| PostgreSQL autocomplete | Editor and CLI suggest relations across user schemas with `USAGE`. Unqualified names follow the session `search_path`; aliases resolve against their joined tables. | Above 10,000 relations, discovery falls back to the search path plus explorer or explicitly requested schemas. Column lookups are limited to 32 relations per editor cache or CLI request. |
| Structure | Search columns, indexes and keys. From a direct table or alias in SQL (`Ctrl+F12`) or a captured plan, inspect metadata and return without fetching rows. | Uses the current session catalog and search path, not a historical snapshot. Requires an idle verified session. Bounded SQL analysis, direct sources only; not every nested or aliased plan node can be mapped. |
| Execution | Selection or current statement, explicit Run all, keyboard result picker, separate retained/affected counts, first-row timing, inline errors, cancellation, cleanup and session verification | Ambiguous Current boundaries reject rather than expand; reliable source positions and timeout identification are engine-dependent |
| Plans | PostgreSQL/MySQL EXPLAIN and explicit ANALYZE; SQLite EXPLAIN QUERY PLAN; bounded viewer with separate Plan/AI tabs and collapsible captured SQL | Optimizer costs are not elapsed milliseconds; ANALYZE can execute SQL |
| AI assistance | Resizable workspace-aware right sidebar; collapsible one-row Context toolbar; installed Codex/Claude Code/OpenCode V2; SQL authoring/questions/result discussion, editable pinned context, formatted advice/SQL cards, animated pending activity; performance-plan handoff | Off by default; opening AI issues no SQL or agent request; values require opt-in; redactions/sharing exclusions survive re-review/reopening; eight-turn memory-only chats, bounded snapshots, no native provider API client; controls collapse on Send, animation honors reduced motion |
| AI investigation | Per-connection trusted opt-in enables agent shell/read tools with rowboatctl read-only instructions and one private active-target profile; created/relative-path SQLite targets covered by fake-agent CLI tests; live Codex 0.163.0/PostgreSQL demo verified | Instructions, not confinement: agent can ignore them/use other commands; new CLI sessions do not inherit GUI transactions/temp state; no session-only passwords forwarded; other live agent/version behavior requires separate acceptance |
| Dialogs and menus | Shared resize grip, keyboard resize and maximize/restore. Fixed actions on long forms and SQL reviews. Grouped action menus and direct choices for filters, history, associations and mappings. Linux AT-SPI checks covered parameter labels and errors, menu focus and checked state, History filters and workspace counts. | Sizes are window-local/in-memory. Some narrow forms scroll rather than fully reflow. Full screen-reader walkthroughs and macOS scaling/motion checks remain open. See [native captures](ux/README.md#dialogs-and-menus) |
| Query library | Named/updatable queries, folders, associations, SQL files, syntax-highlighted Saved and History previews. History starts on the current connection. Unchanged bound tabs close quietly after checking the saved copy or file. Dirty drafts, stale or missing copies and nonempty unbound drafts prompt. | History and SQL drafts may contain sensitive user-authored text; changed filters or shared state invalidate history deletion confirmation |
| Jobs | Tools shows workspace activity and recent SQL/backup/restore timings. Copy diagnostics exports platform, version, engine, session state and timings only. Backup/restore shows elapsed time, SQLite page or client byte progress, and cancellation. | In-memory, latest 12 jobs in diagnostics. Bytes passed to the SQL client are not a commit count. Cancellation waits for worker cleanup and cannot undo earlier commits. |
| Pinned results | Named Before/After snapshots, compatible name mapping, complete primary keys or unique non-NULL `id` suggestion, exact per-cell differences and source coverage | Retained rows only. Table pages and incomplete inputs are partial; a one-sided key does not prove deletion. Pins are memory-only and bounded. |
| Relationships | Bounded table neighborhoods, composite/self FKs, search, pan/zoom, Data/Structure navigation | No saved diagram layouts or image export; incomplete discovery is labeled |
| Inspection | Dockable record panel follows the selected column, whole-record search, expandable JSON, exact value/JSON Pointer copy, raw/binary inspection | Bounded trees/previews; original values remain distinct from staged drafts |
| Appearance | Rowboat Light and Dark, desktop light/dark following by default, optional Omarchy integration, 22 embedded palettes, [bundled Inter and JetBrains Mono, separate font pickers, preview and reset](THEMES.md#typography), searchable shortcut overrides | Native typography checked on Linux; platform rendering varies. Full accessibility/screen-reader support is not claimed |

Ordinary Run does not prepare editing metadata or replay SQL. Close never applies
database edits. SQL recovery does not automatically save a named query or an SQL
file. Unstaged form input and parameter values are not recoverable.

The [native Linux walkthrough](ux/README.md#redesigned-workbench) covers the
shared document strip, SQL/results layout and adjacent change review. Each
workspace supports 24 table tabs, including an optional reusable preview
(Alt-click or Alt+Enter). Each trail retains up to 24 relationship steps with
a 2 MiB budget for filter, column and row evidence. Switching
between tables re-browses on the same connection; it does not cache other pages
or replay editor SQL. Selection returns for a unique unchanged row with complete
non-null primary key and up to 64 KiB of retained row evidence. Trails and
selection proofs are session-local. Changing the Explorer namespace clears the table strip.
Qualified opens leave that namespace alone; table editing still requires
a base table in the active catalog. Resolve staged edits before changing tables.

[Restart tests](../crates/rowboat/editor-tests/workspace_restore.rs) cover
SQLite and qualified PostgreSQL/MySQL tables. Verification checks the connected
profile and actual database, SQLite file identity, the qualified catalog entry
and ordered column signature. It cannot distinguish a replacement server or
object with identical observable identity and schema. SQLite attachments and
temporary objects require manual reopening. Geometry is per workspace; separate
OS window positions are not recovered.

Failed editing proof retains the prior result as a labeled read-only display.
An undispatched proof rejection is excluded from execution history. Apply
distinguishes no submission, confirmed rollback, applied in an open transaction,
confirmed commit and unknown outcome. Only an explicit commit acknowledgement
counts as a confirmed commit. Uncertain recovery records are evidence only.
The [PostgreSQL fault test](../crates/rowboat-core/tests/apply_outcome.rs)
drops that acknowledgement after a real disposable write. See the
[workbench backlog](UX-BACKLOG.md) for remaining gaps.

The AI sidebar offers explicit activation when assistance is off. Trusted-mode
confirmation can enable both AI and investigation for the current connection;
neither activation path sends a prompt automatically.

With no workspace open in the main window, the searchable Connections browser is
the default, including fresh startup and closing/moving the last main workspace.
Open SQL workspaces still restore; archived drafts reopen only on request. Browsing
alone creates no workspace or database session. Recovery close guards and live
satellite-window actions remain available from this empty-main-window state.

First launch offers SQLite file, URL, server and offline SQL entry points.
Opening a saved SQLite workspace requires an existing file. Connection recovery
can locate a file, take a session password, retry or open settings for review.
SQL becomes available after destination verification. Explorer discovery uses
the same physical session and can be retried independently after a catalog size
or access error. A query can still wait for an already-running metadata read.
Restored tables require their own identity and column checks; switching PostgreSQL
databases still verifies the destination catalog before replacing the session.
See [headless startup and recovery checks](ux/README.md#connection-and-execution-checks).

Connection forms accept pasted PostgreSQL/MySQL URLs, detect the engine and fill
host/port/database/user/password/TLS fields for review. Passwords remain memory-only
unless Remember is explicitly enabled. URL import preserves read-only and SSH
settings; malformed or unsupported URLs leave the existing fields unchanged.
Connection forms provide inline field validation/focus, actionable credential-free
connection guidance, and draft-bound green/red test outlines with prominent result
banners. The document strip identifies the target; the footer shows write policy and transaction state;
PostgreSQL SQL schema and explorer filter are not conflated. Native Linux Wayland
rendering has been exercised with isolated SQLite data; macOS interaction and
Keychain/SSH/TLS native acceptance still require a supported machine.

PostgreSQL's database and schema selectors are separate. Database discovery is
on-demand and lists non-template, connectable databases with CONNECT permission.
A database switch verifies the old transaction state and establishes a new
connection before replacing the old one. Failed switches retain the old session;
successful switches retain SQL buffers and labeled results, invalidate edit proofs,
and do not replay SQL or change the saved profile's default database. Session-local
settings and temporary objects do not transfer. Opening a database in a separate
workspace instead retains both physical sessions. Live disposable PostgreSQL/MySQL
and headless GUI regressions cover these flows; native visual acceptance remains separate.

The **Explorer** exposes supported groups directly. Expand a
routine/trigger/sequence group to load its catalog; select an object to inspect its
definition, never to execute it. Views remain browseable as relations, including
PostgreSQL materialized views. Search includes loaded names/signatures and trigger
parents. Groups share a 200-object page. The list scrolls independently of the
namespace and page controls; keyboard navigation reveals the selected match.
Object groups reload on request. If a selected PostgreSQL schema disappears or
a SQLite database is detached, refreshing Explorer returns to the session's
current schema (possibly none) or SQLite `main`. This changes only the Explorer
filter. Explicit selections and restored tables still require an exact match.
SQLite currently exposes only Tables and Views in this sidebar; roles remain in
the access tools, not the object tree.

**Commit** and **Rollback** check whether the transaction ended, then refresh
the SQL target, table list and open table page. A PostgreSQL commit rejected by
a deferred constraint clears rolled-back rows while keeping the error visible.
A failed SQLite commit can leave the transaction open. On MySQL the controls
end the requested transaction without starting another or closing the connection,
even with `completion_type=CHAIN` or `RELEASE`. SQL typed in the editor still
uses the server's own transaction semantics.

**Reconnect** is available from the footer's engine name, Connection menu, command
palette and operation-error panel. It retains SQL drafts and parameters, uses the
active target rather than a saved default database, and does not save profile or
keyring changes or replay SQL. It checks the old session's transaction state;
known active transactions must finish first. An unavailable/unknown session needs
explicit unconfirmed-outcome acknowledgement and a successful durable recovery
checkpoint before replacement. Staged edits remain detached evidence, never
automatically rebound/applied. This checkpoint requires writable local recovery
storage. Session settings, temporary tables and attached SQLite databases do not
transfer to the new physical session. There is no background health check or
automatic reconnect/retry of failed SQL.

## Engine-specific tools

### PostgreSQL and MySQL

- Catalog-backed structure, indexes, keys, constraints, namespaces, views,
  routines, triggers and applicable sequences/materialized views.
- Reviewed schema operations, scoped same-engine schema/definition comparison,
  freshness checks on both endpoints, and explicit Apply. Failures distinguish
  acknowledged steps, rollback and incomplete refresh. Unsupported attributes/dependencies block
  plans rather than being silently discarded. Snapshots do not lock external DDL.
- Users/roles, memberships, grants/revokes, account policy and effective-permission
  evidence. Unknown effective access blocks matrix review, as does unknown
  grantability when changing the grant option. ACL metadata cannot prove
  execution under RLS, definer or login restrictions.
- Builtin metric dashboards and explicit bounded read-only custom SQL cards.
  Sample values are memory-only; custom SQL does not run on a timer.
- Native-client or cached-Podman backup/restore. MySQL DDL can implicitly commit;
  restore and some object replacements are not atomic.

Primary live fixtures use PostgreSQL 18 and MySQL 8.4. Advanced catalog tools may
require newer server fields or elevated metadata privileges; broad version
compatibility and MariaDB support are not claimed. PostgreSQL reconstructed DDL
is not a full-fidelity `pg_dump`. Routine/definition editing uses bounded grammar.
SSH-backed backup currently requires a DNS hostname and the Podman runtime.

### SQLite

- Open-existing by default, explicit create, native file read-only enforcement,
  main/temp/attached catalogs, browsing, transactions and cancellation.
- Native online backup and in-place restore, streaming-import Apply, formatting,
  ordinary row editing and supported query-result updates.
- Reviewed create/rename/drop ordinary tables, add/rename/drop columns, supported
  indexes, and native schema/FK inspection with transactional freshness checks.
- Native EXPLAIN QUERY PLAN without invented runtime statistics.

No table-rebuild designer, whole-schema comparison, server roles/metrics, sampling
provider, URI profile or in-memory main profile is supported. Backups cover the
main file; use separate file profiles for attached databases.

## Data transfer and safety

CSV/JSON/SQL export and bounded CSV/JSONL/JSON-array import preserve NULL, empty
text, binary and exact numeric values. Preview is separate from transactional
Apply; file fingerprints prevent applying a modified source. GUI loaded-row
exports and streaming exports publish complete private files without replacing
an existing destination. Streaming array export and additional formats remain
future work. Trigger/rule/nontransactional or
temporary-shadowed import targets can be rejected for safety.

Selection export uses the clipboard projection limits and visible column order,
including staged cell updates. Loaded export uses original values from the
displayed table page or retained SQL rows, respecting local Find and sort.
All matching streams the table browse projection, typed bound filters, ordered
sort and key tie-breakers in one read without page limits or a preliminary count.
Entire-table streaming ignores table filters,
sort and pagination. SQL streaming reruns the captured SQL in the live session,
without local Find or sort. Streaming and editing from a SQL result require
one result with columns, matching text, parameters, execution range, connection,
session and verified database/current schema. Streaming accepts one read-only
SELECT (up to 64 KiB), including eligible SELECT CTEs. PostgreSQL/MySQL require
idle autocommit and use an owned READ ONLY transaction; SQLite checks the
native prepared statement and applies its read-only authorizer. Use loaded
export for returning writes or batches. A rerun can still return different rows.
Server read-only transactions do not sandbox external effects of functions.
Local exports support CSV, JSON and table INSERT SQL; streams use JSON Lines
instead of JSON arrays. SQL text exported to disk is never applied by Export.

Cancellation owns one operation, not a different queued query. Completed earlier
statements may already have committed; cancellation does not imply rollback or
prove remote termination if the control transport is unavailable.
The GUI distinguishes an unfinished result from completed output shortened by a
retention limit. It recognizes server statement and lock deadlines from MySQL
3024/1205 and PostgreSQL 57014/55P03 with matching English timeout messages.
Other errors, including unrecognized localized diagnostics, keep their driver
message. There is no new client-side query deadline. Run stays disabled when
the transaction or database context cannot be verified.

No plugin marketplace, embedded AI runtime, scheduled backups or durable metric
time-series store is included. Optional AI delegation uses an independently installed
agent; see [AI assistance](AI.md) for privacy, restrictions and compatibility limits.

See the [user guide](DAILY-DRIVER.md), [CLI guide](AGENT-CLI.md),
[engine adapters](ENGINE-ADAPTERS.md), [SQLite tools](SQLITE-TOOLS.md),
[SQLite schema tools](SQLITE-SCHEMA.md), and [testing](TESTING.md).
