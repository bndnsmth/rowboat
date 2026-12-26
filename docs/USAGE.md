# Working with Rowboat

## Connections and recovery

In Connections, choose **Open SQLite file…**, **PostgreSQL…** or
**Connection URL…** in the center. **Write SQL offline**, Import, Export
and Preferences are in the sidebar. Search by name, group, engine or destination.
Use the arrow keys or Page Up/Down, then Enter to review the profile. Browsing
doesn't connect. Each saved profile has at most one open workspace. **Switch
to workspace** brings that workspace and its window forward, including an
offline workspace. Use two profiles for independent sessions on one database.

**Try Rowboat** appears when there are no saved connections and Rowboat can
save local data. It creates a new SQLite file in the Rowboat data directory,
saves a **Sample shop** connection and opens three editable queries.
**Recent orders** runs once on creation. Try **Best sellers** or **Sales by
region**, or open `orders` and hover over a customer link. The sample uses
fictional data and needs no server or credentials.

The shop is a regular writable database. Your changes survive a restart.
Closing the workspace and removing its connection keeps the database file
and saved queries. If you choose **Try Rowboat** again after removing the
last connection, Rowboat creates a separate shop.

**Test connection** uses a temporary session and never creates a SQLite
file. Changing the tested settings invalidates the result. **Save** updates
the profile. **Save & Connect** also opens the destination. Choosing a SQLite
file suggests a name based on the filename. You can change that name and
switch between PostgreSQL and SQLite without losing the other form's draft.

### Environment and write confirmations

In **Connection settings**, choose **None**, **Dev**, **Test**, **Staging**
or **Production**. The workspace shows a short label, such as **STG** or
**PROD**. Production also adds a colored line below the tabs and turns on
**Confirm writes in the desktop app**. On a writable profile you can clear
the checkbox or enable it independently in any environment. Existing
profiles start with no label or additional prompts.

With confirmation enabled, **Run** checks the whole selection, statement or
batch after expanding parameters. Review the connection, database, transaction
state and SQL, including any sensitive parameter values, before choosing
**Run SQL**. Some reads also prompt: a `SELECT` can call a function that
writes, and Rowboat asks when it cannot classify a statement confidently.
**Apply changes** and **Commit** each require their own confirmation.
**Rollback** stays available without one.

**Cancel** or Escape submits nothing and leaves staged edits in Review.
Changing the operation or destination invalidates the confirmation. The
prompt is a precaution: SQL can have effects that a text check cannot
predict. Use **Read only** and restricted credentials to limit access.
Imports, schema changes, restores and EXPLAIN ANALYZE retain their own
review steps. The desktop preference has no effect on `rowboatctl`.

### Connection details and storage

Use an existing SQLite file or deliberately create one. Saved files have
UTF-8 paths. A relative path starts in the process's working directory.
Prefer an absolute path for a profile shared by the desktop, CLI and MCP.
URI and in-memory main databases are unsupported. PostgreSQL URLs use
`postgres://` or `postgresql://`; supported query options are
`sslmode`, `sslrootcert`, `sslcert` and `sslkey`. For example:

```sh
printf '%s\n' 'postgres://reader@db.example.org/reports?sslmode=verify-full' |
  rowboatctl profiles add-url --stdin --name Reports
rowboatctl connections
rowboatctl --connection Reports --read-only tables
```

Choose an exact ID if names collide. `ROWBOAT_URL` is an alternative to
`--url`. Clear it before selecting another source. **Copy password-free
URL** includes any configured TLS file paths. Use portable JSON to preserve
SSH settings, read-only policy, environment labels and write confirmations.
Rowboat refuses to copy a URL that would drop those settings.

**Share profiles.** Use **Export** on a profile to share one, or export
all supported profiles from Connections. Choose a new file. The export
excludes passwords and can expose hosts, usernames, local paths and trust
settings. Treat it as private. To import, choose a regular UTF-8 JSON file
of up to 5 MiB, preview every destination and confirm the displayed count.
The desktop imports the records in that preview with new IDs. Editing the
path clears the preview. The CLI offers a separate offline check:
`rowboatctl profiles import profiles.json --preview`. Existing unsupported
engine definitions are kept inactive.

- **Credentials:** use a session password, or explicitly Remember/Forget with
  Secret Service on Linux or Keychain on macOS. `ROWBOAT_PASSWORD` supplies a
  command/startup password; `ROWBOAT_SOURCE_PASSWORD` is separate for a live
  comparison source. Avoid passwords in SQL, URLs and shell history. Ambient
  libpq `PG*` settings, personal `.pgpass` and implicit client certificates
  are disabled. Provide both client certificate and key for mTLS. Interactive
  PEM passphrase prompts are disabled.
- **TLS:** prefer `verify-full`. It checks the server identity and certificate
  chain using a supplied CA or system roots. `verify-ca` checks the chain
  only. `require` alone does not establish the host's identity. Weaker modes
  can permit plaintext.
- **SSH:** use a previously trusted host and an agent or explicit identity.
  Set `--ssh-known-hosts` or `ROWBOAT_SSH_KNOWN_HOSTS` to select an existing
  trust file. OpenSSH runs in batch mode with strict checking and forwards
  the database through a Unix socket in a private directory. TLS connections
  use a local relay that accepts only the driver's connected query and
  cancellation sockets. `verify-full` checks the original database hostname.
  An SSH backup or restore using an external Podman client needs a separate
  loopback TCP port for that operation. Other local processes can reach that
  port while it is open. Keep database authentication and TLS enabled.
