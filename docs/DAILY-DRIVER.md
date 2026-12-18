# Daily-driver tools

This guide describes implemented APIs and command workflows. Platform status,
limits and test procedures are in [FEATURES.md](FEATURES.md) and [TESTING.md](TESTING.md).

## Native workflow entry points

### Quick Open and the Command Palette

- **Ctrl+P** finds open SQL tabs, tables and views across accessible schemas,
  saved queries, connections and snippets. Try a qualified name like
  `billing.invoices` or a few letters like `invcs`. Saved queries also match
  folder names and SQL text. Opening one brings it up for review.
  Quick Open loads names on demand, then searches locally. It includes PostgreSQL
  schemas in this database, visible MySQL databases and attached SQLite files.
  Choosing a qualified table leaves the SQL database and Explorer scope alone.
  **Current scope only** means broader discovery is unavailable (for example,
  in a transaction or above the 10,000-name limit). Refresh the catalog to reindex.
- **Ctrl+Shift+P** opens commands. You can also start with `>` in Quick Open.
  In SQL, place the cursor on a table or alias and search `structure` for
  **Go to table definition…**. Search `comment` to toggle line comments or
  `fmt` to format the selection or whole buffer. Try `query plan` for
  **Explain query** or `split` for **Toggle split editors**.
  Rows show current shortcuts and explain why
  unavailable actions are disabled. Recent commands rise to the top of an
  empty search during this app session.
- **↑/↓** and **Home/End** move between available items. Press **Enter** to
  choose. In a picker, **Escape** or **Backspace** in an empty field returns
  to the previous search. Escape again closes it and restores focus.
- **Switch workspace…** (`ws`) focuses a retained workspace, including one
  in a separate window. Offline workspaces stay offline. Use **Quick Open**
  for a saved connection that isn't open yet.
- **Open table…** uses the same cross-schema index. **Export results…**
  offers selection, loaded and streaming scopes. **Change theme…** opens a preview in
  Preferences; choose **Save changes** to apply it.
- Search for `run` to see the current scope. **Run selection** uses the
  highlighted SQL, **Run current statement** uses the caret, and **Run all**
  submits the entire editor. An empty search never arms Run. **Ctrl+Enter**
  in the search field doesn't choose an action or submit SQL.

### SQL, results and exploration

- **Ctrl+Enter** in SQL and the primary Run button execute the selected text
  or, without a selection, the statement under the caret. The gutter marks the
  scope; hover Run for its exact range. Ctrl+Enter on a grid cell does not run SQL.
  Use the arrow beside Run for **Run all** (the entire buffer), explicit Selection or Current,
  and **Select current statement**. Startup `--connection … --query …` runs the
  whole supplied file on a successful initial connection if that draft is still
  active and unchanged. A failed connection cancels that automatic run.
  Current uses a dialect-aware local boundary service with no database
  preflight. Ambiguous quoting, unsupported stored-program grammar and client
  directives produce an explanation rather than expanding execution scope.
- **Go to error** moves the caret without selecting text at a reliable PostgreSQL
  source position when the editor still matches the executed SQL. Parameter substitution or unavailable engine
  coordinates preserve the error message without guessing a location. Current
  understands PostgreSQL dollar quotes and SQLite trigger bodies; MySQL stored
  program definitions require an explicit complete selection without DELIMITER.
- **Save** writes the current file or saves a named query. It never applies
  database edits. **Save query as…** creates a separate copy. **Saved queries** supports Rename, folders,
  optional connection associations and SQL/name/folder search. Associations are
  descriptive; opening a saved copy does not connect or execute it. To remove
  a copy, choose **Delete → Delete saved query**. Open SQL drafts stay open.
- **History** starts on the current workspace’s connection, including when
  offline. Choose **All connections** for a cross-connection search. That choice
  lasts until you leave History. History and Saved queries show syntax-colored
  SQL excerpts (three lines, up to 240 characters). Filter up to 1,000 retained
  executions by connection, success/failure and inclusive UTC dates. Hover a UTC timestamp for the
  full recorded time. Open loads SQL for review in its
  original connection workspace. **Delete matches…** shows the number to delete
  before confirmation. With no filters this includes all connections. If the
  filters or shared state change, review the matches again.
- **Open SQL file**, **Save file**, and **Save file as…** retain a real file path
  and modified/saved state. Save checks the opened file's fingerprint before
  replacement; external changes preserve both the external file and editor draft.
  Save As requires a new destination. Closing an unchanged file checks the
  copy on disk. If the file changed, disappeared or cannot be read, Rowboat
  asks before discarding your copy. Session recovery retains document identity
  and baselines without rereading files or running SQL on restart.
- **Query parameters…** shows a field for each distinct `:name` in the execution
  scope. Pick Text, Number, Boolean, Empty text or SQL NULL. Number and Boolean
  validate JSON input; as in raw mode, non-NULL values expand as escaped text
  literals. Use **Raw JSON** for multiline values or more than 64 names.
  **Done** keeps the values in memory for this tab. Escape discards the draft.
  The Run button names the original scope and preserves editing intent. History
  stores the SQL template and omits server error details after substitution.
  Literals typed directly into SQL are part of that template.
