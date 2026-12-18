# Rowboat workbench backlog

[Audit and competitive research](UX-AUDIT.md) · [Reproduction log and test databases](ux/README.md) · [Supported features](FEATURES.md)

**18 December 2026.** This is the implementation queue for the workbench.
See the [user guide](DAILY-DRIVER.md) for current commands and the
[distribution guide](DISTRIBUTION.md#github-release-process-and-remaining-launch-gates)
for packaging and launch requirements.

The unit of delivery is a task someone can finish in the native app. **Built**
means implemented in this checkout; **partial** names a specific remaining
gap. **Open** is a proposal. P0 blocks release of the affected workflow,
P1 is the daily investigation path, P2 follows it. IDs are stable; `after`
identifies dependencies. E01–E15 describe the *before* build. The
[second native pass](ux/README.md#redesigned-workbench) covers the new layout
and SQLite workflows. The [dialog audit](UX-AUDIT.md#dialog-and-menu-audit)
links to the subsequent native menu, preference and server checks. See the
[investigation workflow checks](ux/README.md#investigation-workflow-checks)
for the clipboard, export, conflict and comparison cases.
Regression cases below include tests still to run.

## Release scorecard

Use the [fictional fixtures and query Q](ux/README.md#repeat-the-tasks-safely)
in a fresh app directory. Compare default splits, explorer open, scale 1,
no zoom tricks. Count fully visible rows, intentional commands, unexpected
queries, missing values and detours. Keep keyboard and pointer runs separate.
Record the exact build, target, inputs and history delta. A screenshot alone
doesn't establish which SQL ran or what was committed.

| Gate | Repeatable acceptance test | Evidence in this checkout |
| --- | --- | --- |
| Execution | Put a harmless unrun `SELECT 734` behind a table. Ctrl+Enter in grid, result search, parameters, palette and inspector must produce **zero** submissions. In a draft it stages once. In SQL, only the highlighted scope executes. | E05/E12–14; [dispatch tests](../crates/rowboat/editor-tests/pass22_execution.rs), [draft tests](../crates/rowboat/editor-tests/pass12_tests.rs). Repeat remapped keys, completions, split panes and satellites. |
| Space | At 1280×800 keep all four SQL lines and **16** complete records, or **21** filtered records with review. At 960×640 keep four lines, ≥10 records, Run, Apply and session state reachable. At 1440×940 gain records. | [Dark SQL](ux/native-sql.png) · [Light review](ux/native-table.png) · [Compact SQL](ux/native-compact.png). Baseline 3 / 0 SQL rows at 1280 / 960. |
| Answer | Q → Find `open` = **33 of 100**. Open `SELECT 42` in a new tab: one displayed 42. Escape in Find restores the original grid. Copy a 2×2 rectangle into a private clipboard; compare all four cells. | E03–04; [filtered result](ux/native-find.png). Include two same-shaped result sets, rerun, pins, and a changed session. |
| Filter | Starting on an `open` cell, reach `status = 'open'` with **two pointer actions and no typing**. First id 3, 100 loaded, 150 matching, 450 total. Clear in one action. | E06; [context menu](ux/native-filter.png). Test `NULL`, empty, quotes and binary; excluding a non-null value must keep NULLs. |
| Edit | Stage id 3 `open` → `draft`. Independent read still `open`. Undo restores the cell. Restage, review and Apply once. Independent read `draft`; id 3 leaves the view. Repeat with E08's competing `sent` and assert no overwrite. | [Review](ux/native-table.png) · [Applied](ux/native-applied.png). Test complete composite keys, alias mapping, caller transaction and disconnected writer separately. |
| Continuity | Follow customer 2, check email, return, run Q, inspect a wide field and recover origin. No unintended refresh or SQL replay. | E07/E15. [Multi-hop history and tab restoration](../crates/rowboat/editor-tests/pass13_results.rs) recheck the original row. [Native 74-column check](ux/README.md#table-investigations) with frozen keys at 960×640 and 1280×800. |
| Transfer | Distinguish selection, 100 loaded, 150 matching and 450 total **before** choosing a file. A changed editor never substitutes SQL; failed export leaves no published file. | E06/E15. [Four export scopes](../crates/rowboat/editor-tests/pass13_results.rs), source guard and [private no-clobber publication](../crates/rowboat-services/tests/roundtrip.rs). Counts for streams are reported during transfer, never queried in advance. |
| Recovery | Cancel during a batch; kill the fixture connection at Apply; reopen offline. A verified conflict, a user cancellation and an unknown write must read differently. No replay, including on reconnect. | E08–09/E14. [Lost commit acknowledgement](../crates/rowboat-core/tests/apply_outcome.rs), [failed intent persistence](../crates/rowboat/editor-tests/pass13_results.rs) and [non-replayable recovery](../crates/rowboat/src/recovery_ui.rs). |

Before a release run `mise run fmt`, `mise run check`, `mise run lint`,
`mise run test` and the locked editor suite in [TESTING.md](TESTING.md).
Run the affected integration cases only on explicitly created, disposable
local databases. Also repeat narrow windows, large type, keyboard-only use and
both appearances. Track unrun platform, permission and engine cases explicitly.

**Proposed usability check:** Give five regular SQL users two tasks without coaching:

1. Reopen a workspace, find `billing.invoices` among duplicate names, filter
   by customer, follow the relationship, copy the email and return to the invoice.
2. Run only the middle statement in a draft, inspect the result, then correct
   one value in the source table through Review and Apply.

Aim for four of five to finish each task on the first try. All five should be
able to identify the target and execution scope. Record any unintended query,
write or lost draft as a failure.

## P0 · execution, identity and data loss

| ID · state | Work and acceptance criteria | Regression case |
| --- | --- | --- |
| UX-01 · built | Own execution in the focused SQL pane. Reject hidden documents at the execution boundary. Empty search cannot select Run or Run for editing. | E05/E13; try all Run actions from F6, a cell input, and an idle result. History and target stay put. |
| UX-02 · built · after 01 | Run selection/current by default; show gutter and range; separate All. Never broaden a boundary error. Go to error moves a caret only. | E12/E14; Unicode, quoted semicolons, SQLite triggers, unsupported MySQL programs, explicit file autorun and editor remaps. |
| UX-03 · built | Bind loaded Find to session, tab and result. Clear on rerun or dismissal. Loaded export uses that same scope. | E04; test zero matches, 42 in another tab, multiple results, Escape and visible counts. |
| UX-04 · built · after 02 | Editing and SQL streaming check text, parameters, range, connection, session and verified database/schema. A failed editing proof keeps prior data labeled read-only with guidance. Pre-dispatch proof rejections add no execution history. | E15; change only the parameter, caret, connection, schema or editor. No history delta. Then repeat with a restricted MySQL account and failed proof. |
| UX-05 · built · after 03, 04 | Loaded originals, entire table and explicit rerun are distinct. Streaming requires one SELECT with engine read-only enforcement. Server exports refuse caller transactions. Both paths publish private files without replacing a destination. | E06; a returning write, mixed batch, disk full, existing path, cancellation and late encoder failure. Check actual data and directory contents. |
| UX-06 · built | Apply reports not submitted, confirmed rollback, applied in a caller transaction, confirmed commit or unknown. Uncertain batches detach and cannot be replayed. [Lost COMMIT reply](../crates/rowboat-core/tests/apply_outcome.rs) exercises the real failure boundary. | E08–09; test loss before submission, after commit but before response, acknowledged rollback, caller transaction and unavailable recovery store. |
| UX-07 · built | Delete only reviewed history matches. Recheck the shared writer revision and filters; distinguish deleting all profiles from one subset. | Two connections, same SQL, narrow by date/status; append in another workspace between steps. No hidden archive. |

## P1 · complete the investigation

| ID · state | Work and acceptance criteria | Regression case |
| --- | --- | --- |
| UX-10 · built | One target/document strip, inset explorer, contextual bars, one session footer, neutral light/dark defaults. Keep legacy palette choices. | E02; scorecard geometry, long targets, tab overflow, satellite menus and live appearance changes. |
| UX-11 · built · after 10 | **Connect workspace** opens the saved target directly. Preserve the initiating editor and caret without taking focus back from another control. Offer Retry, Locate file, Enter password or Review settings. First launch offers file, URL, server and offline draft entry points. | E01/E09; [source choices and duplicate filenames](../crates/rowboat/editor-tests/pass20_connections.rs), [missing read-only file, unavailable keyring and rejected passwords](../crates/rowboat/editor-tests/startup_execution.rs). No silent file creation, profile changes or SQL replay. |
| UX-12 · built · after 10 | Quick Open and **Open table…** index accessible schemas, MySQL databases and SQLite attachments. Qualified opens keep the SQL context. The footer identifies partial coverage. Ranking and filtering use local metadata. | E11; three `invoices`, quoted mixed case, restricted catalogs. No row loads on typing. Proposed target: p95 under 100 ms from keystroke to matches for 10,000 loaded names on a documented machine. |
| UX-13 · built · after 10 | Kept table tabs retain page, typed filter, order, widths, hidden/frozen columns, inspector, scroll and verified selection. Return uses a fresh bounded browse. Up to 24 tabs; staged edits guard table changes. Alt-click or Alt+Enter reuses one clean preview until kept. | A → B → A, same table twice, tab overflow, evicted data, reconnect and a parked staged batch. No extra connection or implicit SQL replay. |
| UX-14 · built · after 13 | Typed relationship links support up to 24 Back/Forward steps per tab with a 2 MiB evidence budget. Alt+Left/Right or the history commands restore the page and source column only after a fresh row check. A new branch drops forward history. | E07; parent → child → parent, self-FK, composite key, null component, changed source and removed row. |
| UX-15 · built | Two-action typed quick filters, visible predicate, operator picker, clear and edit routes. Preserve nested AND/OR and bound parameters. | E06; include SQL NULL, quotes, a binary value, saved group, mixed predicates and offset reset. |
| UX-16 · built · after 15 | Next requires evidence of more rows. Click sorts, Shift adds a term, Ctrl clears. Server order appends missing primary keys. Local order is per result with source-order tie-breaks and reset. Headers show precedence and explain scope. | E10; 0/99/100/101/200 rows, repeated sort values, byte-short page, duplicate column labels, large exact decimals. Never skip unretained rows. |
| UX-17 · built · after 10 | Searchable Columns picker supports jump, hide, restore and key freeze. Headers and virtual rows share physical column identities. Keyboard movement and copy follow visible order. Block writes across hidden or reordered gaps. | E15; 74 columns, End, inspect `attribute_72`, see key and selected value; resize and copy exact JSON/hex. |
| UX-18 · built · after 03 | Ctrl+C/V and context menu operate on the selection. Drag with edge scrolling, headered TSV, CSV, JSON and Markdown. Preview rectangular paste before staging. | E03; quoted newline, NULL vs empty, duplicate headers, off-screen rectangle, oversize refusal and editor clipboard ownership. |
| UX-19 · built · after 04, 06 | Adjacent Review shows target, key, original/staged values, SQL, Undo, Jump and transaction effect. Compare with current values after rollback and explicitly start a fresh edit. | E08; [two-connection rollback and review](../crates/rowboat/editor-tests/pass13_results.rs). Only explicit Apply writes. |
| UX-20 · built · after 05, 15 | Selection and All matching export. Preserve typed filters and ordering beyond page boundaries. Show original vs staged, destination and whether SQL will run. | E06; [four file scopes](../crates/rowboat/editor-tests/pass13_results.rs), [three engines](../crates/rowboat-services/tests/matching_export.rs). No eager count query. |
| UX-21 · built · after 02 | Pick any streamed result or affected count beside the chevrons. Show SQL errors with the tab, separate retention from incomplete execution, and distinguish cancellation, timeout, cleanup and session verification. Hover for scope and first-row timing. | E12/E14; [mixed results, keyboard picker, empty output, deadlines and document status](../crates/rowboat/editor-tests/startup_execution.rs). [A completed write survives later cancellation](../crates/rowboat/editor-tests/pass13_results.rs). |
| UX-22 · built · after 13 | Pin beside results. Choose named Before/After snapshots and auto-map unambiguous keys. Show provenance and partial coverage in comparisons. | Compare two pages vs two complete results, ambiguous aliases, NULL/duplicate keys and close during worker cancellation. Never infer global deletion from a page. |
| UX-23 · built · after 07, 13 | Clean bound documents close quietly; modified, stale saved and nonempty unbound drafts prompt. History defaults to the workspace connection, honors explicit All while open and shares editor highlighting with Saved. | [Document identity and close](../crates/rowboat/editor-tests/pass22_library.rs), [cross-connection History](../crates/rowboat/editor-tests/pass19_navigation.rs). Open and Reopen never submit SQL. |
| UX-24 · built · after 11, 13 | Restore table tabs, active Data/Structure view, SQL carets, order, column and pane layouts offline. Check the target and object after explicit connection. Restore saved filters by ID. Ctrl+Shift+T reopens a closed tab in this workspace. | [Restart and reconnect](../crates/rowboat/editor-tests/workspace_restore.rs): fresh rows on three engines, missing filter, renamed profile and column, dropped table, different database, no draft replay or temporary filter values. [Legacy sessions](../crates/rowboat/src/session.rs). |
| UX-25 · built · after 11 | Verify the SQL destination before Run; load Explorer separately on the same session. Retry catalog discovery independently. | [5 vs 5,000 tables, 10,001-table overflow and stale replies](ux/README.md#connection-and-execution-checks). Check workspace, session, request and actual context. |

## P2 · deeper workflows

| ID · after | Acceptance test |
| --- | --- |
| UX-30 · built · 02, 04 | [Named fields, explicit NULL and raw mode](../crates/rowboat/editor-tests/pass22_execution.rs) preserve run scope and editing intent. Selection formatting, line comments and definition jump respect native editing. Keep parameter values out of recovery and History, including errors. |
| UX-31 · built · 12, 13 | Editor/plan → Structure → Back reads visible metadata only. Search columns, keys and indexes. Incomplete definitions and executing ANALYZE are labeled. [Alias, CTE and ambiguity cases](../crates/rowboat-services/tests/definition_references.rs). |
| UX-32 · 19 | Duplicate row and FK lookup with explicit defaults, generated-column exclusion and reviewed multi-row insert/delete. Verify generated/composite keys and unsupported defaults. |
| UX-33 · 20 | Map import headers, preview typed values and point to exact failing row/field. Preserve full-tail validation, fingerprints, owned transaction and rollback tests. |
| UX-34 · built · 06, 12 | [Schema comparison](../crates/rowboat/src/live_diff_ui.rs) rechecks both endpoints and reports stopped steps, rollback, implicit commits and refresh failures. [Permissions](../crates/rowboat/src/access_ui.rs) require current, known evidence for the selected change. Exercised stale reviews, rollback and partial changes against disposable PostgreSQL and MySQL. |
| UX-35 · built · 10, 21 | Workspace Jobs and redacted diagnostics, page/byte progress, cancellation with cleanup, independent CLI/agent session disclosure and optional AI context review. [Podman clients](../crates/rowboat-services/tests/podman_roundtrip.rs) and [SQLite worker](../crates/rowboat-services/tests/pass14_sqlite_backup.rs). |
| UX-36 · partial · 10 | [Commands and shortcuts](DAILY-DRIVER.md#quick-open-and-the-command-palette) include backup, restore and editor tools. Workspace count and activity are labeled. Menus scale and focus has a visible outline. [Linux checks](TESTING.md#headless-gui-regressions) covered 16 px text, two offline workspaces, AT-SPI labels and menu state, and reduced motion. Remaining: end-to-end screen-reader walkthroughs on Linux and macOS, plus macOS text scaling and motion checks. |

## Competitive benchmark

Use the [linked first-party workflows](UX-AUDIT.md#where-competing-workflows-win)
as task baselines. On matching fixtures, record success, input count, forced
context switches, extra queries and mistakes before comparing timings.

- **TablePlus:** qualified Open Anything, preview/keep two objects, run the middle
  statement, quick-filter a cell, follow an FK and come back. Match directness;
  require better preservation of staged work and provenance.
- **Beekeeper Studio / Postico:** select, navigate, copy and stage by keyboard.
  No stale clipboard or command that silently targets another pane.
- **DataGrip:** hand a teammate a headered rectangle or all matching rows.
  Require explicit counts/scope and an independently verified file.
- **Rune:** compare a quiet idle frame, discoverable shortcuts and an adjacent
  diff at the same window size. The SQL, data and transaction state remain the
  visual priorities.

No head-to-head speed ranking has been measured. The differentiator to test
is completing the entire invoice investigation and returning to the original
cell with the evidence intact.