- **State:** Linux uses `$XDG_DATA_HOME/rowboat` when the base is absolute,
  otherwise `~/.local/share/rowboat`. macOS uses
  `~/Library/Application Support/rowboat`. If `rowboat` is absent and a
  `keel` directory exists beside it, Rowboat uses that directory.
  `ROWBOAT_DATA_DIR` overrides discovery. If you also set `KEEL_DATA_DIR`,
  the two paths must match. Use a separate directory for each test or demo.

Use a dedicated local directory. Rowboat sets directory permissions to
0700 and private state files to 0600. `state.json` includes profiles,
preferences, favorites, named grid layouts, filters, saved SQL, snippets,
dashboards and up to 1,000 history entries. `session.json` holds recovery
data, including SQL drafts
and staged edit intent. These files can contain sensitive text or row values.
Share only what you have inspected. The desktop holds `session.lock` while
writing; close it before changing profiles through another process.

If the store is locked or either file cannot be read, the desktop can
still open what it can recover. Profile changes and automatic saves are
disabled in that mode. **Save SQL file as…** can rescue a draft to a separate
private file, including a draft whose original connection is unavailable.
Check **State not saved** and **Recovery unavailable** separately. A query
can succeed even if its History entry could not be saved.

**Restart.** Open workspaces return offline in their saved order. Archived
workspaces stay closed until requested. SQL text, cursors, split panes,
tab order and pins, table views and pane sizes can return. Passwords,
parameter values, query results, temporary filter values, row selections
and transactions do not.
**Connect workspace** verifies the destination. The SQL editor becomes
usable while the Explorer loads. If the catalog is inaccessible or too
large, retry the Explorer separately.

![Two restored SQL drafts in a split workspace before connecting](captures/split.png)

**Verify context.** An **Unverified** session is still connected. Rowboat
pauses Run and browsing until it can check the database and SQL schema.
Choose **Verify context** to check again on the same connection. If only
the Explorer fails, SQL can resume. Ordinary queries check the destination
without repeating the failed catalog read. Use **Retry** to reload the
catalog. Rowboat keeps the selected namespace and table tabs until it can
confirm which namespaces remain. A successful retry keeps your SQL results.
When a catalog read times out on an idle connection, Rowboat gives the
database identity check five more seconds. It never reruns your SQL.
An open transaction stays open during these checks. A failed PostgreSQL
transaction requires **Rollback**. In a SQL tab the recovery action takes
the place of Run. For an unknown outcome, verify any writes from another
connection before deciding whether to reconnect or retry.

**Saved tables.** On explicit connection or first visit, Rowboat checks the
database identity, qualified relation and ordered columns. Structure reads
metadata only. Data loads a fresh first page, resolving any saved filter by
ID. Switching to SQL, opening Connections or pressing Stop during verification
prevents that page read. Use **Verify and load** to try again. A temporary
or missing filter requires your permission to **Open without filter**.
If the definition changed, that choice also resets the column layout and
sort order. A missing table or changed destination cannot be bypassed this
way. Reopen SQLite attachments and temporary objects manually.

**Recover staged edits.** Choose **Recover staged edits** in the Command
Palette, then **Inspect**. You can inspect a batch offline. **Copy batch
JSON** copies all recorded changes, including original row values. Keep
the clipboard private. **Discard…** requires confirmation and only removes
the saved evidence. [See an example of a recovered update](captures/recovery.png).

1. Connect the original profile and finish any open transaction. **Compare
   current row** reads the row by its complete primary key. **Jump to row**
   checks the row again before opening it.
2. For a **Staged** batch, reopen the exact base table in its original
   catalog on a writable connection. Choose **Validate & review**. Rowboat
   checks the column definition, every key and each original row. An
   insert needs an explicit key that is still absent. A failed check keeps
   the whole batch detached.
3. Review the proposed changes. If the originals are on the loaded page,
   the grid keeps its order, selection and layout. When a row is off the
   page or only Structure was open, the grid shows the **checked** rows.
   This subset can include rows outside your filter. Refresh after Apply
   or discard to return to the normal page and its saved filter. Pagination,
   table-wide exports and import require a normal page.
4. Only **Apply** submits changes. Check the transaction indicator to see
   whether a separate **Commit** is needed.

A missing Apply status means the outcome is unknown. For an unknown
outcome, a stale draft or a batch applied in a transaction, compare the
database with the saved values before deciding what to do. These batches
cannot be restaged. After a confirmed rollback, **Edit fresh row** starts
with the current database values. It leaves the earlier evidence intact.

SQLite recovery can compare and restage edits only in `main`. Temporary
tables and attachment names can refer to different data after reconnecting.
Their saved batches remain available for offline inspection, copying and
discard. Reopen the intended database and make a fresh edit there.

SQLite can store integer `1` and text `1` in the same untyped column.
When the saved evidence cannot distinguish the original storage classes
or values, validation leaves the batch detached. Compare the current row
and make a fresh edit. Inserts with explicit keys require the key to be absent.

