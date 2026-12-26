# Features and limits

Rowboat supports PostgreSQL and SQLite. The desktop, `rowboatctl` and
the stdio MCP server share the same [Blood library](ARCHITECTURE.md).

## Workbench

| Task | Available | Limits and safeguards |
| --- | --- | --- |
| Connect | Search saved profiles, open a SQLite file, set up PostgreSQL, paste a connection URL or write SQL offline | One workspace per saved profile. Use separate profiles for independent sessions. Testing and portable profile import/export are separate actions. |
| Try Rowboat | Create a private SQLite sample shop with linked tables and three editable saved queries | Available in Connections with writable storage and zero saved profiles. The first query runs once on creation. A search with no matches does not reveal this action. |
| Identify the destination | Environment badges, Production warning stripe and optional [desktop write confirmations](USAGE.md#environment-and-write-confirmations) | Production enables confirmation by default. The prompt covers potentially writing editor runs, staged Apply and Commit. Use database permissions and read-only mode for enforcement. |
| Navigate | Drag and pin SQL and table tabs, restore mixed tab order, hover and middle-click close, collapsible Explorer and contextual menus | Pinned tabs stay first and require unpinning before close. Switching database still retires table tabs. |
| Find objects | Explorer Favorites, Quick Open, Command Palette, table structure, indexes, constraints, relationships and diagrams | Favorites follow the saved connection and verified target. Up to 80 search results. Cross-schema discovery falls back to the current scope when unavailable or over 10,000 names. |
| Write SQL | Split editors, snippets, formatting, alias-aware completion, schema hints on hover, live diagnostics, named parameters, error navigation and go to definition | Draft inspection is advisory and limited to 256 KiB. Schema checks require a verified idle session. Direct SQL can write. |
| Find and replace SQL | Highlight literal matches in a document, navigate in both directions, match case or whole words, replace one or all | Up to 100,000 matches. Replace all uses one undo step and refuses incomplete searches or edits beyond the undo budget. |
| Generate SQL | Generate SELECT from Explorer, expand wildcards, suggest JOIN conditions and correct column names | Smart SQL uses available catalog metadata. Suggestions are undoable draft edits. A JOIN needs a declared foreign key and an empty condition. |
| Open as SQL | Recreate a table page as a draft with visible columns, database filters, sort, limit and offset | Requires a fresh page with no staged edits, local filters or Find text. SQL includes literal filter values. Up to 1 MiB. |
| Arrange columns | Drag headers, freeze individual columns or keys, hide, resize and save named layouts | Layouts match the connection, target, table (if applicable) and ordered column definition. Sorting and filters stay independent. SQLite table layouts and favorites require `main`. |
| Inspect results | Streaming progress, timing summaries, Query details, per-result grids, sorting, Find, record and JSON inspectors, foreign-key navigation, pinned snapshots and comparison | The results bar flags changed SQL, changed parameters and earlier sessions. The grid retains a bounded result. A new streaming export of a query executes it again. |
| Check a selection | Click the selected cell count, sum, average or NULL count to copy it | Live grids use the visible selection and staged values. Only finite numbers contribute to totals. Rounded averages carry an ≈ mark. |
| Filter loaded rows | Keep or exclude a query value, search a column, filter numeric ranges and check for NULL | Up to eight conditions per grid on original values. Local filters last for the loaded result or page. |
| Quick charts | Bar, line and scatter plots with suggested axes and links to source rows | First 500 visible rows, before staged edits. Numeric axes skip NULL, text and values outside the plotting range. |
| Profile a column | Distinct non-NULL values, NULL rate, range, numeric distribution and frequencies. Filter by a value, interval or NULL. | First 20,000 visible rows or 8 MiB of column values, before staged edits. Drill-down stays within the sample. |
| Query this selection | Open a SELECT by key, a matching predicate on a keyless table, or selected query values as a CTE. Draft related queries through foreign keys. | Requires a fresh grid, no staged edits, up to 500 rows and 1 MiB of SQL. Generated SQL contains literal data and opens without running. |
| Query timeline | Compare two runs or a run and the current draft, review timings and restore either run in a separate tab | Up to 40 runs and 2 MiB of unexpanded SQL per tab in memory. Comparisons accept 1 MiB and 50,000 lines per side. Disconnecting or switching databases clears the timeline. |
| Compare plans | Compare successive plans or keep one as a baseline. Review operator, index, predicate and metric changes. | Same tab and database context. Matches by tree position, up to 2 MiB per summary. SQLite provides strategies only. Comparison never runs SQL. |
| Copy as SQL | IN lists, WHERE clauses, INSERT statements and VALUES lists | One column for IN. WHERE uses IS NULL. SQL results use a quoted `target_table` placeholder for INSERT. Clipboard limit: 16 MiB. |
| Peek at a parent | Hover over a foreign-key arrow to see up to six fields. Click the card to open the row. SQLite lookups preserve the key's storage type. | Requires a fresh, idle table page, a single unambiguous column reference and permission to read the parent. No hover reads during transactions or staging. |
| Run & Compare | Compare the previous result with a new run, including per-result timings and highlighted differences | One statement, two free snapshot slots, up to 32 MiB per pin and eight pins per workspace. A comparison needs unique non-NULL keys. Partial inputs cannot establish deletion. |
| Edit rows | Stage inserts, updates, deletes and paste. Preview SQL and check for conflicting changes. | Use a base table or an eligible single-table editing run. Updates and deletes require a complete key and unchanged row. Ordinary query grids are read-only. |
| Manage transactions | Autocommit, explicit transactions, elapsed time, background workspace indicators, savepoints, cancellation and Jobs | Warnings default to 5 and 15 minutes. They never close the transaction. Stopping a request cannot undo earlier commits. Verify uncertain outcomes independently before attempting another change. |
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
