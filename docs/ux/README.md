# Workbench field notes

[Audit and design](../UX-AUDIT.md) · [Implementation backlog](../UX-BACKLOG.md)

**2026-12-11 · Linux / native Wayland · checkout `976ffc2` plus local work in
progress.** This is a snapshot of the working tree, including changes in
`app.rs`, `session.rs` and `view.rs`, not a claim about the published binary.
Rowboat ran from `target/debug` in a private headless Sway session. Tests used
real pointer/keyboard input, a private clipboard, screenshots, isolated history
and independent `rowboatctl` queries. No existing connection, profile, keyring
entry or user database was used. The two server containers were removed.

**Reading the evidence:** [E01–E15](#native-runs) record the historical baseline,
including the `current-*.png` captures. Code paths explain the observations or
identify additional risks; they are not extra live tests. The approved
[SQL](proposed-sql.png) and [table](proposed-table.png) studies are static
references. `native-*.png` shows the implemented design.
No timing comparison was made against other products. Debug build, synthetic
input and a software compositor are inappropriate for latency claims.

## Redesigned workbench

The second pass used a fresh copy of the SQLite fixture below (`studio.db`),
an isolated Shop Dev profile, a tab called **Invoice check** containing Q and
the default grid sizes. It used the same private Wayland setup as the baseline.

| Task | Native result |
| --- | --- |
| Run Q with the explorer open | [Rowboat Dark, 1280×800](native-sql.png): four lines of SQL, 16 complete rows. [960×640](native-compact.png): four lines and 11 rows. The baseline showed 3 and 0 rows respectively. Resizing to 1440×940 exposed more rows. |
| Check execution and copy | After running Q once, Ctrl+Enter on a result cell and on a table cell left exactly one execution in private history. Ctrl+C copied `open`; F6 and rectangle selection copied `1\t2\n2\t1` (escapes shown). |
| Find an answer | [Find `open`](native-find.png) showed 33 of 100 retained rows. Escape restored 100. A separate `SELECT 42 AS answer;` tab showed 42 independently. |
| Inspect `details` on row 3 | End and Inspect kept the selected cell and JSON field visible [side by side](native-inspect.png) and [after resizing to 960×640](native-inspect-compact.png). The [74-column regression](../../crates/rowboat/editor-tests/pass13_keyboard.rs) exercises both docks with a wider grid. |
| Filter and follow a relationship | Right-click `open` → [Filter by this value](native-filter.png). The predicate appeared above the grid; first id 3. The operator picker offered `IS NULL`. The customer arrow reached id 2, Moss & Co, `hello@example.org`. |
| Stage and review | Edit invoice 3 from `open` to `draft` and press Ctrl+Enter in the cell editor. [Rowboat Light, 1280×800](native-table.png): 21 complete rows alongside Review. [960×640](native-review-compact.png): the selected cell, Undo and Apply remained visible. Switching documents and returning to Review kept the draft. |
| Verify the write | An independent read before Apply returned `open`, 150 matches. Undo, restage and Apply once. [After Apply](native-applied.png) the first visible id was 6; an independent read returned `draft` for id 3 and 149 matches. |
| Compare typography | [Appearance and type preview](native-typography.png). The refreshed native captures use bundled Inter and JetBrains Mono derivatives and grayscale rendering. The SVG studies used Inter and JetBrainsMono NF. The desktop test also switched to the system UI at 15 px and local JetBrainsMono Nerd Font, verified the saved names, then reset both families and sizes. History stayed at one execution. |

The original PostgreSQL and MySQL observations in E01–E15 are from the
baseline. The redesigned main screens were exercised with SQLite on Linux. See the
[release scorecard](../UX-BACKLOG.md#release-scorecard) for follow-up cases.

## Investigation workflow checks

**12 December 2026 · `vnext`, `5aa09b8` plus local changes.** These are
automated GPUI and database checks. The native screenshots above predate this
pass. All database operations used temporary SQLite files or disposable local
PostgreSQL 18 and MySQL 8.4 containers.

- [Grid and dialogs](../../crates/rowboat/editor-tests/pass13_results.rs):
  simulated pointer drag across a hidden column, then held at the lower edge
  until the selection exceeded one viewport. A two-row paste with a quoted
  newline and SQL NULL left the batch empty until confirmation. Exported CSV
  files distinguished the visible staged selection, the two original loaded
  rows, three ordered matches, and the entire four-row table.
- [Matching export](../../crates/rowboat-services/tests/matching_export.rs):
  with page size two and offset two, a quoted text value, NULL, stacked
  filters and tied sort values, the page contained keys `3, 7` and the file
  contained `6, 1, 3, 7, 4` on all three engines.
- [Conflicting edit](../../crates/rowboat/editor-tests/pass13_results.rs):
  two rows shared one part of a composite primary key. An independent writer
  changed the second row. Apply rolled back the first edit, opened the second
  row for comparison, and **Edit fresh row** used the independent writer’s
  value. Neither draft was replayed.
- [Snapshot comparisons](../../crates/rowboat/editor-tests/item3_result_tests.rs)
  exercised exact comparison, naming, source capture and narrow layouts.
  [Mapping cases](../../crates/rowboat/src/result_compare_ui.rs) cover reordered
  columns, partial composite keys, ambiguous aliases and NULL/duplicate IDs.
- [Offline restart](../../crates/rowboat/editor-tests/workspace_restore.rs):
  saved a SQLite workspace through the session store and mounted it in a fresh
  shell. A second connection inserted key `4` while it was closed. No rows or
  edit target appeared offline. Explicit connection returned `4, 3, 1` with
  the saved filter and ordering. A `DELETE` draft remained idle. Structure
  loaded metadata only. The inspector divider moved from 198 to 226 px.
- Replacement of the SQLite file at the same path, a changed destination and
  a missing table all blocked loading. Missing and temporary filters paused
  before any unfiltered read. Renaming a column required explicit acceptance
  of the reset layout. Switching to SQL mid-check kept the editor active.
  With PostgreSQL and MySQL, connecting on SQL left the qualified `line items`
  tab unloaded until selected; it then showed both the original and new row.
- Ctrl+W and Ctrl+Shift+T closed and reopened table tabs. Undo also restored
  SQL text, caret and [saved-query binding](../../crates/rowboat/editor-tests/pass22_library.rs).
  Another workspace had no access to the closed tab; staged changes blocked
  both table close and reopen.

## Connection and execution checks

**12 December 2026 · `vnext`, `deb1fe6` plus local changes.** A private Linux
Wayland session at 960×640 used fresh state directories and temporary SQLite
files. The [first launch](native-first-launch.png) offered four starting points.
With a [missing file](native-missing-file.png), the SQL stayed in the editor,
the path remained absent and history stayed empty. On a different fixture a
four-statement script failed on the last statement. Clicking the
[result picker](native-result-picker.png) and pressing Home, Down, Enter selected
the [empty second result](native-empty-result.png) with the error still visible.
History contained exactly one execution. The native file chooser and credential
prompts were not exercised in this session.

The following [headless GPUI regressions](../../crates/rowboat/editor-tests/startup_execution.rs)
used temporary SQLite files and disposable PostgreSQL 18 and MySQL 8.4 servers.

| SQLite probe | Open handle | Catalog read | Connect → editor input | Connect → first row |
| --- | ---: | ---: | ---: | ---: |
| 5 tables, before | 0.14 ms | 0.47 ms | 123 ms | 143 ms |
| 5 tables, after | 0.19 ms | 0.43 ms | 115 ms | 133 ms |
| 5,000 tables, before | 0.72 ms | 28.70 ms | 658 ms | 757 ms |
| 5,000 tables, after | 0.87 ms | 30.81 ms | 109 ms | 128 ms |

The [probe](../TESTING.md#headless-gui-regressions) seeds a file, reopens it
and times one complete catalog read. The last two columns use a separate
workbench connection, simulated input of `SELECT 42` and the first retained
row in the UI model. These are individual debug runs, not time to first paint
or a latency guarantee. Other 5,000-table runs after the change measured
109–123 ms to input and 173–189 ms to the first row. The catalog still takes
about 30 ms to read; the editor no longer waits for the whole Explorer.

- [First launch](../../crates/rowboat/editor-tests/pass20_connections.rs):
  at 960×640 the file and URL buttons opened the relevant input. The picker
  suggested `accounts`; typing a path with two existing name collisions gave
  `accounts (3)`. A custom name survived a path change.
- A missing read-only SQLite file stayed missing. Locating another file left
  the saved profile, draft and caret intact. An independent read found the
  original row. A late Explorer reply from a replaced session was ignored.
  At 10,001 tables, SQL still returned `734`. Removing one fixture table and
  retrying Explorer loaded 10,000 names on the same connection without rerunning SQL.
- Both servers rejected a bad password, accepted the session-only replacement,
  reported a statement timeout, then returned `42`. In a failed PostgreSQL
  transaction, the division-by-zero diagnostic remained visible, Run was
  blocked without adding history, and Rollback restored availability.
- A SQLite script returned four completed results before a missing-table
  error. The keyboard menu reached both an empty result and two retained rows
  out of three. In another script, selecting the second result during streaming
  kept it selected through cleanup and session verification. A completed write
  remained visible after [cancelling a later statement](../../crates/rowboat/editor-tests/pass13_results.rs).

## Dialogs and menus

**11 December 2026 · `vnext`, `33cc8d4` plus local changes.**
This pass used the same private Linux display and fictional SQLite data, plus
new disposable PostgreSQL 18 containers. Captures are native debug builds at
1280×800 or 960×640. See the [full inventory](../UX-AUDIT.md#dialog-and-menu-audit).

| Task | Observed result |
| --- | --- |
| Change an appearance draft | [Preferences](native-preferences.png) keeps navigation and Save visible. Choose a different palette, then cancel. At 960×640, [search fonts for `jet`](native-font-search.png); Escape dismisses the list first. [Search shortcuts for `query`](native-shortcuts.png) leaves three commands. |
| Move between SQL and its tools | [SQL actions](native-sql-menu.png) group editing, parameters, plans and files. Open parameters, a plan and AI settings; dismiss without submitting a request. In [SQL templates](native-templates.png), save `Invoice status` with trigger `inv`, open Delete and press Escape. The saved entry remains. |
| Navigate from a cell | Right-click invoice 3's `open` cell for the [context menu](native-context-menu.png). [Related rows](native-related.png) shows both directions. Inspect the diagram, then return to the table. |
| Build a predicate | In the [column menu](native-filter-choices.png) use arrows and Enter to select `status`. Check the operator and type lists, enter `open`, Apply. First visible IDs: 3, 6, 9. |
| Prepare a row or table | Typing `draft` in [Insert row](native-insert.png) includes only `status`. Create `invoice_notes` in the designer and inspect [generated SQL](native-table-design.png). Cancel before applying. |
| Inspect scope and target | [New connection](native-connection.png) has fixed Test/Save actions. Switch engines and check default naming. [SQLite File tools](native-file-tools.png) opens Backup, Restore and detached recovery. Escape from Backup returns to Tools. Inspect import and full-table export without submitting either. |
| Inspect permissions | Choose `reporting` by keyboard, inspect `public.invoices`, then [Review revoke](native-permission-review.png) for SELECT. Escape before Apply. An independent read still reported SELECT granted. |
| Compare two live sessions | From Shop QA compare Shop Dev / `billing` → Shop QA / `public`. The [review](native-schema-compare.png) detected two differences and a destination metadata blocker, with zero executable statements. Both targets remained visible at 960×640. Independent read: destination still had two columns. |

For the last two tasks, point two **isolated** profiles at one fresh loopback
`shop` database. Give `public.invoices` an integer primary key `id` and text
`status`; add `total int` only to `billing.invoices`. Create a `reporting`
role with USAGE on `public` and SELECT on `public.invoices`. The grant is
intentional: it exercises the unsupported destination metadata path. Stop and
remove the container after checking both outcomes.

The Explorer run used separate PostgreSQL schemas with 23 and 212 tables.
Wheel, thumb drag, Home/End, filtering and paging left the selectors and
footer clear at 960×640. These checks do not establish full MySQL or macOS
visual parity, keyboard-only coverage, or accessibility conformance. The
server walkthrough stopped at review; the SQLite backup/restore worker and
staging semantics have separate [regressions](../TESTING.md).

## Table investigations

**11 December 2026 · `vnext`, `3f9dbd7` plus local changes.** In a private
Wayland session, Northstar Dev used the SQLite fixture below plus `wide_orders`
with an integer primary key and 73 text fields (`attribute_00`–`attribute_72`).

- Alt+Enter in Quick Open and Alt-click in Explorer reused one preview. Pinning
  kept the tab. Switching away and back restored hidden columns and scroll.
- Starting at `invoice_items`, follow the invoice and then the customer.
  Alt+Left twice returned to the source cell; Alt+Right revisited the invoice.
- On `invoices`, click `status`, Shift-click `total_cents`, then Ctrl-click
  to clear. The order indicators showed two priorities, then disappeared.
  Right-clicking a header and typing `hide memo` worked without a focus click.
- [Frozen key and docked inspector at 960×640](native-wide.png): End reached
  `attribute_72` with id 3 visible. The private clipboard held the complete
  JSON value in quoted TSV. The selection stayed visible at 1280×800 with
  the inspector on the right.

The [editor tests](../../crates/rowboat/editor-tests/pass13_results.rs) also
cover a changed or deleted source row, attached SQLite schemas, and a failed
recovery write before Apply. On disposable PostgreSQL, the [lost reply test](../../crates/rowboat-core/tests/apply_outcome.rs)
withheld COMMIT confirmation: Rowboat reported an unknown outcome while an
independent session observed the committed row.

## Repeat the tasks safely

Use an empty temporary home, fresh `ROWBOAT_DATA_DIR` **per engine**, a private
session bus and display, and only the checkout binaries. Seed with explicit
`rowboatctl --database-file <new-temporary-file> --create query --file …` or
`rowboatctl --url <verified-loopback-fixture-url> query --file …`. Create
profiles only inside those fresh directories. Verify the temporary path or
container identity and random loopback port before each test. Never select a
profile from a normal installation. Query history and recovery contain SQL and
cell values; retain only fictional captures. These are fixture recipes, not
commands to run against an existing database.

**SQLite — Shop Dev / shop.db**, plus a read-only Shop QA profile pointing at
the same disposable file. Default type sizes, Catppuccin, 100 rows/page.

```sql
CREATE TABLE customers (id INTEGER PRIMARY KEY, name TEXT, email TEXT);
CREATE TABLE invoices (id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id),
  status TEXT, total_cents INTEGER, memo TEXT, details TEXT);
CREATE TABLE invoice_items (id INTEGER PRIMARY KEY, invoice_id INTEGER REFERENCES invoices(id));
CREATE VIEW open_invoices AS SELECT * FROM invoices WHERE status='open';
INSERT INTO customers VALUES (1,'Cedarbrook','billing@example.org'),(2,'Moss & Co','hello@example.org');
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i < 450)
INSERT INTO invoices SELECT i, i%2+1, CASE WHEN i%3=0 THEN 'open' ELSE 'paid' END,
  1000+i, CASE WHEN i%3=0 THEN '' WHEN i%3=1 THEN NULL ELSE 'Fictional demo' END,
  '{"tags":["shop","billing"]}' FROM n;
INSERT INTO invoice_items VALUES(1,1),(2,1);
```

The reference query **Q** (four lines):

```sql
SELECT id, customer_id, status, total_cents, memo, details
FROM invoices
ORDER BY id
LIMIT 100;
```

**PostgreSQL 18.6** and **MySQL 8.4.11** ran in separate disposable rootless
Podman containers with random `127.0.0.1` port mappings, database `shop`. The
test accounts were the PostgreSQL container's initial role and an ordinary
MySQL database user without global `PROCESS`. Reproduce the exact schema with:

| Engine | Fixture |
| --- | --- |
| PostgreSQL | Create `billing` and `archive`. Give `public.invoices` and `billing.invoices` columns `id INT PRIMARY KEY, status TEXT`. Insert `(20,'open')` in public, `(10,'paid')` in billing. Create empty `archive.invoices(id INT PRIMARY KEY)`. Create 210 empty public tables `invoice_000` through `invoice_209`, each with `id INT PRIMARY KEY`. Start in `public`. |
| MySQL | `invoices(id INT PRIMARY KEY, amount DECIMAL(16,3), …)` followed by 72 nullable `VARCHAR(30)` columns named `attribute_01` through `attribute_72`. Set `(id,amount,attribute_72)` to `(1,996.195,'review')` and `(2,1267.830,'paid')`. |

## Native runs

**Before the redesign.** Run E01 in a blank state. E02–E08 use the SQLite state in order. The only
deliberate competing write is E08 on the fixture. The 150-match baseline
is **before** E08. E09–E10 reuse that fixture. E11–E15 use the server fixtures.

| ID | Action and observed result | Evidence |
| --- | --- | --- |
| E01 | Fresh launch → Connections → New connection → SQLite. File open/create/read-only controls appear, but the default name is **Local PostgreSQL** and the URL prompt still asks for PostgreSQL/MySQL. There are two close crosses. | [File form](new-file.png) |
| E02 | Open Shop Dev and run Q. At 1280×800, editor starts around y=239, header y=575 and data y=619. Only **3** complete rows of 100 fit before the bottom controls. Resize to 960×640: **0**. Resize to 1440×940: **6**. Count only fully readable records, with the original split, explorer open, no inspector. The divider can be moved; this is the first impression. | [1280](current-sql.png) · [960](minimum.png) |
| E03 | On Q press F6, Shift+Right, Shift+Down. Seed the private clipboard with `sentinel`. Ctrl+C leaves it unchanged; Ctrl+Shift+C produces `1\t2\n2\t1` (escapes shown). The rectangle is real and copyable. | `preferences.rs::default_shortcuts`, `grid_ui.rs::copy_grid` |
| E04 | Type `open` in Q's **Filter displayed results**, Ctrl+T, type `SELECT 42 AS answer;`, Ctrl+Enter. The new grid is empty. It still says `open`, `0 shown · 1 rows` and `Finished · 1 rows`. | [Leaked search](filter-leak.png) |
| E05 | Open `invoices`, F6, Ctrl+Enter. The prior `SELECT 42` appears a second time in isolated history. Stronger control: replace the SQL with **unexecuted** `SELECT 734 AS hidden_draft;`, switch to invoices, single-click a data cell, press Ctrl+Enter. The app switches to SQL and returns **734**. New history entry, one row. This was not an inline editor. | [Before / after with middle of editor cropped](hidden-run.png) |
| E06 | Table → Filter → + Condition → replace `id` with `status` → enter `open` → Apply. Independent count: **450 total, 150 matching, first id 3**. Grid retains 100, says “Filter active”, “Filtered rows” and warns about retention; no predicate shown. Transfer → Stream all → CSV shows unfiltered `SELECT * FROM "main"."invoices"` and explains the scope. Dismissed before file selection. No export was executed. | [Builder](filter.png) · [Grid](current-table.png) · [Export dialog](export.png) |
| E07 | Select id 3's customer cell. Selection → Related rows → Open parent. `customers` is filtered to id 2; F6, End, copy returns `hello@example.org`. Return to origin restores the filtered invoices. A real round trip; test a second hop when implementing navigation history. | `relationships_ui.rs::navigate_relationship`, `return_relationship_origin` |
| E08 | Double-click id 3's status, type `draft`, Ctrl+Enter **inside the editor** stages, then Review. From a separate fixture CLI session set `status='sent'` only where id=3 and status=`open`; verify one row. Apply in GUI. Original-value check **prevents overwrite**; independent read returns `sent`. Review now says zero changes, a toast says rolled back and offers Reconnect, footer asks for reconciliation. | [Staged](staged.png) · [Conflict](conflict.png) |
| E09 | Keep drafts & close; relaunch with the same temporary data dir and no startup flags. Two SQL tabs restored offline, no result rows, one detached batch. Click **Connect workspace**. No replay: same four SQLite history entries, in order Q, 42, 42, 734. Recovery shows `ApplyStarted`, a UUID, disabled Validate and a JSON copy route. | [Restored](restore.png) · [Recovery](recovery.png) |
| E10 | Before reconnecting in E09, add a view `exact_page` on the disposable file selecting `id,status,memo` from invoices where `id<=100`; verify count 100. Open it after reconnect. Page 1 enables Next. Clicking it produces an empty page 2. | [Two footer crops](end-page.png) |
| E11 | PostgreSQL with 211 public relations: Ctrl+P → `billing.invoices` reports no matching commands or objects. `invoices` opens the public table. Qualified SQL against billing succeeds (E12). This tests search scope, not permissions. | [Search](search.png) |
| E12 | In a new tab put `SELECT 1 AS first;`, `SELECT * FROM billing.invoices;`, `SELECT 3 AS last;` on separate lines. Caret on line 2 → Run current: one entry for the billing SELECT, one row. With no selection, Ctrl+Enter records **all three** statements and three result sets; the first is selected with previous/next arrows. | [First of three](results.png) |
| E13 | Type `SELECT 71 AS pending;` without executing. Ctrl+P, **no search or arrow key**, Enter. History records the SELECT and one row. Run is the initial highlighted command in an idle, connected query editor. | [Initial highlight](empty-search.png) |
| E14 | Run `SELECT * FROM billing.invoices WHERE mistyped = 10;`. Dismiss toast, Go to error, Ctrl+Enter. History records just **`m`**, failed. Separately, run `SELECT 11 AS ready; SELECT pg_sleep(12);` to completion. Begin shows TX plus Commit/Rollback, but bottom status refers to the previously browsed `public.invoices`. Roll back. Repeat batch and click Cancel while waiting. The UI says “Query cancelled” under “Unable to complete operation”, offers Reconnect, shows “Run a query to see results”; history marks it Failed. No claim that a partial result had been delivered. | [Error](error.png) · [Selection / history crops](error-selection.png) · [Transaction](transaction.png) · [Cancel](cancel.png) |
| E15 | MySQL: F6 → End on row 1 reaches column 74 and copy gives `review`. Open Inspect record: page 1/5 starts at id, the selected column is now offscreen. In SQL, run `SELECT id, amount FROM invoices WHERE id = 1;`, change only `1` to `2` without running. Grid still shows id 1. **Run again for editing** records an *attempt* for id 2, loses the previous grid and reports `PROCESS` twice. Source capture failed; history is **not proof** that the second SELECT ran. | [Inspector](inspector.png) · [Before / error crops](edit-source.png) |

## What this exercise did and did not establish

- Tested keyboard and pointer paths on Linux; measured geometry, database answers
  and history, not human completion times. No macOS, screen-reader, high-DPI,
  production-network, multi-monitor or live competitor performance claim.
- Local checks at the audit baseline: `mise run build`, `mise run fmt`,
  `mise run check`, `mise run test` (539 passed, 204 ignored), plus the separate
  locked editor test manifest (281 passed, 35 ignored). Passing tests coexist
  with E04/E05/E13/E14; test actual dispatch and outcomes as well as callbacks.
- At baseline, source-only areas included save/overwrite mechanics, advanced schema and admin
  tools, large transfers, pin comparison, AI context, accessibility semantics
  and hot paths. No live agent, real credentials, permission changes, restore,
  remote endpoint or destructive server test was needed.
- Inspected the installed OpenCode Rune desktop build (`0.0.0-dev-557`) with
  temporary app state on the private display. Used home, search, new session,
  model chooser, preferences, shortcuts and appearance; no agent request.
  SQL-client comparisons use the linked first-party documentation in the audit.