**Reconnect.** Finish a known open transaction first. Choose the engine in
the footer or search for Reconnect. Check the active database, enter a
session password or locate an existing SQLite file as needed. **Edit
session** changes the temporary settings without updating the saved profile
or keyring. You can type in a visible SQL draft while the handshake is
pending. Escape requests cancellation. After replacement, session settings
and temporary objects are gone. SQL stays in the editor and never replays.
If the previous session cannot be verified, inspect the database before
retrying a write. Replacement requires your acknowledgment and a successful
recovery checkpoint. Staged changes become detached evidence.

**Closing.** A clean close waits for the latest recovery write. A close
review lists pending edits, unfinished work and transaction risks for the
affected windows. **Keep drafts & close** saves staged row intent locally.
**Discard edits & close** removes that intent. Neither action applies edits
or commits an open transaction. Closing a connection rolls back uncommitted
work; earlier commits stand. If recovery storage fails, **Cancel** returns
to your work. **Close without saving** may leave an older recovery file.
Unstaged form input and parameter values cannot be recovered.

## Daily work

The blue Rowboat button opens Connections. Click the current workspace name
or press F10 to manage workspaces and windows. Hover over a workspace to
check its connection, or over a table tab to see its qualified name.
The **+** beside the tabs opens a SQL draft. A dot marks unsaved SQL or
staged row edits. Hover over a tab to reveal its close button, or middle-click
the tab. Closing a clean background tab leaves your current document in view.
When a draft needs review, Rowboat brings it forward first. On macOS the
window buttons sit in the native title bar above these controls.

**Arrange tabs.** Drag a SQL or table tab onto another tab to move it.
Right-click a tab to pin or unpin it. Pinning a preview keeps it. Pinned
tabs stay together on the left; drag within either group or use **Move tab
left** and **Move tab right** in the Command Palette. Click the pin to
unpin before closing. Pinning a tab preserves its place; **Pin result**
keeps a separate snapshot in memory for comparison.

| Action | Default Linux shortcut |
| --- | --- |
| Quick Open / Command Palette | Ctrl+P / Ctrl+Shift+P |
| New connection / SQL tab | Ctrl+N / Ctrl+T |
| Show or hide Explorer | Ctrl+B |
| Toggle favorite in the Explorer filter | Ctrl+D |
| Find in the focused SQL editor, grid or structure | Ctrl+F |
| Find and replace in the SQL editor | Ctrl+H |
| Run selection or current statement | Ctrl+Enter |
| Run all in the focused SQL document | Ctrl+Shift+Enter |
| Format / toggle line comments | Ctrl+Shift+F / Ctrl+/ |
| Complete / go to definition | Ctrl+Space / Ctrl+F12 |
| Switch keyboard focus between SQL and results | F6 |
| Previous / next result in a batch | Alt+Page Up / Alt+Page Down |
| Back / forward along table relationships | Alt+Left / Alt+Right |
| Select the current row / open the selection menu | Shift+Space / Shift+F10 |
| Copy cell | Ctrl+Shift+C |
| Close / reopen | Ctrl+W / Ctrl+Shift+T |
| Preferences | Ctrl+, |

Preferences supports shortcut overrides, separate interface and code fonts,
22 embedded palettes, desktop appearance and Omarchy themes. On macOS use
Command and Option for Ctrl and Alt. Shortcut settings remain portable.
If you assign Ctrl+Shift+Enter or Ctrl+Shift+Space to another action,
your assignment takes precedence. Run all and Expand snippet trigger
remain available in the Command Palette.

The sidebar button beside the workspace name toggles Explorer. It remembers
your filter and width while hidden. **Search explorer** in the Command
Palette reopens the sidebar and focuses its filter. Saved queries, History,
Tools and Preferences are at the bottom of Explorer.

**Favorites.** Hover over a table or view and click its bookmark, or
right-click the row. With the Explorer filter focused, use the arrows to
choose a row and Ctrl+D to toggle it. The table menu also has **Add to
Favorites**. The group above Tables follows the current schema and filter.
Quick Open lists favorites before other equally ranked tables. Bookmarks
belong to one saved connection and database target. For SQLite, bookmark
objects in `main`.

**Generate SELECT.** Hover over a table or view and choose the code icon
beside the bookmark. You can also choose **Generate SELECT** from an open
table's menu. Rowboat opens an editable SQL tab with the qualified name
and a `LIMIT` matching **Rows per page**. Review the draft and press Run
when ready.

**Open as SQL.** In a table's Data view, apply a table filter, sort and
arrange columns. Choose **Open as SQL** from the table menu. The new draft
selects visible columns in display order and includes the database filter,
sort, key tie-breakers, page size and offset. Hidden columns can still appear
in the filter or ordering. Clear local filters and Find text first. The
draft contains literal filter values, including any sensitive data, and
follows normal draft recovery rules. Running it later can return different rows.

**Quick Open.** Search SQL tabs, table and view names, saved SQL, snippets
and connections. Type `>` to switch to commands. Search shows up to 80
matches. Use arrows, Home/End or Page Up/Down to select; press plain Enter
to open. Escape returns from a nested picker to the previous selection.
Alt+Enter previews a relation or opens a PostgreSQL database in a new
workspace. A qualified table name leaves Explorer and SQL scope unchanged.
For names containing dots, double quotes or surrounding spaces, check both
quoted parts: `"billing.eu"."orders"` and `"billing"."eu.orders"` open
different objects. The current Explorer scope takes precedence. PostgreSQL
adds names from other user schemas where the role has both schema `USAGE`
and table `SELECT`. SQLite includes attached databases. Each catalog read
is limited to 10,000 names. If the wider search is unavailable, search
the current scope or reopen Quick Open to retry. Typing filters the loaded
names locally. Opening a table is a separate action.