- **Ctrl+Shift+F** formats the selection, or the whole buffer without a
  selection. **Ctrl+/** toggles comments on the current or selected lines.
  The selection includes the new comment markers. Toggle again to restore
  the original selection. Both commands support Undo. Change these shortcuts
  in Preferences.
- **Ctrl+F12** on a `FROM`/`JOIN` table or alias opens **Structure**. In
  **Explain query…**, use **Structure** to choose a captured SQL source.
  Search visible columns, keys and indexes, then use **Back** or Escape to
  return without loading rows or rerunning SQL. The initial plan is an estimate
  or SQLite strategy. **EXPLAIN ANALYZE · executes SQL** actually runs the
  captured statement on supported servers.
- **Pin result** retains an immutable database-result snapshot, including the
  captured run source and connection. Use **Name** to label a pin, then
  **Compare snapshots** to choose **Before** and **After**. Check the proposed
  columns and keys. Rowboat matches unique names and compatible types, preferring
  the complete primary key. Without key metadata, it can suggest a unique,
  non-NULL `id` present in both inputs. Override any mapping before comparing.
  Comparisons run locally and reject duplicate/NULL keys and incompatible types.
  Table pages and interrupted/limited results are partial: **Only before**
  means missing from the other snapshot, not necessarily deleted.
- Pins are memory-only, at most eight and 32 MiB per copy, within the workspace's
  configured shared result budget. Active results, pins and comparison work all
  count toward that budget. **Close comparison** releases its output; **Close pin**
  releases a snapshot after any cancelled worker finishes using it. Pinned values
  are read-only and exclude staged edits. Live database actions use the live view.
- Table **Diagram** opens its declared foreign-key neighborhood. Search the loaded
  catalog to add tables, select/expand neighbors, pan/zoom and open Data/Structure.
  Qualified names distinguish schemas; composite and self-referencing keys retain
  their column identities. The view is bounded to 24 tables/64 links. SQLite
  incoming discovery scans at most 32 other tables per expansion and labels partial
  metadata. Close cancels further work; an in-flight metadata read must drain.
  Reopen to refresh; diagram layout persistence/export are follow-up work.
- **Inspect record** opens a dockable whole-row panel beside the grid or below
  it in a narrow window. With no inspector search, it follows the selected column
  to its field page and brings the field and cell into view. Search fields and values,
  expand JSON objects/arrays, copy exact values or JSON Pointer paths, and use the
  existing cell/hex inspector for raw data. It follows live row or pinned-snapshot
  selection and labels staged table/query values separately from original data.
  JSON trees are bounded to 64 KiB, 32 levels and 512 nodes; incomplete previews
  are labeled and full original copying remains available. SQL NULL, JSON null,
  empty text, exact numbers and binary values retain their meaning.

### Workspaces and general controls

- Reopening Rowboat restores workspaces **offline**. Table tabs, the selected
  Data or Structure view, SQL drafts, carets, split panes and the preview slot
  return in place. The offline tab shows its qualified name and view settings.
- Choose **Connect workspace** when you're ready. Rowboat checks the destination,
  object and columns before loading the visible tab. **Data** opens a fresh
  first page with the saved order, widths, hidden columns, frozen keys and
  inspector. **Structure** loads metadata only. Other tabs wait until selected.
  No SQL draft or staged edit runs on restore.
- You can run SQL while **Loading Explorer…** is visible once the destination
  is verified. **Retry Explorer** reloads metadata without reconnecting or
  rerunning SQL. A failed connection offers [recovery actions](CONNECTIONS.md#native-connection-checks-and-recovery)
  next to the error. Locating a moved SQLite file keeps the saved path intact.
- Use **Save filter** followed by **Apply filter** to bring a filter back on
  restart. Rowboat remembers its ID, not a copy of the values. A temporary
  filter, missing saved filter or changed table pauses the tab. **Open without
  filter** loads the current table; changed columns also reset the old layout
  and sort. If the target differs or the object is missing, reconnect to the
  original target or close the tab. Other tabs remain usable.
- **Ctrl+W** closes the active tab. Unchanged files and current saved queries
  close quietly. A modified document (even one emptied by editing), a nonempty
  unbound draft or a stale saved copy asks before removing it from recovery.
  **Ctrl+Shift+T** or **Reopen closed tab** in the Command Palette restores the
  most recently closed tab in this workspace. Repeat to go further back.
  Undo keeps up to 24 tabs in memory, with an 8 MiB total limit. A tab larger
  than that limit is skipped. Closing the workspace clears its undo history.
- Drag the Explorer divider, editor dividers or the inside edge of the docked
  record inspector to resize. Sizes adapt to the available window space.
- Closing a **workspace or window** needs no confirmation when idle with no
  pending edits or transactions.
  SQL tabs recover automatically; this does not save a named query or write an SQL
  file. Closing never stages input or applies edits to the database.
- With pending row edits, **Keep drafts & close** stores recoverable edits locally;
  **Discard edits & close** removes their recovery records while keeping SQL.
  **Cancel** returns to your work. Unstaged form input and parameters cannot be
  recovered; their dialog explicitly warns before discarding them.
- Open transactions require confirmation and roll back on close. Busy operations
  and recovery failures remain guarded. **Close without saving**, when recovery
  is unavailable, can lose recent SQL/edits and leave older recovery records.
  See [FEATURES.md](FEATURES.md) for recovery limits.
- The top strip holds the current connection, table and SQL documents. The
  chevrons step between documents. The top-right **…** menu switches retained
  workspaces, compares schemas, moves windows and closes a workspace.
- Click the top-left target or Rowboat mark to manage profiles. **New workspace** opens this
  browser first: search, Open/Switch, Edit, New, confirmed Remove and Import/Export.
  **Save** edits a profile without connecting; cancelling leaves workspaces alone.
  **SQL draft workspace** is the explicit disconnected option. See `CONNECTIONS.md`.
- Open a table to keep it in the document strip. Selecting the same table
  returns to its tab. Switching tables re-reads the saved page with its filters
  and order, restores column layout, scroll and inspector, and checks the selected
  row before restoring focus. Up to 24 tables stay open in a session. Close the
  active tab with **×**. Apply or revert pending edits before changing tables.
- To look through several tables in one tab, **Alt-click** an Explorer table
  or press **Alt+Enter** on a Quick Open table. The eye marks the reusable
  preview. Click its pin to keep it. Opening normally, following a relationship
  or staging a change also keeps the preview.
- The count inside the **…** workspace menu includes offline workspaces.
  An exclamation mark indicates activity needing attention elsewhere.
- A SQL tab returns to retained SQL and results. **Saved queries** and **History** are separate local lists.
  **Save named query** keeps a local copy. Opening either kind of entry loads SQL for
  review without executing it; history retains the original connection owner.
  For reusable placeholders use **…** beside Save → **Snippet templates…**.
- **Tools** and **Preferences** remain visible at the bottom of the sidebar.
  Use **…** beside Tools for object definitions, metrics and staged-edit recovery.
  On SQLite, **Tools** opens **File tools** with table creation, backup, restore
  and staged-edit recovery. Preferences keeps **Cancel** and **Save changes**
  visible as you scroll. The section rail shrinks to icons in narrow dialogs.
- **Tools → Jobs** shows the current workspace’s session and its three most
  recent SQL, backup or restore outcomes. **Copy diagnostics** copies version,
  platform, engine, session state and up to 12 job summaries. It omits names,
  paths, SQL, values and error text. CLI and agent sessions are independent.
- Open **Back up…** or **Restore…** from Tools or the Command Palette. Check
  the target before confirming a restore. Progress shows SQLite pages or
  bytes transferred by the server client. **Cancel** requests a stop; wait
  for cleanup and inspect the target before retrying a restore. Bytes read
  don’t indicate committed changes, and cancellation can’t undo prior commits.
  Choosing a new file or retrying after a failed restore requires fresh target
  confirmation. Use a trusted, complete backup: the SQL preview shows only
  the first 64 KiB. See [SQLite backup and restore](SQLITE-TOOLS.md#consistent-backup-and-restore)
  for snapshot checks and same-file workspaces.
- Expand **Procedures**, **Functions**, **Triggers** or PostgreSQL **Sequences**
  beneath Tables/Views in the **Explorer**. These groups load
  on demand. Click a routine to inspect/copy its definition; this never calls it.
  **Find object** searches loaded groups, including routine signatures
  and trigger parent tables. While the field has focus, use ↑/↓ or Home/End
  to move through matches and Enter to open one. Scroll the object list with
  the wheel or drag its scrollbar. The database and schema pickers stay in place,
  as do the page arrows when there are more than 200 matches across groups.
  Reload a group or use the sidebar refresh button to pick up catalog changes.
- If an idle session dies, click the engine name in the status bar or
  **Reconnect…** in the error panel. The Connection menu and command palette offer
  the same action. Review the target/credentials and click **Reconnect** in the
  form; changes there apply only to this session, not saved profiles or the keyring.
  SQL and parameter drafts stay open and are never replayed. Finish a known active
  transaction first. If its outcome cannot be verified, explicitly acknowledge the
  warning and use **Replace session & reconnect**. Replacement waits for recovery
  storage to acknowledge preserved evidence; unavailable recovery storage blocks
  it. Staged edits become detached evidence and are not applied to the new session.
  Temporary objects and other session-local settings must be recreated manually.
- **Preferences → Appearance** offers Rowboat Light and Dark (default follows
  desktop light/dark), optional Omarchy following and 22 embedded palettes.
  Try **System**, **Light** or **Dark** directly, or open the palette menu.
  **Save changes** applies the preview across all windows and persists it;
  **Cancel** keeps the previous choice. See [THEMES.md](THEMES.md).

- Live work has a theme-accent wave while awaiting results and a compact sweeping
  rail during row delivery. Existing rows and Cancel remain usable; indicators
  disappear when work finishes or is cancelled. Reduced-motion settings use a
  static indicator. These are activity cues, not estimated percent complete.

SQLite backup/restore, streaming-import Apply and token-preserving SQL formatting
are described in [SQLITE-TOOLS.md](SQLITE-TOOLS.md).

- The time beside the result count measures SQL execution and fetching, including
  network reads. Hover the count for the captured scope, first result schema,
  first row batch when available, queue wait, source checks, streaming, cleanup
  and total time through transaction and database checks.
- **Cancel** requests a stop. Wait for **Cancelling…**, **Finishing query…**
  and **Verifying session…** to clear before running again. SQL errors stay with
  their tab. If session verification fails, check the transaction in the footer.
  For an aborted PostgreSQL transaction use **Rollback**. Otherwise use **Verify
  context** or **Reconnect…** as indicated.
- SQL completion appears **inline as you type identifiers or a qualified dot**.
  **Enter adds a newline** unless you deliberately choose with Up/Down first.
  Tab immediately inserts the best candidate; first Down selects the first item,
  after which Enter accepts it. Typing again resets that deliberate selection.
  Shift+Enter adds a newline; Escape dismisses; Ctrl+Space opens suggestions with
  the same passive behavior. Spaces, blank lines and bulk paste stay quiet.
  Exact names and shorter prefix matches rank first within relevant kinds.
  Ctrl+Enter executes the query and closes suggestions. Suggestions never execute
  the SQL buffer. **Query → Refresh SQL suggestions** refreshes cached metadata.
- Ordinary **Run** streams results without preparing edit-source metadata. Grid
  results initially support inspection/copy; this does not prevent intentionally
  running write SQL in a writable connection. Editing is an explicit separate run
  that captures a fresh snapshot. Use **…** beside Save → **Run for editing** to
  run the current SELECT or selection. **Grid: view only → Rerun this SELECT for
  editing** uses the original scope and requires the same editor text, parameters,
  range, connection, session and verified database/schema. It cannot substitute
  a newly typed query. If verification fails, the previous grid stays labeled
  read-only. Check the source, permissions and complete key before trying again.
  At compact widths use the editor menu.
- After an explicit editing run, supported single-base-table SELECT results with
  the complete primary key can be edited: double-click a cell or use **…** beside
  Export → **Edit row**, stage, then **Review → Apply**. Query Review displays the generated
  UPDATE and key/original predicates immediately. Aliases map to real source
  columns. Apply does not rerun SQL; results become stale until explicitly refreshed.
- A query-result notice explains unsupported editing (missing keys, joins,
  expressions, caller transactions or unavailable source metadata). MySQL source
  identity metadata may require PROCESS privilege. Query-origin editing supports
  updates, not inserts/deletes. Saved query-edit recovery is evidence-only because
  execution proof is not persisted; it cannot silently become table recovery.
- Click a **row number** to select the whole row; Shift-click another row number
  to extend across rows. With grid focus, **Shift+Space** selects the row and
  **Shift+Up/Down** extends. Use **Ctrl+C** to copy it.
  Clicking an ordinary cell returns to cell selection.
- The explorer's **Database** picker on MySQL changes the actual SQL database.
  **Open database in new workspace** creates a separate connection/profile using
  the current credentials in memory. Existing workspaces keep their sessions.
  In-session switches do not overwrite the original profile's saved default DB.
- PostgreSQL's **Schema** picker filters explorer objects within the connected
  database; it does not change SQL `search_path`. Both pickers include accessible
  empty contexts. Hover the result count for timing and captured run context.
- Drag the horizontal editor/results divider to give SQL or data more room.
  Layout is retained while the workspace is open, including moves between windows.
- Use **…** beside Save for query actions, **…** beside Export for selection
  actions, and **Export** for transfers. The arrow beside the connection
  opens its menu. Tab to a menu and press Enter. Use ↑/↓ or Home/End to move,
  Enter to choose and Escape to close the menu before the dialog.
- Drag the lower-right grip to resize a dialog, or focus the grip and use the
  arrow keys (Shift for smaller steps). Maximize and restore from the top right.
  Each window remembers the size per dialog while it is open.
- Click a cell or press **F6** to focus the grid; arrows navigate, Shift+arrows
  extend selection, and Enter edits writable table cells or inspects query cells.
  F6 toggles between query editor and visible results, selecting the first visible
  cell when needed. **PageUp/PageDown** move by the visible page; **Home/End** move
  within the row; **Ctrl+Home/End** reach the first/last cell. Shift extends the
  selection. Navigation scrolls the selected cell into view on both axes.
  Text fields retain their own keys. Escape from an inspector restores grid focus;
  cancelling the command palette restores the initiating editor/grid focus.
- Click a column header to sort, **Shift-click** to add or reverse a sort key,
  **Ctrl-click** to clear. Arrows show direction and priority. Table tabs fetch
  server-sorted pages with primary-key tie-breaks. SQL results sort only the rows
  loaded in that result. Clear restores the original fetch order.
- Use **Columns**, right-click a header, or search Commands for **Grid columns**.
  Search for a field to jump to it, type `hide memo` to hide it, or choose
  **Show all columns**. **Freeze primary keys** keeps known keys at the leading
  edge while there is room to scroll. Copy follows the visible column order;
  selection exports do too. Other export scopes include hidden fields. Restore source order and
  show hidden columns before pasting or filling across gaps.
- Duplicate query-column names are sorted by their actual column position, so
  joined `id` columns can be sorted independently. Copy operates on the selected
  rectangle, including displayed staged values, rather than cloning every result.
- In a multiple-statement query, open the **1 / N** menu beside the result
  chevrons. Use arrows or Home/End and Enter to jump to a result or affected-row
  count. Your choice stays selected as later results arrive. A partial display
  means a retention limit was reached; an incomplete result never reported
  completion. A later error/cancellation does not imply an earlier write
  failed or was rolled back. Statement completion is not transaction commit;
  transaction controls and batch errors remain visible. SQL is never replayed
  automatically to recover a result.
- Drag between cells to select a rectangle. Hold near an edge to keep scrolling.
  **Ctrl+C** copies TSV. Right-click for TSV with headers, CSV, JSON or Markdown.
  CSV and JSON require unique, nonempty column names. Lossless TSV and CSV use
  `\N` for NULL and `\x` followed by hex for binary. Plain TSV pastes as text.
  **Ctrl+V** stages a single cell or opens **Preview paste** for a rectangle.
  Check the top-left destination and dimensions. If the first row matches the
  destination headings, the preview skips it. Choose **Include first row** to keep it.
  **Stage paste** updates the draft only; **Apply** is a separate step.
  The grid magnifier searches the loaded rows of one SQL result without issuing
  SQL. Escape in Find or **×** restores all loaded rows. Rerunning clears Find.
- Right-click a table cell or press **Shift+F10** → **Filter by this value** or
  **Exclude this value**. This runs a parameterized table fetch from the first
  page. Excluding a non-NULL value keeps NULLs. Click the predicate above the
  grid to edit it or **×** to clear it. **Columns** jumps to a field. The arrow
  in a foreign-key cell opens related rows. **Related rows…** shows the column
  mappings and lets you follow a parent or children from the original row.
  **Alt+Left** and **Alt+Right** (or **Back** and **Forward**) retrace up to
  24 steps per tab. Following another link after Back replaces the forward path.
  Changed, missing or unverified rows return without a selection.
- In **Insert row**, typing includes a column automatically. Uncheck it to
  omit it and use the database default. Check a blank field for empty text;
  use **NULL** for SQL NULL. **Stage change** adds it to Review.
- **Review** shows the target, row keys, original and staged values beside the
  grid. **Jump** selects the original row if uniquely visible. **Undo** removes a staged change. Expand **SQL preview** to inspect the
  statement or copy full original/draft JSON. One staged batch belongs to its
  source table or query execution; Review returns there from another document.
  **Apply** rechecks the target and original values. In an open transaction,
  table edits still need Commit. Query results are marked stale after Apply.
  **No edits submitted** leaves changes staged. **Rollback confirmed** means
  the database acknowledged rollback. Compare **Original**, **Staged** and
  **Database now** one change at a time. **Edit fresh row** fetches again and
  starts from current values only if the row still matches. For **Apply outcome
  unknown**, verify actual rows via **Recover staged edits → Compare current row**
  on the original connection. The saved evidence cannot be replayed.
- **Export selection** saves visible cells in display order, including staged
  updates. A row marked for deletion remains in the selection. No SQL runs.
- **Export → Loaded rows** saves the current table page or retained SQL result,
  including local Find and sort, without running SQL. It uses original values.
- **All matching rows** runs one read-only table query with the active filters,
  sort and primary-key tie-breakers, starting at the beginning and streaming
  every matching row. **Entire table** makes a new, unfiltered read, ignoring sort and
  paging. **Rerun SQL** executes the captured SQL again, ignoring local Find and
  sort. Only a single read-only SELECT up to 64 KiB can stream. PostgreSQL and
  MySQL need idle autocommit. Use **Loaded rows** for a returning write, batch
  or open server transaction. A changed scope or session blocks the rerun.
  Choose the format and a new destination, then confirm **Export to new file**.
- **Ctrl+,** opens application preferences. In [Appearance → Typography](THEMES.md#typography),
  preview separate interface and monospace fonts, adjust interface, editor and grid
  sizes, or reset typography. **Shortcuts** searches by action, default binding
  or override. Clearing an override restores the default on save. Filtering
  the list keeps edits to hidden shortcuts. These settings, grid row height, page size,
  retained-query row limit and application shortcuts are stored in
  Rowboat's app-data directory. New limits apply on the next query/page refresh.
  Ordinary query results also have a configurable data budget: 256 MiB by default,
  adjustable from 16 to 512 MiB, shared across each workspace's retained query/table
  results, pins and comparison reservations. Query streams receive half the
  remaining allowance to leave delivery headroom. This is retained data accounting,
  not a process-RAM ceiling; allocation/rendering overhead adds memory. Explicit
  editing runs also enforce the smaller
  64 MiB proof budget. Retained rows are not the full result count when a row/byte
  limit is reached; use streaming export when all data is needed. Reading/draining
  the server response can continue after retention stops, so total query time can
  exceed time to first displayed results. Changing limits affects the next run.
- In **Filter**, choose AND/OR, a column, an operator and a value type from the
  menus. Add conditions or nested groups as needed. NULL, IN and BETWEEN are
  supported. **Apply filter** reloads the table; **Save filter** keeps a
  reusable copy for that connection and table.
- **Object explorer** groups native objects by schema and kind. Inspect a full
  definition before selecting a supported typed edit, **Review generated SQL**,
  then **Apply reviewed object change**. Changed definitions invalidate review.
- **Metrics dashboards** stores named layouts and refresh intervals. **Sample
  now** takes a real sample; periodic refresh pauses for operations, transactions
  and inactive workspaces. Counter rates require two compatible samples;
  missing/reset intervals are shown explicitly. Samples are not persisted.
- **New custom SQL metric…** saves a connection-owned definition, disabled by
  default. Only explicit **Sample once** executes custom SQL; dashboard timers do
  not. Sampling rejects busy/active or unknown transactions, uses server read-only
  enforcement, caps output and execution time, and preserves exact numeric text.
  Values stay in memory. Read-only database transactions do not sandbox external
  effects of server functions.
- Inline grid drafts accept **Enter** for newline, **Ctrl+Enter** to stage and
  **Escape** to cancel. **Alt+PageUp/PageDown** switches result sets, including empty
  results. **Move out / Move here** keeps the live session, transaction, query and
  staged state while moving between windows.
- **Ctrl+Shift+Space** expands a saved snippet trigger; **Tab/Shift+Tab** moves
  forward/back through linked placeholders. Completion reloads the actual PG
  search path or MySQL current database on each explicit request.

See the [native walkthrough and screenshots](ux/README.md#redesigned-workbench).

## Compound filters and relationships

`rowboatctl browse <table> --schema <namespace> --filter filter.json` runs a
parameterized table browse with a nested expression. For example:

```json
{"Or":[
  {"And":[
    {"Leaf":{"column":"city","op":"Eq","value":{"Text":"Portland"}}},
    {"Leaf":{"column":"id","op":"Greater","value":{"Text":"1"}}}
  ]},
  {"Leaf":{"column":"city","op":"IsNull","value":"Null"}}
]}
```

`In` and `Between` are also supported. Filters accept typed values, not raw SQL.
Nesting, nodes, values and payload sizes are bounded. IN uses null-aware set
membership, with NOT IN its complement; BETWEEN rejects NULL endpoints. Use
`relationships <table> --schema <namespace>` for incoming/outgoing foreign keys
with exact ordered source/reference columns, including composite keys.

## Object definitions and reviewed changes

```sh
rowboatctl --connection 'Development' object-definition view active_customers --schema public
rowboatctl --connection 'Development' object-review view active_customers \
  --schema public --patch change.json --format sql
```

`change.json` contains a typed patch, for example:

```json
{"ViewQuery":{"query":"SELECT id, name FROM public.customers WHERE id > 1"}}
```

`object-review` only produces SQL/JSON for review. It does not execute the plan.
PostgreSQL overloaded routines require the exact catalog identity string through
`--signature`; triggers can specify their parent with `--table`. Ambiguity errors
rather than selecting an arbitrary object. MySQL inspection uses native SHOW
CREATE definitions, including creation settings, instead of substituting a body.

Supported edits preserve the original object's attributes: ordinary view query,
PostgreSQL SQL/plpgsql quoted routine body, routine comment/security, PostgreSQL
trigger enable state, and typed PostgreSQL sequence parameters. Additional typed
patches provide MySQL routine/trigger body replacement and PostgreSQL materialized
view refresh, index creation and supported query replacement:

```json
{"MySqlBody":{"body":"RETURN n + 2"}}
```

```json
{"MaterializedRefresh":{"concurrently":true,"with_data":true}}
```

MySQL replacement is a non-atomic DROP/CREATE workflow. JSON review includes the
manual recovery plan; native Apply reports acknowledged steps and whether the
object is present, absent or unknown after failure. Recovery is not automatic.
The supported body grammar accepts bounded DML/SET/RETURN blocks, not arbitrary
IF/LOOP/DECLARE/dynamic SQL. Creation settings, privileges and trigger order are
checked and preserved where supported. PostgreSQL materialized-view replacement
uses a transaction and blocks dependencies/attributes it cannot faithfully retain.
See [schema tools](SCHEMA-TOOLS.md) for supported operations and fidelity limits.

### Scoped schema comparisons

From the destination workspace, use **… → Compare schemas…** and choose a
connected source on the same engine. Check both workspace names and namespaces
in the fixed header. **Compare schemas** reads the catalogs. Only the reviewed
Apply action can change the destination. Apply rechecks the source and
destination. If execution stops, review the acknowledged steps and refresh
outcome before comparing again. MySQL can commit earlier steps.

The ordinary `compare-live` remains a conservative full-table/schema comparison.
Two explicit scopes extend it:

```sh
rowboatctl --connection 'Destination' compare-live --source-connection 'Source' \
  --source-schema source_db --destination-schema target_db \
  --columns-table invoices --format sql
rowboatctl --connection 'Destination' compare-live --source-connection 'Source' \
  --source-schema source_schema --destination-schema target_schema \
  --object-kind sequence --object-name counter --format json
```

`--columns-table` compares advanced MySQL columns, including supported generated
expressions and ENUM/SET/DATETIME/TINYINT attributes, on an existing same-name
table. Destination-only columns, keys, and other objects are retained. Storage-mode
conversion, reordering, ambiguous expression rewriting and unknown attributes
block the plan. This does not claim whole-schema equivalence.

`--object-kind` compares supported routine comment/security, PostgreSQL trigger
enabled state, or sequence declaration attributes; bodies/queries and sequence
runtime values remain local to the destination. These CLI commands only review;
they do not execute changes.

Use `--definition-scope view-query` with `--object-kind view` to compare supported
view queries, or `--definition-scope routine-body` for supported functions/procedures:

```sh
rowboatctl --connection 'Destination' compare-live --source-connection 'Source' \
  --source-schema source_schema --destination-schema target_schema \
  --object-kind view --object-name active_customers --definition-scope view-query
```

The report includes dependency evidence, immutable endpoint snapshots, differences
and blockers. Only bounded proven namespace mapping is supported; function calls,
joins, dynamic SQL and unsupported dependencies block. Destination attributes are
retained. PostgreSQL routine signatures are exact catalog strings, including names
when present (for example `--signature 'n integer'`). CLI output remains review-only.
The GUI offers **View query / Function body / Procedure body**. Both original
definitions and dependency evidence are displayed; Apply rechecks both physical
sessions. PostgreSQL visible custom operators or any database-wide custom casts
conservatively block these scopes. MySQL routine replacement reports non-atomic
steps and a manual recovery plan. No automatic recovery replay occurs.

## Query plans

```sh
rowboatctl --connection 'Development' explain 'SELECT * FROM customers WHERE id=1' --format tree
rowboatctl --connection 'Development' explain 'SELECT * FROM customers WHERE id=1' --format json
```

Tree output displays native operations, relations, estimates and predicates.
JSON includes the normalized tree and complete original JSON, preserving exact
numeric representations and unknown fields. By default plain EXPLAIN is used;
estimated and actual fields remain distinct. The default `raw`
format preserves the previous CLI result-array output.

Use **`--analyze`** to execute a SELECT/WITH query once and collect actual rows,
loops and timing alongside estimates:

```sh
rowboatctl --connection 'Development' explain \
  'SELECT * FROM customers WHERE id=1' --analyze --format tree
```

PostgreSQL returns JSON; MySQL 8.4 returns TREE. Normalized JSON exposes
`mode`, `raw_format`, `raw_report`, `timing`, and per-node `estimates`/`actual`.
Native numeric spelling is retained. Cost units are not milliseconds, and node
timings must not be summed. ANALYZE executes functions too: side effects follow
the connection's real transaction/read-only rules, with no automatic rollback.
Explicit writes, data-changing CTEs, INTO and locking clauses are currently
rejected by this query-profiling entry point. Ctrl+C requests server cancellation.

Configure **Preferences → AI assistant**, then use the top-right sparkles button for the
resizable **Workspace AI** sidebar. Ask questions or author SQL using the selected
database/table/query/result context; values are excluded unless shared explicitly.
**Review context** allows redaction before Send. Suggestions open in new SQL tabs
without execution. The plan viewer retains **Ask AI** and **Ask in sidebar**.
**Allow agent investigation** is a separate per-connection trusted opt-in: it
enables agent shell/read tools with rowboatctl read-only instructions, not an
enforced sandbox. See [AI assistance](AI.md) for scope, privacy and CLI limitations.

## Effective access

In **Tools → Effective permissions…**, type a principal or use **Choose
principal**. Set the namespace, optional table/column and role context, then
**Inspect permissions**. **Review grant** and **Review revoke** open a
separate SQL preview. Return with **Permissions** or use **Apply reviewed
permission change** to recheck the evidence and execute.

```sh
rowboatctl --connection 'Development' principals --limit 100 --offset 0
rowboatctl --connection 'Development' access analyst --schema public --table customers
rowboatctl --connection 'MySQL' access analyst --host '%' --schema app \
  --table customers --column name --context default-roles
```

The matrix reports `Granted`, `Denied`, or `Unknown`, with direct/inherited/
PUBLIC/owner/superuser provenance where available. Role activation matters:
MySQL `principal` is direct-only; `default-roles` models login defaults;
`current-session` inspects the connected principal's enabled roles;
`available-roles` is a hypothetical union rather than a claim about login access.
PostgreSQL inherited access and SET ROLE availability are distinguished.
Namespace privileges accompany table/column requests. Object ACL rights do not
override row-security, login restrictions or security-definer semantics.

`access-review` takes the same account/object/context arguments plus
`--change change.json --format sql`. It generates a plan without applying it:

```json
{"object":{"Table":{"schema":"public","name":"customers"}},
 "privileges":["Select"],"revoke":true,"grant_option":false}
```

Revoking a direct grant can leave inherited or broader privileges effective.

## Contextual completion and snippet templates

```sh
rowboatctl --connection 'Development' complete-sql \
  'SELECT c.na FROM public.customers c' --caret 11 --schema public
rowboatctl snippet-expand customer_lookup --value column=name --value table=customers
```

`complete-sql` reads the live session search path and fetches its bounded catalog,
then returns candidates, the resolved path and a UTF-8 byte replacement range.
`--schema` adds a namespace without omitting earlier path entries that can shadow
its names. PostgreSQL uses resolved `current_schemas(true)`; MySQL uses the actual
current database. It recognizes aliases,
local query scopes, and supported CTE/derived-table projections; literals/comments
suppress suggestions. It never executes the supplied SQL. `--caret` defaults to
the end; `--limit` is 1–200. The original `complete PREFIX` command is retained.

In **SQL templates**, use **New** to start a draft or select a saved name to
edit it. Save the name, ASCII trigger and SQL together. The arrow beside a
saved entry inserts its saved text into the SQL editor without running it.

Snippet templates are separate from literal SQL favorites. `${name:default}` or
`${1:default}` defines a placeholder, repeated names share the initial value,
`${0}` marks the final caret, and `$$` emits a literal dollar. Expansion returns
literal editor text and tabstop byte ranges; values are not SQL-escaped or run.
The offline `snippet-expand` command reads saved templates by id/name/trigger and
does not change app state.

## Custom scalar metrics

```sh
rowboatctl --connection 'Development' metric-sample 'SELECT count(*) FROM customers'
```

This explicit one-shot operation uses a server-enforced read-only transaction and
rejects busy sessions and caller transactions. It performs no retry/background
refresh or saved-state update. JSON distinguishes an exact decimal string, Empty,
and Invalid; execution errors exit unsuccessfully. Sampling retains at most two
rows/one column/64KiB output and has a five-second execution deadline. Oversized
wire packets may still be received before rejection. READ ONLY does not sandbox
function external/session effects. Saved custom card definitions contain no
samples and are disabled by default; sampling them is an explicit user action.

## Progressive query output

```sh
rowboatctl --connection 'Development' query-stream \
  --sql 'SELECT * FROM customers' --batch-rows 256 --limit 10000
```

Output is newline-delimited JSON events: `schema`, `rows`, `result_end`, followed
by `complete` on success or `error` on failure. **EOF alone is not success.**
An error can follow partial rows or earlier successful statements. Raw SQL
batches are not implicitly atomic. Ctrl+C requests cancellation; completed
server effects remain subject to normal transaction semantics.

Rows and byte totals are bounded by default; ResultEnd reports truncation.
`--unlimited` explicitly removes total emission limits while retaining bounded
batches/queues, maximum cell/row sizes, result count and stalled-consumer timeout.
`--limit 0` emits no rows but still executes and drains the query. Empty result
metadata unavailable from SQLx is explicitly marked incomplete, never obtained
by replaying the query.

## Large-file transfers

```sh
rowboatctl --connection 'Development' export-stream customers --format csv --output customers.csv
rowboatctl --connection 'Development' import-stream customers customers.csv --format csv
rowboatctl --connection 'Development' import-stream customers customers.csv --format csv --apply
rowboatctl --connection 'Development' import-stream customers customers.json --format json-array --apply
```

Streaming formats are CSV, JSON Lines (`jsonl`), JSON arrays (`json-array`, alias
`json`, import only), and INSERT SQL (`sql`, export only). JSON Lines is one row
object per line; array elements may span lines. Both JSON import formats reject
duplicate fields, malformed tails and unsupported nested data, while preserving
exact numbers, null, empty strings and `{"$binary":"hex"}` values. Only CSV accepts
a leading BOM. CSV retains Rowboat's lossless NULL/binary/backslash encoding.

Export writes a private temporary file, publishes it only after successful
completion, and refuses to overwrite an existing destination. It uses the
supplied live connection. PostgreSQL and MySQL exports require idle autocommit
and run in their own read-only transaction. SQLite checks native read-only
status and can include the current transaction's uncommitted rows.

Import preview scans the complete file and hashes it but retains only a bounded
sample. Apply re-reads the same file, verifies metadata and full fingerprint,
and commits only after successful EOF and server validation of every batch.
Late parsing/constraint/fingerprint errors and unfinished producers roll back
the owned transaction. Existing transactions and read-only/nontransactional
targets are rejected, including MySQL temporary tables that shadow a permanent
target. Targets with user triggers/rewrite rules are also rejected where their
side effects cannot satisfy the atomic-import contract. This is a bounded sample
review, not a full in-memory row review. Cancellation before Finish rolls back;
after Finish starts commit, the caller waits for the actual outcome. A lost
connection during commit can leave the outcome unknown. Native SQL backups remain
the separate backup/restore workflow.
