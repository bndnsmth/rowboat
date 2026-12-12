# Rowboat UX audit: keep the work in view

**11 December 2026** · [Native walkthroughs and fixtures](ux/README.md) ·
[Prioritized backlog and release tests](UX-BACKLOG.md)

**Reading this audit:** E01–E15 and the workflow assessments describe the
pre-redesign build (`976ffc2` plus local changes). The comparisons below include
the [new native workbench](ux/README.md#redesigned-workbench). The
[dialog audit](#dialog-and-menu-audit) covers the subsequent `vnext` pass. For the current
controls see the [user guide](DAILY-DRIVER.md); the backlog tracks which
recommendations remain open.

**Fix execution targeting first. Then give the screen back to SQL and rows.**
In the baseline app I could run a hidden SQL draft from a table cell, run a query
by accepting an empty search, and hide a correct answer with a filter from
another tab. At the minimum window size I could run a query successfully and
see **zero complete records**. These failures matter more than another editor
feature, dashboard, provider or theme.

The benchmark is an investigation: *Why is this invoice open? Find its
customer, check an assumption in SQL, copy the answer, correct one value,
and get back to exactly where I was.* At baseline each step worked in
isolation. Switching steps forced the user to remember context, rebuild it,
or wonder what just happened.

My recommendation: **one visible target, a small set of actions beside the
work, and a reliable way back.** Use TablePlus as the bar for direct
manipulation, Rune for visual restraint, and Rowboat's own execution evidence
and conflict checks to do better than either reference at database work.

## See the difference

Same four-line query, six columns, 100 returned rows, 1280×800, explorer open.
Both sides are native screenshots. Click to enlarge.

| Before: 3 complete rows | Rowboat Dark: 16 complete rows |
| --- | --- |
| [![Baseline SQL and result grid](ux/current-sql.png)](ux/current-sql.png) | [![One document strip, SQL with Run beside the result grid](ux/native-sql.png)](ux/native-sql.png) |

**Table investigation.** Left: a staged change has three routes to Review
and no visible predicate. Right: the predicate, the row and the review stay
together. Review warns that a changed row may leave the filtered view. The
invoice [disappeared after Apply](ux/native-applied.png).

| Before: staged table | Rowboat Light: 21 complete rows with Review |
| --- | --- |
| [![Staged change at baseline](ux/staged.png)](ux/staged.png) | [![Invoice 3 changes from open to draft, with original values and explicit Apply](ux/native-table.png)](ux/native-table.png) |

The approved [SQL](ux/proposed-sql.png) and [table](ux/proposed-table.png)
studies are static design references. The native SQL view moves the first
record from **y=619 to y=322** with 27 px rows and 15 px SQL, at the default
split. At 960×640 the [baseline](ux/minimum.png) clipped the fourth SQL line;
the [redesign](ux/native-compact.png) shows all four and 11 complete records.
These are layout measurements, not timings.

## What changes the release order

`E` numbers refer to the [reproduction log](ux/README.md#native-runs).
**Observed** means exercised in the Linux GUI on fictional databases.
**Source** means a route or risk identified in the working tree. **Target**
means a design decision to test. Prior plans did not count as evidence.

| Evidence | Why a daily user would lose trust | Decision |
| --- | --- | --- |
| **E05 · observed** [Table → hidden SQL](ux/hidden-run.png) | Ctrl+Enter on a selected table cell executed a previously unrun `SELECT 734`. The same chord inside the cell editor stages a change. One keypress separates unrelated intents. | Block hidden execution at dispatch **and** at the execution boundary. No SQL, history entry, navigation or surprise rerun from a grid. |
| **E13 · observed** [Empty Ctrl+P](ux/empty-search.png) | Enter ran `SELECT 71` from the editor. A navigation surface defaults to execution. | Empty search opens recent things; executing commands require deliberate selection. |
| **E12/E14 · observed** [Three statements](ux/results.png), [one-letter query](ux/error-selection.png) | No selection means the whole buffer, even when the caret is in statement two. “Go to error” created a one-character selection, so Run submitted just `m`. | Selection the user made, otherwise the highlighted current statement. All is distinct. Diagnostic highlights never count as selections. |
| **E04 · observed + source** [Missing answer](ux/filter-leak.png) | A new tab returned `42` but displayed nothing. Loaded export consults the same shared filter. A scope bug can survive into a file. | Bind view state to the result, show filtered counts and an immediate escape. |
| **E06/E15 · observed + source** [Export](ux/export.png), [editing attempt](ux/edit-source.png) | A filtered table's stream dialog proposes the entire table. “Run again for editing” above id 1 attempted the newly typed id 2. “All” and “again” aren't stable descriptions. | A result action starts with that result. Name new executions and show the exact changed source. Never infer permission to execute unrelated SQL. |
| **E08/E09 · observed** [Conflict](ux/conflict.png), [recovery](ux/recovery.png) | Good outcome in the database, poor outcome for the operator. A definite SQLite conflict reads like a lost connection and an unknown write. The draft survives as detached JSON. | Keep the difference in view. Distinguish rejected, rolled back, applied in a transaction, committed and unknown by proof, not error text. |

The hidden-run probes used harmless SELECTs. They establish unintended
execution, **not** an observed unauthorized write. Run SQL goes directly to
the database, unlike staged GUI edits. Treat the routing defect as a release
blocker on that basis. The table stream dialog does explicitly disclose and
preview SQL and requires Export; the failure is the offered scope. No file
was written in that walkthrough.

## Where competing workflows win

These are first-party descriptions of the competing workflows, not timed
head-to-head tests. “Win” below means fewer decisions, less lost context or a
clearer contract for the stated task. Keyboard examples use Linux terminology.

| Job | Competing interaction | Rowboat at baseline → decision |
| --- | --- | --- |
| Find a relation from memory | TablePlus [Open Anything](https://tableplus.com/docs/gui-tools/open-anything) understands schemas, relations, routines, saved queries, fuzzy names and opening in a new tab. | E11: the qualified name of an accessible table got zero matches outside the explorer's schema. Search the connected database by qualified or bare name; distinguish *not searched* from *no matches*. |
| Skim five objects, keep two | TablePlus [object tabs](https://tableplus.com/docs/gui-tools/the-interface/multi-tabs-workspaces-windows) reuse clean previews; double-click keeps one. [Sidebar](https://tableplus.com/docs/gui-tools/the-interface/left-sidebar) gives a direct structure route. | Rowboat keeps SQL tabs, but one replaceable table. Make tables, views, definitions and SQL peers. A clean preview can be reused. A modified or deliberately kept document cannot. |
| Run the middle SELECT | TablePlus [highlights and runs selection/current](https://tableplus.com/docs/query-editor/editor-basics); All gets a separate key. The Run control sits at the answer boundary. | E12: Rowboat has a capable statement resolver but makes it a secondary button. Make the safe narrow scope the primary one. Preserve the ability to refuse ambiguous boundaries. |
| Compare three results | TablePlus [result tabs](https://tableplus.com/docs/query-editor/split-results-into-tabs) support labels and pinning. | E12: arrows or Alt+PageUp/Down, one label at a time. Give each result a direct destination, including affected rows, warnings and failures. Rowboat can also compare immutable typed snapshots. |
| Filter by this value | TablePlus [Quick Filter](https://tableplus.com/docs/gui-tools/filter) starts at the cell. | E06: open a builder, create a condition, replace the column, supply the value, apply. Offer “Only `open`” right there. Keep the builder behind Edit filters. |
| Follow a customer, find a field | TablePlus [FK arrows](https://tableplus.com/docs/gui-tools/working-with-table/row) and [column navigation](https://tableplus.com/docs/gui-tools/working-with-table/table) put the route where the eye is. | E07/E15: a remote menu, a relationship chooser, one return slot; End works but the key disappears. Add direct links, jump/hide/freeze and an investigation trail. |
| Select, edit, copy | [Beekeeper Studio](https://docs.beekeeperstudio.io/user_guide/editing-data/) uses familiar selection copy and inline editing. [Postico](https://eggerapps.at/postico2/documentation/keyboard-shortcuts.html) makes common table work keyboard-addressable. TablePlus copies rows with Ctrl+C and cells with Ctrl+Shift+C. | E03: plain copy silently left stale clipboard data. Choose “copy exactly the highlight” consistently across grids. Keep Ctrl+Shift+C compatible. Do **not** imitate discarding edits on sort/filter. |
| Hand results to a teammate | TablePlus [Copy As](https://tableplus.com/docs/gui-tools/working-with-table/row) and DataGrip [data extractors](https://www.jetbrains.com/help/datagrip/data-extractors.html) let the user choose useful representations. | A TSV mode switch and file-transfer menu are different tasks. Provide instant headered TSV, CSV, JSON and Markdown for the visible selection; keep lossless round trips explicit. |
| Review a correction | TablePlus [pending changes](https://tableplus.com/docs/gui-tools/code-review-and-safemode/commit-changes) are easy to preview/commit; Save can instead commit when changes are pending. | Keep Rowboat's separation. **Save SQL must never apply rows.** Make Review and Undo just as reachable, and show the precise transaction effect of Apply. |
| Recover yesterday's query | TablePlus [history](https://tableplus.com/docs/query-editor/query-history) is per connection in the sidebar and includes generated statements. | Rowboat has cross-workspace searchable SQL history, but it replaces the work area. Default to this connection, preview before opening, offer All, preserve separate rules for sensitive generated SQL. |

### What to borrow from OpenCode Rune

I opened the installed Rune build in isolation and used Home, session search,
new session, the model chooser, Preferences, Keyboard shortcuts and Appearance.
The [desktop reference](https://opencode.ai/desktop) also shows review adjacent
to its source. The important details are visible when changing modes:

- **The frame stays put.** At 1440×940 the top strip was about 44 px, with
  the active tab a quiet inset surface. Home and sessions share the same
  shell. Use one row for destination and documents. Keep connection name,
  database, dangerous environment, open/unknown transaction and pending work
  unmistakable. A workspace switcher must expose other workspaces with
  running operations, drafts or transactions without requiring a hunt.
- **Spend contrast once.** In the new session, one input owns the page and
  context sits nearby. In the model picker, hover is subtle and a check
  identifies the current choice. Use one high-emphasis action per active
  area, restrained selection fills, a real focus outline and short labels.
  A SQL editor needs room for work, not a large logo or a centered landing card.
- **Teach at the point of use.** Rune's tooltips include keys. Its shortcut
  page is searchable; Preferences shows layout choices visually. Show keys
  in menus from the actual bindings, examples inside the relevant setting,
  and explanatory text on demand. Never hide scope changes or write effects
  behind a tooltip.
- **Use a list when the user needs to choose.** One searchable chooser with
  a check beats clicking “next” through 14 operators or every connection.
  Small transient menus don't need a second header, resize instructions,
  multiple Close actions and a footer of prose.

## Dialog and menu audit

The biggest recurring problems were hiding the next action below a long
form, making users click through values to discover their choices, and
letting multiple layers respond to the same key. The
[native walkthrough](ux/README.md#dialogs-and-menus) records which paths were
exercised interactively. This inventory also includes source review.

| Surface | Finding and change |
| --- | --- |
| Dialog frame, menus and inputs | Resize help competed with the title and repeated Close buttons. Use one fixed header, a corner grip and independently scrolling content. Rowboat owns the radii (6 px controls, 9 px popups, 12 px dialogs) across palettes. Popups show selection and keyboard focus separately. A menu owns the first Escape. |
| Preferences | A long settings form obscured the difference between a draft and a live change. A section rail separates Appearance, Editor & results, Shortcuts and AI assistant. The palette and typography share a local SQL/result sample. Keep Cancel and Save visible, even on validation failure. |
| Connections, URL, reconnect and namespace | Keep search and actions outside the saved list; identify the engine before asking for fields. Separate session replacement from profile edits. Keep the unknown-outcome acknowledgment beside replacement. Distinguish changing database from filtering the Explorer. |
| Commands, completion, parameters and tab close | Keep the search field in the palette header, split titles from details and give matches a scroll viewport. Show JSON parameter syntax beside the input. Label the SQL buffer that closing would remove from recovery. |
| Templates, saved queries and history | Separate editing a reusable template from inserting the saved version. Put placeholder examples beside the draft. Expose query association, history connection and status as menus. Lead with the connection and shorten timestamps to UTC seconds. Confirm local removals at the item. |
| Cell menu, inspector, filters and related rows | Group copy, navigation and staging actions. Make column, operator, group and type choices explicit. Separate original FK mappings and directions. Keep large values scrollable and action labels visible. |
| Row editor and detached recovery | A typed value could be omitted from an insert. Typing now includes it; unchecking restores the database default. Show the included count and Stage action together. Identify recovery phase and confirm discard. |
| Query performance and AI | Separate plan details, captured SQL and optional assistance. Give disabled AI a direct route to configuration. Keep sharing choices and trusted investigation explicit. |
| Table designer, advanced columns, object and account management | Give the form and SQL review distinct titles, keep long definitions scrollable and separate preview from Apply. Preserve provider warnings and freshness checks. |
| Permissions, schema and result comparisons | Replace the wall of principal buttons with a picker; isolate grant/revoke SQL in its own review. Keep source and destination visible during schema review. Use explicit per-column mappings for pinned results. |
| Import, export, backup and restore | Identify scope, target and format before choosing a path. Keep preview/confirmation actions accessible below the scrolling body. File backup previously focused a hidden restore field, swallowing Escape. |
| Tools, dashboards and metrics | Show file-specific tasks for SQLite. Expose dashboard layout directly and keep editor actions below the form. Confirm removing a metric and its cards. |
| Relationship diagram and workspace close | Share the frame while retaining diagram pan/zoom and keyboard controls. Let close details scroll separately from decisions to keep or discard work. |

Remaining acceptance work is tracked in the [single backlog](UX-BACKLOG.md),
especially keyboard and assistive-technology coverage (UX-36), typed parameter
entry (UX-30), import mapping (UX-33) and server workflows (UX-34/35).

## Daily workflow audit

### 1. Connect, orient, resume

**Baseline.** A new user gets an empty Connections browser *over a dimmed empty
shell*, then another form. The file-engine switch leaves network instructions
and a misleading name ([E01](ux/new-file.png)). Restored sessions are safer
than the presentation suggests: offline drafts survive, and **Connect
workspace** worked without replay. But [E09](ux/restore.png) simultaneously
says Offline, DISCONNECTED, Disconnected, Reconnect, Connect workspace,
“Add a … connection” and “connect … to begin”. A known target looks missing.
The connected header repeats the target and gives healthy Reconnect more
prominence than several everyday operations.

**Target.** On first use, make Connections the page. Offer **Open SQLite
file**, **Paste connection URL**, **New server**, **SQL draft**; put the most
likely next action near the heading, not at the opposite end of a blank list.
On return, search recents by name/group/target, with clear environment and
read-only labels. Show the actual endpoint/file on ambiguity, on demand and
before risky operations. SQLite starts with the file, derives an editable name
and separates Create from Open. Server forms reveal TLS/SSH as sections;
keep Test, accurate validation and keyring choices. No silent connection on
restore. A recovered draft needs one named Connect action and a secondary
Change settings route. Only unfamiliar or invalid targets warrant a full form.

**Engine distinctions matter.** PostgreSQL explorer schema filtering does
not set `search_path`; a MySQL database switch changes execution context.
SQLite files can share a basename and attachments are session-local. Label the
explorer scope and execution target separately whenever they diverge. Preserve
the original target on old results; never relabel one after a switch. Make
production and read-only recognizable by words or symbols as well as color.

### 2. Navigate without losing an investigation

**Baseline.** SQL tabs, workspaces, split editors and satellite windows are useful.
They sit beside a different navigation model for tables. Opening B replaces
A's filter, data and sort; re-clicking clean A clears selection and widths
and reloads it. Switching SQL tabs also clears widths and the sort indicator;
the local row sort mutated the result. History, Saved and Tools replace the
work surface. `can_leave` blocks many transitions with pending changes or
busy work, even when the intended next step is just inspection. A single
relationship return stores a row and filter, and reselects column zero only
on an exact row match.

**Target.** A workspace owns a session; a document owns its view. Single-click
previews, double-click/Keep retains, identical opens focus, Refresh refreshes.
Back/Forward traverses table → parent → child → SQL and returns to the same
filter, page, widths, horizontal position, cell, inspector and focus. Re-find
rows by proven key and identity; never select the old ordinal after a change.
Keep metadata and position when evicting heavy data. Mark stale views and
require explicit refresh after invalidation; never replay arbitrary SQL.

Let people look around while a draft is parked. Start with cached inspection
and local SQL text, not concurrent writes. Until ownership and recovery are
proven, keep one bound change set per workspace, expose **Return to 1 edit**
and block incompatible actions with a reason. A handy tab model must not
silently open extra connections, transfer a transaction, or weaken key checks.

**Finding things.** Ctrl+P and Ctrl+Shift+P reach the same mixed palette.
Search sorts substring matches against `schema.name`, caps at 80 and
reconstructs details including saved SQL. Explorer pages cover 200 loaded
objects. Split entry intent: Ctrl+P is objects, documents and recents;
Ctrl+Shift+P is actions. Use the same search component and action registry.
Match exact qualified names, then exact bare names, then prefix/token/fuzzy.
Include schema, kind, signature and workspace; never silently jump database.
Make partial/permitted coverage explicit. Do not enumerate every server,
fetch table rows to show Structure or load definitions just to type a search.

### 3. Write, run, understand what ran

**Baseline.** Scope resolution, last source, split focus, completion, snippets,
parameters, plans and streamed results all exist. The UI shows a current
range even when the prominent button says Run all. Query menu, button,
keyboard dispatch, palette, export and Explain are separate routes. `RunSource`
already captures the buffer, byte range, submitted SQL, engine and session.
“Run again for editing” and editor-based export/Explain derive fresh selection
or buffer instead. On the restricted MySQL fixture, edit proof failed before
execution and the valid result disappeared (E15). “Read-only” on a SELECT
grid can also be mistaken for a read-only connection.

**Target.** A subtle gutter span shows the one statement being addressed.
Primary Run reads **Run selection** or **Run current**; the split menu
offers **Run all (3 statements)** when unambiguous. No fallback to a broader
range. Editor commands use current text. Result commands use the recorded
source, or say **Run changed SQL…** and show the difference first. Old data
stays labeled “Previous result” if a new attempt fails. “Grid: view only”
is distinct from “Connection: read-only”. A missing proof should say *what
is still possible*: “Can't verify this result for editing. View the previous
result or open the base table.” No blanket advice to grant privileges.

For repeated editing, keep passive completion quiet, make explicit completion
authoritative, support fast comment/uncomment, find/replace, selection format
and a direct jump from identifier to definition. Test quoted identifiers,
aliases, paste, IME, large scripts and snippet Tab behavior before adding
semantic suggestions. Replace the common parameter JSON chore with named,
typed fields, NULL and last-used **in-memory** values; keep raw mode for
power users. Defer a full language server until these tasks are measured.

**While running.** Anchor Cancel where Run was, show elapsed time and first
rows without losing the editor. Let the user keep typing, inspect a retained
snapshot or work elsewhere. Distinguish *waiting for server*, *receiving*,
*retention limit*, *cancelling*, *cancelled*, *failed*, *verifying session*
and *outcome unknown*. One status belongs to one operation. Completion of a
statement, a batch and a transaction are three different facts. Preserve
completed results even when a later statement fails.

### 4. Read, narrow, pivot and copy

**Baseline.** F6, range extension, exact numeric sort, row virtualization,
key-aware edits, JSON exploration and lossless TSV are real strengths.
But finding one kind of row can require typing data already on screen.
`status = 'open'` took five pointer targets (Filter, Condition, column,
value, Apply), Ctrl+A and two typed strings. The initial operator cycles:
`IS NULL` takes eight advances, `BETWEEN` twelve. After Apply the actual
predicate disappears. Search within a SQL result is client-side; table
filtering is server-side. These are visually too similar for such different
effects.

**Target.** Right-click or use the context key on `open` → **Only 'open'**,
**Exclude 'open'**, **Filter by status…**. Typed predicates appear as removable
chips with AND/OR preserved in a popover. Keyboard entry supports field
autocomplete, labeled operators and appropriate value controls. Advanced
groups, presets and parameter binding stay intact. **Find in 100 loaded rows**
never issues SQL. **Filter table** explicitly does. Label “0 match · Clear
find” separately from “Query returned 0 rows”.

**Sorting and paging.** Header sort currently toggles two ways, with one
server key and no automatic PK tie-break on a chosen non-unique sort.
Local result rows are reordered in place. Default table ordering can use
the PK, and core already fetches an extra row; the GUI enables Next by row
count alone (E10). Ordinary paging looks like a resource limit (E06). Use
asc/desc/clear, Shift-add sort priority, stable key tie-breaks and distinct
server/local labels. Separate “more rows exist” from “bytes prevented a
complete page.” Do not skip unretained rows or promise snapshot consistency
under concurrent writes. Avoid an automatic `COUNT(*)`.

**Wide rows.** Widths start at 150–290 px even for a tiny integer.
On MySQL, End revealed column 74 but the primary key was gone. Opening
the [inspector](ux/inspector.png) hid the selection, started at field 0 and
showed Copy value / Copy path twice for scalar values parsed as JSON.
Fit from a bounded sample, align numbers, freeze keys, jump to a column by
name, and preserve widths by column identity. The record pane should follow
the selected field, not just the row. Make each scalar a compact name/value
line; expand long text, JSON or binary when requested. Keep exact copies and
bounded previews. Mark SQL NULL, empty text, JSON null, binary and truncation
without turning every value into a badge.

**Clipboard.** Live Copy cell and Copy selected range call the same routine.
The pinned grid has its own Ctrl+C path. A normal user will paste whatever
was already on the clipboard after E03. Give the focused grid Ctrl+C/V,
drag selection with edge autoscroll, Shift extension and context actions
anchored at the clicked cell. Never hijack editor or form shortcuts. If the
value is truncated visually, copy the complete value. Preview ambiguous
paste dimensions and multi-row effects; stage only. Show “Copied 2 × 2”
briefly in place.

### 5. Correct data and recover gracefully

**Baseline.** Inline staging worked, including the important distinction between
Enter in a cell editor and Run SQL. The review already has Remove, SQL and
originals. But one tiny edit takes over the page; the same Review count is
repeated in several places. Switching context can require giving up the
draft. A named Duplicate row action is claimed in [feature coverage](FEATURES.md)
but I could not find a direct GUI route in the grid, menus or palette.
Verify it or correct the claim. Copy/paste into existing cells isn't Duplicate.

**Target.** Keep simple edits in the grid. Tab stages and advances, Escape
cancels input, Undo reverses local stages. Context actions for NULL, empty,
default **where supported**, foreign-key lookup, paste/fill, duplicate and
delete say exactly what they affect. Keep one **Review N** action. Open a
side diff with the key, before/after, navigation to row, Undo and expandable
SQL. An insert needs deliberate keys/defaults; never clone generated values.
A bulk action shows count, scope and conflicts before Apply. Keep explicit
review for writes; remove clicks *around* it.

The highest-value upgrade is a good **failure path**. In E08 the database
was right. `finish_apply_marker` detaches any batch not confirmed in
autocommit and clears the live changes. The recovery UI allows evidence copy
but not replay of `ApplyStarted`. Keep that constraint. Surface the outcome
the adapter can actually prove, with the three values together:

| Outcome | What the user should see | Action |
| --- | --- | --- |
| Known stale row and confirmed rollback | `Invoice 3 changed elsewhere. Nothing applied.` Original `open` · Database `sent` · Yours `draft`. | Inspect current row; discard my draft or **start a new edit** from fresh data and review again. |
| Applied inside caller transaction | `1 change applied to this transaction. Not committed.` | Commit or Roll back in persistent session controls; explain what else is in scope. |
| Connection lost before acknowledgement | `Outcome unknown. This batch will not be retried.` | Keep evidence, inspect exact target, reconcile; no automatic replay or “try again” write. |
| SQL typo | `Column “mistyped” doesn't exist` beside the source; location only if trustworthy. | Move caret, edit, run intentionally. No Reconnect. |
| Cancelled by user | `Cancelled · 1 earlier statement completed` **only if proven**. | Inspect retained results and transaction state. No failure toast for a normal cancel. |

### 6. Keep, share and inspect the answer

**Save and history.** Draft recovery, a saved query identity and a file path
are valuable separate concepts. The baseline exposed all four Save variants
on every run. Give a bound document one
Save command and a clear dirty indicator; ask for a destination once for an
unbound draft. Keep Save As and Save a copy in the menu. The baseline close
guard checks nonempty text, not just unsaved differences. Close unchanged
documents quietly and support reopen without running. Preserve external file
fingerprint and saved-copy conflict checks.

History showed nanosecond UTC time strings, a cycling connection/status
filter, and **Clear history** directly above matches. Its handler cleared
the entire shared history immediately, independent of filters. Saved-query
Delete also warrants a reversible path. Use readable relative time with exact
time on demand, a connection-first scope, previews and an explicit distinction
between deleting selected entries and all profiles. Preserve intentional
deletion; do not keep a hidden sensitive archive.

**Export and import.** In E06 the user wants 150 matching invoices. Loaded
rows gives **100**; Stream all proposes **450**. Neither expresses “all
matching.” Start with **Selection**, **Shown**, **All matching** and,
separately, **Entire table**. Show which choices execute SQL and whether data
is original or staged. A SQL result with changed text is not a request to
execute the new buffer. The stream service starts a query before validating
the shape of returned results; a bad file outcome cannot undo executed SQL.
Preflight admissibility and enforce a read-only execution contract, or limit
the route to loaded data. At baseline the loaded path wrote directly, whereas
stream publication was protected. Align their guarantees. For import
keep full-tail validation and file fingerprints; add header mapping, typed
sample, exact row/column errors and a path to correct problems before rescanning.

**Pin and compare.** Remove zero-pin memory accounting from both workspaces.
Keep Pin on the result, a named snapshot with source/time/scope, switch or
compare when pins exist. Already inferred unique column matches and common
keys should start the diff. Ask for mapping only for uncertainty. Mark
incomplete comparisons, and never describe “absent from this page” as a
confirmed deletion. Show memory usage when managing pins or nearing limits.

### 7. Put specialist tools where the question starts

These are primarily **source-reviewed** paths. They are important to the
product, with less evidence for giving them space in every session.

| Surface | Baseline strength and friction | Target |
| --- | --- | --- |
| Structure, definitions, diagram | Columns/keys, Copy DDL, supported alterations and a bounded FK neighborhood exist. Structure mixes inspection, warnings and destructive actions; related views live in different tools. | Open Structure directly without fetching rows. Search columns/keys/indexes; jump from cell, identifier or plan to definition and back. Put changes in Edit structure with reviewed SQL. Keep unsupported/partial metadata legible. |
| Plan and tuning | Captured query, estimate vs execute, collapsible nodes and provider-aware details. Explain uses editor selection or buffer. | Explain the highlighted scope or labeled prior run; jump from expensive node to relation. Distinguish cost units from measured time. Separate and explicitly name **Execute ANALYZE**. |
| Schema comparison, roles and access | Same-engine checks, typed patches, effective-access evidence, review and freshness checks. Exact typed names and broad forms require context switching. | Pick from known objects; keep source → destination fixed and visible. Focus on changed/unsupported items. Unknown is not denied. Show implicit commits and partial-apply risk before applying. |
| Activity, metrics, backups and restore | Capability-aware tools, dashboards, custom manual queries and recovery safeguards exist. A tool directory competes with object-specific tasks. | Open from the connection or command search. Group by inspect/change/transfer. Show job progress and ownership without covering the editor. Keep restore separate from export, and transactions visible. |
| AI, CLI and MCP | Optional assistant with reviewable context and explicit trust. The always-bright AI entry competes with Run. CLI/MCP operate separate sessions. | Keep one quiet entry; offer Explain error/plan or selection contextually. Preview what leaves the app. Never silently send values, run a suggestion, or imply separate sessions share a transaction. No new AI dependency for a daily workflow. |
| Appearance, accessibility, keyboard | Themes, text preferences, resizable dialogs, focus repair and some labels exist. Grid keyboard handling, menus and keymap are separate. Native screen-reader quality is unverified. | Searchable shortcuts, platform conventions, visible focus, high-contrast state cues and a keyboard route for every direct manipulation. Test assistive output and large type, not just theme screenshots. |

## Proposed screen contract

| Region | Always | Conditional or moved out |
| --- | --- | --- |
| Window strip, ~44 px | Target switcher, Back/Forward, current workspace's documents, New, search | Other workspaces via quick switch; surface transaction, attention or background work even when inactive. Healthy Reconnect moves to target menu. |
| Explorer, ~224 px default | Find object, namespace, populated groups, saved/history entry points | Collapse or resize. Count near group, load as needed. Tools and preferences in a quiet lower section. No Database/SQL mode buttons to find a tab again. |
| Editor | Full-width text, scope marker, one action bar at divider | Save follows identity; menu holds variants. Context, parameters, split, explain and formatting remain reachable. No placeholder comment as document content, no “Locate issue” on blank. |
| Results | One 40–44 px strip with name/count/time, local Find, Inspect, Pin, Export; compact column headers | One result needs no `1/1`. Many get tabs. Reveal source, details, mapping and edit eligibility on demand. Show changed source, partial data, stale results or target mismatch explicitly. |
| Table | Data/Structure, filter, add, refresh, context menu, direct FK route | Predicate strip only when active. Review only when pending. Column tools on headers. Inspector/Review occupy one optional side area, not another page or stack of bars. |
| Status | Session write policy and transaction state; contextual selection or page | One answer for one question. Timing breakdown on request. No duplicate fetch summaries, idle recovery prose or global error message from another tab. |

**Layout rules.** Use existing theme roles. One recessed navigation surface,
one work surface, hairline section boundaries, 4/8 px spacing rhythm, 12–14 px
interface type and user-controlled monospace. Avoid a border around every
action. Preserve a clear active-cell outline; a single color must not have to
communicate focus, warning and selection. Use consistent 28–32 px targets for
dense desktop controls. Long identifiers get full-text access and copy.
Reveal keyboard hints on hover/focus. Never make a critical action hover-only.

At 960×640, collapse optional labels and move secondary commands to a menu
**before wrapping**. Show a drawer for details if a side pane would hide the
active cell; preserve the row/key in view. At 1280×800 use the proposed
layout. On a larger screen, return the extra height to rows and SQL, not
more toolbars. Preserve user split/zoom choices; allow maximize editor,
maximize results and restore. Empty results should surrender unused space.

## What could put Rowboat ahead

**A reversible investigation.** Start at a failed payment, follow an FK,
open a related query, compare a before/after snapshot and return to the
original cell. Each step keeps its location, source, scope and freshness.
“Where did this number come from?” is answered by one action on any grid.
Reusing that evidence for a safe export, plan, comparison and conflict diff
is more valuable than four independent wizards. Keep the trail local to the
session, bounded, and free of automatic SQL replays.

**Cut before adding.** Remove redundant controls, inert accounting, carousel
selectors, unconditional reassurance, generic Reconnect suggestions and
duplicate paths that mean slightly different things. Defer dashboard
expansion, saved diagram layouts, arbitrary toolbar customization, a plugin
marketplace, a new theme collection and speculative AI automation. Revisit
only after observed failures in the [daily task suite](UX-BACKLOG.md#release-scorecard)
justify them. Keep native performance, typed data, honest limits, reviewed
edits, bounded snapshots and recovery as constraints on every redesign.