Choosing a disconnected profile in Quick Open restores its drafts offline
and opens a destination review. **Open window** creates a separate window
for a new owner or activates the existing owner. Review the destination
before connecting. A password entered in this review is session-only.
Choose **Connection settings** to change the saved profile.

**Explore.** PostgreSQL database selection creates and verifies a connection
before replacing the old one. The schema selector filters Explorer separately
from SQL `search_path`. SQLite lists `main`, `temp` and session attachments.
Select Data or Structure, inspect indexes/constraints and follow composite
foreign keys. Alt-click or Alt+Enter uses a reusable preview. The relationship
diagram supports search, zoom and pan. A workspace can keep 24 table tabs.
Opening the preview normally keeps it. Use the document overflow picker to
find a tab by title, file name or relation. Separate windows retain their live
workspace when reattached.

**Data and Structure.** Opening Data fetches a page and, when available,
the definition from the same read. Switch views or reopen that table to
inspect those values without a new query. **Refresh table** reads the
page again. **Refresh structure** reads metadata only; returning to Data
then fetches fresh rows. You can inspect retained definitions with a staged
edit. Apply or revert the edit before reloading or changing tables.

Switching to another table releases the old page. On return, Rowboat uses
the previous filter, sort and layout, then checks the selected row before
restoring it. Changing **Rows per page** takes effect on the next page
read, which starts at the first row. Follow a foreign key to see related
rows. Back and Forward keep up to 24 steps and 2 MiB of navigation data
per table tab. A failed or cancelled trip leaves the original view in place.
If a SQLite attachment or PostgreSQL schema disappears and Explorer falls
back to a different namespace, Rowboat closes the old table tabs and keeps
the SQL drafts and results. Ending an open transaction in the editor
releases its table rows, even if the same batch starts another transaction.
Rolling back to a savepoint also releases the rows and leaves the transaction
open. Returning to the table reads the page again.

**Foreign-key peek.** Pause over the arrow in a foreign-key cell to see
the first six fields of its parent. Click the card to open the filtered
parent table; Alt+Left returns to the referring row. Clicking the arrow
itself still opens **Related rows**. Use that menu for composite keys.
The card needs a fresh table page, a verified idle session, a non-NULL
single-column key and one readable parent. It stays hidden during staged
edits and transactions, for ambiguous links and when a lookup exceeds
the time or size limits. In SQLite, a numeric key and a text key such as
`42` and `'42'` can point to different rows. The preview and the filter
that opens the parent keep the original key type.

**Query.** The Run button below the editor uses your selection or the
current statement in the focused pane. Its arrow opens **Run options**,
including **Run all**, **Run for editing** and **Parameters**. Check the
gutter or hover Run to see the range. At a semicolon the
statement ends just after the `;`. From there, Current chooses the next
statement, or the last one if no more follow. Open **Query actions** (…)
and choose **Select statement** to inspect the exact text before running it.

To select back to the start of a draft, hold Shift and press ↑ until you
reach the first line, then press ↑ once more with Shift held. Shift+↓ on
the last line extends the selection to the end. Both work in either pane.

The Run bar shows progress, Stop and session verification. In the results
bar, hover over the elapsed time for total time, execution and time to the
first row when available. Click the time or row count for **Query details**,
including the full diagnostic and timing breakdown. Menus show keyboard
shortcuts. Hover over a disabled action to see what it needs.
**SQL changed**, **Parameters changed** and **Earlier session** refer to
the last run. Editing a draft leaves the displayed rows in place.

Current checks the whole document locally, up to 1 MiB. It keeps SQLite
triggers, PostgreSQL dollar-quoted bodies and continued escape strings
together. If a boundary is unclear, **Locate issue** moves the caret to the
problem without submitting SQL. Review the text before choosing an explicit
selection or **Run all**. Both still check for unterminated quotes and
comments before sending any part of the batch. After a server error,
**Go to error** uses PostgreSQL's position only when it still maps to the
same editor text. Rewriting SQL to insert parameters can prevent that.

**No editor link** means the result has no complete copy of the editor
for checking a rerun or locating an error. Open **Query details** for the
reason. A selection of up to 1 MiB from a larger document can still retain
its exact SQL for pinning. If the submitted SQL itself exceeds 1 MiB after
parameter expansion, or its source exceeds the available workspace budget,
you can still inspect and export loaded rows. A pin needs the exact source.
History keeps the submitted template independently.

**Find and replace.** With the SQL editor focused, press Ctrl+F to find
literal text or Ctrl+H to include a replacement. Enter steps forward,
Shift+Enter steps back and Escape returns to the editor. **Aa** matches
case. **Word** treats letters, numbers, `_` and `$` as part of a word.
Matches include quoted strings and comments. The active match moves the
caret without selecting a fragment for execution. **Replace all** is one
undoable edit. Search accepts 4 KiB of text and replacement accepts 64 KiB.
Narrow the search if it exceeds 100,000 matches or the replaced span plus
its replacement would exceed the 8 MiB undo budget.

`rowboat --query path.sql` opens an offline draft. In a recovered workspace
it gets a separate unsplit tab.
With `--connection` it requests a run of the entire supplied file once after
a successful initial connection. The same write confirmation applies.
Changing the draft during login cancels that automatic
run, even if you undo the edit. A failed connection leaves the file for
manual review. Recovered SQL never runs automatically.

![The sample query showing 30 orders from the SQLite shop](captures/query.png)

Use `:name` for a scalar parameter. The form lists each name once in the
order it first appears. Raw JSON also supports multiline values. Empty
text and SQL NULL are different. If JSON is invalid, you can correct the
original text in the raw editor. Switching modes, accepting the form and
running the query all check the values. Parameter values stay in the tab;
History keeps the SQL with its placeholders.

Batches start at the first result, including a statement that reports only
an affected count. Choose another result while the rest arrive; that choice
stays put. Check each result's retained rows, affected count, timing and
completion. Stop asks the current operation to cancel. Earlier statements
can already have committed. Session
verification can continue after the last row. Use the result picker for
batches. While rows arrive you can Find, inspect and copy cells or a row
as text. Wait for completion before formatted range copy, editing, pinning
or exporting.

**Suggestions and hover.** In `SELECT c.name FROM customers AS c`, place
the caret after `c.` and press Ctrl+Space for columns of `customers`. Aliases
in correlated subqueries resolve to the nearest matching source. Hover over
an alias or table for its source and column summary, or a column for its
type, primary key and nullability when available.

**Live diagnostics.** Hover over an amber underline or gutter dot to see a
possible mistake, such as `c.nmae` or a missing expression. After a short
pause, Rowboat checks drafts up to 256 KiB. It can read catalog metadata
on a verified idle session. Offline and inside transactions, checks stay
local. Draft inspection never prepares or runs the draft. It can miss
errors or flag valid dialect-specific SQL, and never blocks Run.

Use **Refresh SQL suggestions** after external schema changes. Inspection
and completion share a bounded cache. Run withdraws obsolete reads; an
in-flight metadata read may need to drain first.

**Smart SQL actions.** When an edit is available, open the code icon below
the editor or search for the action in the Command Palette. For example:

- **Expand SELECT \*** replaces `*` or `o.*` with quoted column names.
  Rowboat skips an unqualified `*` when `USING` or `NATURAL` merges fields.
- **Suggest JOIN** fills in the missing condition in
  `SELECT o.* FROM orders o JOIN customers c` if a declared foreign key
  connects the tables. Choose the path you want if several are listed.
  A composite key includes all its column pairs.
- **Correct** offers a close column name when there's one clear match.

Each action edits the inspected draft. Use Undo to reverse it. No SQL
runs until you ask. If the draft or session changes, reopen the actions
for the new text.

**Table definitions.** Place the caret on a table name or alias and press
Ctrl+F12. In an execution plan, choose **Structure…** to search the tables
from the captured SQL. A node has its own shortcut when its name or alias
identifies one source. The lookup uses the current session's search path
and visible catalog, even if the Explorer shows a different schema. It
requires an idle session and reads metadata only. Search columns, indexes
and keys, then press Escape to return to the editor or plan.

**Compare plans.** Choose **Explain**, edit the SQL in the same tab and
choose **Explain** again. **Compare plans…** shows added, removed and
changed operations. Use **Keep baseline** before trying several variations.
**Release baseline** returns to comparing consecutive plans. A failed
estimate leaves the last successful baseline available.

Matching uses the position in the tree: `1.2` is the second child of the
first root. Moving a subtree can change many positions. PostgreSQL costs
are estimates. Only plans from an explicit **Execute ANALYZE** can include
actual times, which can overlap across nodes. SQLite reports strategies
such as scans and index searches. Comparing plans never executes either
query. Summaries stay in memory and are limited to 2 MiB per plan.

**Query timeline.** Open **Query actions → Query timeline…** to see this
tab’s most recent runs, including durations, result counts and errors.
**Restore in new tab** opens the SQL as it was when you ran it, selecting
the executed portion of a longer document. The current draft stays intact.
Provide parameter values again before running.

Choose **Compare with current** to see how a run differs from the draft.
To compare two past runs, choose **Select for comparison** on the first,
then **Compare with run …** on the second. The first selection is Before.
The comparison shows changed lines with their original line numbers, timing
and result counts. It uses saved editor text, or the submitted statement when
marked **statement only**. Parameter values are excluded. Restore either
run into a separate tab. Comparisons accept up to 1 MiB and 50,000 lines
per side. Large changes can be shown as one block in line order.

Each timeline keeps up to 40 submitted runs and 2 MiB of unexpanded SQL in
memory. If the original editor snapshot was unavailable, **Open statement**
restores just the submitted template. An entry over 1 MiB keeps the timing
and outcome alone. Closing the tab, disconnecting or switching databases
clears the timeline. Saved History is separate.

**Saved SQL.** Save a named query with an optional folder and association,
or use the separate SQL file actions. Saved queries and History show
syntax-colored excerpts. Hover over a saved query or Tab through its
controls to reveal Rename and Delete. History starts on the current connection.
Date filters include both endpoints and use UTC calendar dates. Opening
an entry creates an unexecuted draft in its original workspace. Search
also covers offline and removed owners. Closing a bound
tab checks the saved copy or file before closing quietly. A changed, moved
or deleted file requires review. If you keep typing during a save, the new
text stays dirty. Reopen closed tabs newest first during the same workspace
session. This undo list keeps up to 24 tabs and 8 MiB in memory.

![Query History with connection, status and inclusive UTC date filters](captures/history.png)

**Browse.** With the grid focused, the row number and column header mark
the current cell. On wider windows, look for **Editable cell** or
**Read-only cell** in the status bar. A writable connection can still have
read-only results or generated columns.

Click the magnifying glass above the grid or press Ctrl+F in the grid to
search loaded rows. Escape in the search field clears Find and returns
focus to the grid. In a table, right-click a cell and choose **Filter by this value**. Table
filters and sorts run on the database. Click a heading to sort, Shift-click
to add a term, Ctrl-click to clear. Table order includes missing primary
key columns as tie-breakers. SQL results sort the loaded rows locally,
which can differ from database collation. Find, hide/show, frozen columns and
selection operate on retained rows. The inspector shows multiline, binary
and JSON values with exact copy and JSON Pointer support. Search can match
a decoded field name and its value together. Pointer array indices are
zero-based.

SQLite filters created from a cell retain its storage type when saved.
In **Table filters**, editing a stored number switches the input to text.
Editing the hex bytes of a text value switches it to binary.

**Filter loaded rows.** Right-click one query result cell and choose
**Keep only this value** or **Exclude this value**. These match the stored
value and type. For example, SQLite text `'42'` is distinct from integer
`42`. Right-click a column header for **Filter loaded rows…** to search
text, enter inclusive numeric bounds or check for NULL. Leave one bound
empty for an open-ended range. Ranges use numeric values only, with up to
1,024 bytes per decimal and an exponent magnitude up to 100,000.
All local conditions and Find must match.

Click a filter's × to remove it, **Local** to see all conditions or
**Clear all** to clear the local filters. Find and database filters stay
independent. Local filters use the original loaded values, stay with that
result or page and never fetch rows. **Export loaded rows** follows the
filtered grid. **All matching** uses the database filter.

**Arrange columns.** Drag the center of a heading to move it, or drag its
edge to resize. A click still sorts. Right-click the heading for **Move
column left**, **Move column right** or **Freeze column**. Frozen columns
appear on the left. Reorder within the frozen or scrolling group and
unfreeze a column to move it back. If the frozen area would leave too
little room, all columns scroll together until the grid is wider.

Open **Grid layouts…** from a header or the Command Palette. Enter a
unique name and choose **Save current layout**. **Apply** restores widths,
order, visibility and freezing. **Reset columns** restores the defaults
and keeps saved layouts. Choose **Delete…** and confirm to remove one.
These actions leave row filters, sorting and database values alone.

**Quick charts.** Right-click a result or use **Query actions → Quick
charts…**. Try the sample shop’s **Best sellers** query. The bar chart
shows sales by product. Switch to **Scatter** to plot sales against units.
Use the X and Y controls to change columns. Line charts follow grid order
and leave a gap when a numeric value is missing. Sort the grid first to
control the order. Each plotted point represents one row.

The chart uses the first 500 visible rows. Numeric axes skip SQL NULL,
text and values outside the floating-point range. Geometry and tick labels
are approximate. Check the grid for exact values. The row list below a
line or scatter plot pages independently of the plot.
Click a point, bar or list entry to select its Y value in the source grid.
Use the list to distinguish overlapping points.

**Profile column.** Right-click a header and select **Profile column…**.
See the NULL rate, distinct non-NULL count and most frequent values.
Frequencies distinguish bytes and storage types, including SQLite text
`'42'` and the number `42`. The range uses finite numbers when present,
otherwise storage type and byte order. For varying numeric data, the
histogram groups plottable values into eight equal intervals from minimum
to maximum. Profiling stops at 20,000 visible rows or 8 MiB of values.
Select a frequent value, histogram interval or the SQL NULL count to show
the corresponding rows. If profiling stopped early, the filter covers only
that sample. Remove the new filter to return to the previous view.

Both tools follow the grid’s sort, local filters and Find results. They use
values before staged changes. Check the row count above the chart or
profile. A table page or partial result covers only part of the database.
Neither tool fetches more rows.

![Column profile of 30 recent orders with 28 distinct amounts](captures/column-profile.png)

**Query this selection.** Select cells across one or more rows and
right-click **Query this selection**. A fresh table grid or verified
editing result uses all primary-key components, even hidden ones. A
keyless table or view matches the selected values, which can return
additional rows. For other query results, Rowboat puts the selected
rectangle in a `WITH` clause using `VALUES`. This avoids repeating the
original query. Ambiguous headings receive unique column names.

To query a related table, open **Related rows…** and choose **Query
parents** or **Query children**. Each selected row must have a complete,
non-NULL key for the relationship. Finish staged changes first. These
commands open an editable SQL tab without executing anything. Select up
to 500 rows and keep the generated SQL under 1 MiB. The draft contains
literal data and follows the usual draft recovery and History rules.
Layouts are specific to the saved connection and verified target. A table
or view also needs the same qualified name and columns. SQL results can
share layouts when their ordered column definitions match. Saving a layout
stores no SQL or cell values.
SQL tabs share the inspector's open state and dock position; each result
keeps its own selected record and inspector search in memory. Table and
pinned inspectors have independent layouts. With the grid focused, Escape
closes the inspector and keeps the selected cell.

If more rows arrive while you search the record inspector, sorting may
move that record in the grid. You can keep typing. Press F6 to return to
the selected cell in its new position.

Use **Show and jump** to reveal a hidden column while keeping the selected
display row. Pin two results to compare by key. A pin preserves the original
source and values in memory. A row absent from a partial input alone cannot
prove a deletion. In **Pinned results**, type into **Find in snapshot** to
filter the pin independently. Press Enter or F6 to move from Find to the
filtered grid. The live result keeps its own search.

**Run & Compare.** Run a query, then change its text or the underlying
data. Choose **Run options → Run & Compare**. Rowboat saves the selected
result, executes the current statement or selection once, and compares
the new result with the saved one. The same parameter and write prompts
apply as for Run. Review any SQL that could write before rerunning it.

The comparison shows SQL/fetch times, added rows in green, removed rows
in red and changed cells in amber. Click a row to inspect both versions.
Rowboat tries matching primary keys or a unique `id`. If it needs help,
choose corresponding columns and a unique, non-NULL key on each side.
SQLite comparisons distinguish a number from text with the same digits.
The comparison shows `42`, `42.0` and `"42"` for integer, real and text
values. Clicking a value copies its original contents.

**Partial inputs** means a row may simply be outside the retained range.
The command needs one statement and space for two snapshots. Each
workspace holds up to eight snapshots of 32 MiB each, subject to the
shared result budget. If execution fails after dispatch, find the previous
result under **Pinned snapshots**. Disconnecting clears the snapshots.

If a click lands while the grid is still updating, Rowboat can clear the
selection. Click the fully visible cell again once the rows have settled.
Check the selection before pasting or staging a change.

![Searching the JSON tree for a decimal value and copying its path](captures/inspector.png)

**Clipboard.** Drag a rectangle, or use Shift with the arrow keys. Hold
near an edge to scroll. Ctrl+C copies TSV. The selection menu also offers
headers, CSV, JSON and Markdown. CSV and JSON require unique, nonempty
headings. Clipboard limits are 10,000 rows, 1,000 columns, one million cells
and 16 MiB. Multi-cell paste previews the destination and any detected
header row. Show hidden columns and restore source order before pasting
across gaps. Staging the preview leaves the database unchanged.

**Selection statistics.** Select two or more cells in a live grid. Click
**Selected**, **Sum**, **Avg** or **NULL** in the status bar to copy that
number. Selected counts all cells. Sum and average use finite numeric
values, including staged numbers, and exclude text and NULL. Numeric-looking
text such as a postal code stays text. The ≈ symbol marks a rounded
average; copying gives you the number alone. Hover for a longer preview
of a clipped total. Large selections update in batches. If a
number exceeds the supported decimal range, the bar reports that limit.

**Copy as SQL.** Select cells or rows and use the clipboard menu, the grid
context menu or the Command Palette. Each command writes SQL to the
clipboard and leaves the database unchanged.

- **Copy as IN list** accepts a single column. SQL `IN (1, NULL)` does
  not match a NULL value. Use **Copy as WHERE clause** for that case.
- **Copy as WHERE clause** combines cells in a row with `AND` and rows
  with `OR`. NULL becomes `IS NULL`.
- **Copy as INSERT** uses the qualified table or view name. For a SQL
  result, replace `"target_table"` with your intended destination.
- **Copy as VALUES** produces tuples in the displayed row and column order.

Check the destination and column list before using the SQL, especially
for generated columns, views and staged values. INSERT and WHERE need
distinct column names. Strings, binary values and identifiers use the
workspace's SQL dialect.

**Edit.** Stage changes from a table, including paste/fill, NULL and binary
values. Use an explicit editing run for updates through a single-table SQL
projection with a complete key. The editing run reserves up to half of the
available workspace allowance, capped at 64 MiB, for original row evidence.
Only the retained, verified rows can be edited. A failed refresh can leave
the prior grid visible read-only. Ordinary runs stay read-only in the grid
even when the SQL itself writes. Review original values, proposed values
and SQL beside the grid before Apply. Update and delete require an unchanged
matching row.
Jump to a conflict, recheck its current value and edit from a fresh result.
Detached drafts need revalidation. An edit applied inside a transaction
still needs **Commit** or **Rollback**. The saved batch remains available
for verification after that choice. Stop during a write can arrive after
the database has accepted it. Read the outcome in the footer or **Jobs**.
An automatic table refresh has its own result; stopping that read cannot
undo the write. If Apply started but its outcome is uncertain, recovery
retains the evidence and blocks blind replay.

![Reviewing the change from open to paid for order 4019 in SQLite. The SQL preview appears beside the grid.](captures/changes.png)

**Transaction age.** The status bar counts from when Rowboat first sees
the transaction open. The timer turns amber at five minutes and red at
fifteen. Failed transactions turn red immediately. Background workspaces
show a **TX** indicator. The workspace switcher shows the color of the
oldest background transaction, with failed transactions taking priority.
Open its menu to check individual times. In **Preferences → Results**,
set warning and alert times from
1 to 1,440 minutes, with the warning first. The colors are reminders.
Only you or the database can end the transaction.

**Jobs and diagnostics.** Open Jobs from Tools or the Command Palette.
**Not submitted** means Rowboat sent no row changes. If the connection
check failed, keep the draft, verify the context and retry the catalog if
needed. Review the batch again before choosing Apply. **Pending commit**
means the changes belong to the open transaction. A completed SQL job can
still be followed by a failed verification. The session status and recent
job outcomes are separate. **Copy diagnostics** includes up to 12 recent
jobs and omits SQL, names, paths, values and server error text. The CLI
and agent tools use separate connections.

**Administer.** PostgreSQL offers activity, metrics, custom dashboards, role
and membership review, grants, effective access, object definitions, namespace
tools and live schema comparison. Automatic sampling polls built-in counters
only while the saved dashboard is visible and idle. Choose an interval of
2–3,600 seconds. Enable and run individual custom SELECTs explicitly.
Definitions are saved; samples and errors stay in memory. Estimates are
available on both engines. PostgreSQL **EXPLAIN ANALYZE** executes the query
and requires confirmation. A function called by a SELECT can write data.
The SQLite designer supports ordinary table, column and index
changes. Operations that would require a table rebuild are limited.
Review warnings and the exact destination before applying a migration.
Catalog access depends on server version and permissions.

## Automation and data movement

Use `rowboatctl COMMAND --help` for exact flags. The following exercise runs
from the extracted package or a built source tree. It creates a small database
and profile store in a new temporary directory and prints their location.

```sh
(
set -eu
demo=$(mktemp -d)
echo "Example directory: $demo"
unset ROWBOAT_URL KEEL_URL KEEL_DATA_DIR ROWBOAT_PASSWORD KEEL_PASSWORD
export ROWBOAT_DATA_DIR="$demo/state"
bin/rowboatctl --database-file "$demo/shop.sqlite" --create query --file docs/examples/shop.sql
bin/rowboatctl profiles add-file "$demo/shop.sqlite" --name Shop
bin/rowboatctl --connection Shop --read-only query --format json-envelope \
  --sql 'SELECT id, status FROM orders ORDER BY id LIMIT 50' --limit 50 --timeout 30s
bin/rowboatctl --connection Shop --read-only query-stream \
  --sql 'SELECT id FROM orders ORDER BY id' --batch-rows 32 --timeout 30s
bin/rowboatctl --connection Shop --read-only export-stream orders --format jsonl --output "$demo/orders.jsonl"
bin/rowboatctl --connection Shop import-stream orders "$demo/orders.jsonl" --format jsonl
bin/rowboatctl --connection Shop backup "$demo/shop-backup.sqlite"
bin/rowboatctl ddl --engine postgres docs/examples/catalog.json
)
```

The first query returns 50 orders. The stream and export each contain all
80 orders. The import previews those rows without inserting them. Use a
suitable empty target or review key conflicts before adding `--apply`.
The DDL example only renders SQL.

- `query` defaults to 1,000 retained rows per result, maximum 100,000.
  In `json-envelope` output, check `ok` and each result's `complete` and
  `truncated` fields. Match positional cells to the ordered column array,
  especially for duplicate headings. Integers and decimals are strings,
  SQL NULL is JSON `null` and binary data looks like `{"$binary":"00ff"}`.
- `query-stream` emits NDJSON events with a default 10,000-row limit.
  Cells use `"Null"`, `{"Text":"7"}` or `{"Binary":[0,255]}`. Check
  `truncated` on each `result_end` and require a final `complete` event.
  A failed stream can contain valid earlier batches.
- For both commands, retention limits allow SQL to keep running. Use SQL
  predicates and `LIMIT` to restrict the result. Check the exit code:
  0 success, 1 execution failure, 2 usage, 124 timeout, 130 SIGINT or
  143 SIGTERM.
- Export selection follows visible column order and staged cell values.
  Loaded export uses original retained rows with local filters, sort and Find.
  All matching streams table predicates and ordering; entire table ignores
  them. Streaming a SQL result reruns the captured eligible SELECT and can
  return different data. The CSV, JSON and SQL palette choices open the
  export form for review. Outputs use new private files; choose an unused path.
- Import accepts CSV, JSON Lines and JSON arrays. Ordinary import parses the
  complete input. Streaming preview checks a bounded sample; Apply verifies
  the source and reads through EOF inside one transaction. Both paths bind
  and execute one INSERT per row. Streaming rejects
  incompatible targets such as tables with triggers. A record is limited to
  1 MiB including its terminator. A successful preview gives no guarantee
  about later rows or database constraints.
- SQLite backup covers `main`; restore replaces the open database contents.
  Resolve other work, including aliases of the same file, before restoring.
  PostgreSQL uses `pg_dump` and `psql` with plain SQL. Only restore a trusted
  backup: SQL client commands and database code may execute. For SSH use
  a DNS hostname and a cached Podman client. Jobs reports progress and
  cancellation; bytes sent are separate from commit acknowledgment.

## Optional AI

AI starts off. Opening the sidebar does not issue a query or contact a model.
Select an installed Codex, Claude Code or OpenCode V2 executable. Review the
prompt, SQL, plan and optional values before sending. Context can contain
sensitive schema names, comments and typed literals. Suggestions remain
passive until you act. A workspace chat allows eight turns and up to 16 KiB
per question. Performance follow-ups have a separate 192 KiB limit for the
complete reviewed context. The app keeps conversations in memory; an
external agent or its provider can have independent retention policies.

Trusted investigation grants additional tools per saved connection. It
supplies a private active-target profile, read-only command instructions
and no session password. New CLI sessions cannot see GUI transaction state
or temporary tables. An agent with shell access can ignore instructions.
Use restricted system and database accounts and only enable investigation
for trusted agents and targets. See also [MCP](MCP.md) for the separate
all-profiles stdio service.
