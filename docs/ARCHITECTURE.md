# Rowboat architecture

`rowboat_blood` is the shared library. `ctl` and `desktop` are independent
entry packages. The desktop never needs to launch the CLI for normal
database operations. The optional investigation mode gives an external
agent a command to use.

## Source layout and engine selection

`model.blood` defines shared types. The directories under `src/` group
code by domain within the same package. `ctl/main.blood` calls `control`
in `src/cli/`, which can start the MCP server in `src/mcp/`.
The desktop uses worker jobs in
`src/workbench/` and keeps window state, message routing and views under
`desktop/`. Both entry points use `src/connections/` for profiles and
transport, `src/query/` for SQL analysis and `src/database/` for execution.

`engines.blood` maps each executable `Engine` to a pure `EngineDescriptor`.
A stored `ProfileEngine` can also represent an unavailable engine.
The descriptor selects a driver for the live protocol and providers for
individual operations such as catalog reads, DDL, edits and backup. Sharing
a driver need not imply sharing those providers. Optional server tools and
their supported actions are explicit. `supports` answers offline availability;
live operations still check permissions, session state and target identity.
See [Adding a database engine](ENGINES.md) for the registration and test checklist.

## Boundaries

- **Effects.** Reads and writes declare `needs` and typed `fails` sets. The
  entry points provide real system layers. Database work depends on the
  `Database` service. `Connected` borrows a linear `Session` and `Ticket`
  and needs `Drivers`, `Events` and the clock. In `src/catalog/`,
  `adapter_catalog.blood` selects `PragmaCatalog` or `PgCatalog` to supply
  `Catalog` over `Database`. The caller owns the transaction scope.
  `Credentials`, `ColumnLookup`, `Events`, `ImportRows`,
  `Progress`, `Advice` and `CompareProgress` let callers change how work is
  observed or performed without passing around a global application context.
- **Input.** `arguments.blood` uses `@derive(cli.Command)`, `cli.Value` and
  refined numbers for the public command tree. Presence records distinguish
  missing flags from explicit values. `std.Json` records and tagged unions
  represent wire formats. A portable profile never owns the session secret.
  Checked engine, file mode and offline variants keep the meaning of a
  profile explicit. `prepare_cli` handles argument parsing and defaults in
  the environment snapshot. `CliStart.Exit` returns help, version or an
  argument error without starting the task pool. `CliStart.Run` supplies
  parsed arguments to `control`. Driver isolation precedes worker creation
  and the separate macOS Keychain helper.
- **JSON.** `decode_document<T>` checks for a single complete document,
  rejects invalid surrogate escapes and permits up to 127 nested containers.
  The `std.Json` implementation for each type owns its field rules.
  `ordered_json` gives parameters and assistant messages their original
  object key order and the last value for a repeated key. It reads number
  tokens through `DocNode.raw_bytes` to avoid rounding through `f64`.
- **Queries.** `Session.run` creates a `Collector` in `database.blood`.
  Statements share the byte budget. Each result retains or streams a
  contiguous prefix and continues counting rows after truncation.
  `drivers.blood` dispatches to `sqlite.blood` or `postgres.blood` to run
  statements and decode cells. `sql.Query` and `sql.Val` keep bound values separate from
  quoted identifiers. PostgreSQL uses libpq for transport and the Blood
  `pg` codecs for binary values. Read-only Parse/Describe can recover
  metadata for empty results without executing the submitted SQL twice.
  A checked PostgreSQL read waits for the matching completion tag, row
  count and ReadyForQuery before reporting success. Parse and Describe can
  share a Sync. Execute and rollback have separate acknowledgments so a
  later success cannot hide a bad intermediate transaction state.
  Bundled libpq can return up to 32 already buffered rows per result. It
  delivers an underfilled group before waiting on a partial next row. Stock
  libpq uses single-row mode. `PgCleanup` distinguishes cancellation,
  retirement and a fully drained exchange.
  SQLite retains storage class evidence for editing.
- **Delivery.** `Buffered`, `Collected`, `NdJson`, `Progressive` and
  `ExportFile` implement `Events`. `Delivery` distinguishes a retained
  response, a stream that transfers row ownership to its sink and an
  `EditStream` that also retains a bounded copy for optimistic checks.
  Streams announce a schema, move row batches to the sink and send `end`
  only for a finished result. Sink errors stop execution.
  The worker validates the editing hint independently before submitting
  user SQL. A rejected hint never reaches History. The UI can display a
  previous result read-only when a new editing run fails. A failed statement can still have
  delivered complete earlier batches. Terminal state and successful commit
  are distinct. The workbench tags submissions and replies with workspace,
  document and serial, and binds edits and SQL exports to their actual run.
- **Native surface.** `src/database/native.blood` separates startup-only
  `DriverSetup` from the shareable `Native` bindings. Both entry points
  isolate libpq environment defaults before starting workers.
  `native/bridge.c` handles ABI conversions, callbacks, cancellation and signals.
  Keychain and font enumeration use platform APIs. Blood's `ui`, `ui.app`
  and `pg` sources are materialized by `scripts/upstream.sh`. Host patches
  supply pointer buttons, fallback glyphs, window activation, accessibility,
  input method events and the desktop identity. Linux renders with wgpu;
  macOS uses the framework's native Metal host. The Keychain adapter resolves
  its SDK-typed symbols on first use and fails closed if any are missing.
  `AppKitAppearance` runs on the main thread. The font picker discovers
  installed families when needed, including during restoration of a custom
  face. Unchanged faces keep their existing bindings.

## Ownership and recovery

The linear `Session` in `src/database/drivers.blood` keeps its engine and
serial alongside the native handle and `LiveDriver` resources. A borrower
can retire the handle by atomically clearing it before closing it. Disconnect
then releases the SQLite callback guard or PostgreSQL route and leaves a
detached session for recovery. Close consumes the session. Repeated
retirement cannot close the handle again.

`desktop/main.blood` runs `ui.app.Runner`. Views describe controls and
messages; update functions validate those messages against the current
workspace before dispatch. Worker scopes own bounded channels, driver
sessions and helper processes. Each workspace's database requests are
serialized. Another workspace can keep its own transaction open. Queued
and active cancellation registrations share a mutex. A retired PostgreSQL
handle cannot be handed out again. Cleanup must confirm the expected
protocol boundary before reuse.

`Runner.with_slot` borrows an existing window for geometry, focus and theme
updates. Slot order is stable and missing windows can defer a focus request.
`WindowView` carries one of a manager binding, a document binding or no
binding. The frame's original evidence travels with the message. Idle turns
avoid rebuilding assistant scope. A change of connection or sharing policy
invalidates the outstanding request before a reply can reach the conversation.

One saved profile owns at most one retained workspace. The Connections
browser filters and sorts indices into the current profile list. Each
projection has a serial; a late click cannot select the new occupant of a
row. Quick Open restores the owner offline and presents `LoginReview` in
its window. A saved-profile form uses the main window. `ManagerView` pins
input to its form, page, engine and section while still admitting successive
keystrokes from one frame. A portable file action also carries the displayed
path revision. The filesystem worker returns a typed preview. Import merges
that exact set of records, even if the original file has since changed.
Export claims delivery before exclusive publication and guards close until
the receipt arrives.

`SessionOwner` ties a replacement to the workspace, session generation and
host. Old UI actions cannot dispatch SQL across the handoff. A probe gets
a disposable session; even the Retry button distinguishes testing from
connecting. The worker rechecks transaction state, probes an idle PostgreSQL
backend and verifies the candidate before retiring the previous session.
`ReplacementReview` binds consent for an uncertain outcome to the old
session, form revision, result and staged changes. The checkpoint must
succeed before replacement can detach the old evidence. `claim_delivery`
resolves a race with cancellation under the mutex used to register the live
ticket. Connecting through SSH uses a private OpenSSH Unix socket. For TLS
the Blood relay checks both ends of each connection against the live libpq
socket. External backup clients have a short-lived loopback forward.

`TransactionMode` distinguishes manual, read, write, snapshot and restricted
catalog work. `with_catalog_scope` runs directly or opens a transaction
and rolls it back on exit. PostgreSQL snapshots use repeatable read;
restricted catalog work also sets the local search path to `pg_catalog`.
A cancellation check precedes COMMIT. Once submitted, the
protocol exchange has an independent 30-second deadline; rollback cleanup
gets 10 seconds. `pg_control.blood` checks the ordered `PgReceipt` sequence
and final transaction state independently of ordinary query results.
A lost or ambiguous acknowledgment cannot authorize a retry.

`TransactionPolicy.read_scope` chooses isolation by `CatalogRead` purpose
and transaction state. On an idle session, `with_catalog_read` takes a
snapshot for page, Structure and relationship reads. SQL destination checks
and optional foreign-key hints can run directly. Inside a caller transaction,
SQLite reads run directly; PostgreSQL protects these reads with a savepoint,
then rolls back to it and releases it. This protects pending writes and role
settings if metadata access fails after a query or before Apply. A hint
lookup can ignore a denied query, but must propagate cleanup failures.

`Database.savepoint` checks the operation ticket before dispatch. Creation
and cleanup use independent 10-second control tickets. This matters when Stop races the
server's reply: another savepoint with the same name can belong to the
caller. A missing or mismatched PostgreSQL acknowledgment retires the
session before a second control could target the wrong savepoint.

Each `ContextRequest` records the verification policy when the workspace
queues the job. `Identity` asks for the SQL destination alone; `Catalog`
also carries the requested Explorer scope. A worker cannot change the
policy for the next job by completing a request the UI will discard.
`ContextCheck.Identity` updates only the SQL schema and epoch. A complete
`Verified` snapshot also publishes the Explorer. A catalog permission or
size error can fall back to an independent identity check. In that case
`Explorer.unavailable` discards partial lists and keeps the selected scope
with a warning. Ordinary SQL then requests only identity until the workspace
accepts a successful discovery. A failed identity check blocks execution
and browsing. If the physical connection survives, the user can request
verification or roll back an open transaction. If verification discovers
that the selected namespace disappeared, SQL results are delivered before
obsolete table tabs are cleared. An editor batch that ends a transaction
releases its private table page while retaining the layout for a fresh read.

If discovery, Refresh or post-query catalog verification reaches its
deadline, `Ticket.recheck_catalog_identity` gives the identity read one
five-second budget. It requires an idle session before and after the
catalog read and verifies the original destination again. Restarting
the deadline keeps any Stop request on the same ticket. An explicit
namespace selection always requires a complete catalog. A timed-out
read never authorizes a new namespace or a replay of SQL.

`SessionStatus` distinguishes offline, connected, unverified and lost
sessions. The workspace retains ownership through a lost connection until
replacement is acknowledged. An unknown transaction retires the physical
connection immediately. `JobKind.outcome` distinguishes an unsubmitted
edit from an unknown caller transaction and preserves a confirmed receipt
if later verification fails. The Jobs clipboard renders typed records
without copying the workspace status, SQL, error text or destination.

`src/edit/changes.blood` keeps serializable row intent separate from executable
evidence. Apply checkpoints an in-progress record before dispatch.
`changes_apply.blood` rechecks keys and metadata under lock, binds values
and verifies the affected count. `TransactionPolicy.edit_scope` requires
an owned write transaction for query results. Table edits can also use a
savepoint in a healthy caller transaction; release leaves the caller
responsible for commit. Loss of the final acknowledgment leaves an unknown outcome
even if later cleanup succeeds. Recovery deliberately cannot recreate edit
authority from serialized JSON. If the preflight fails, verification may
retry the existing scope with a staged batch. It cannot move the batch to
another namespace or submit a write. A new Apply action is required.

`Checkpoint.records` reads the versioned wire format. It accepts evidence
that has no safe path back to a write. A missing phase means `ApplyStarted`.
The recovery dialog binds Copy, Discard and the worker response to the
complete displayed checkpoint. `Checkpoint.lookups` can validate a whole
batch with no `Database` effect. It checks column membership, explicit
non-null keys, duplicate rows and the budget for each typed filter before
the worker takes a snapshot. The worker independently checks its live
destination, table definition and original values. Only a fresh
`EditCapture` can supply the evidence for a new `EditBatch`.

`RecoveryReview.Page` uses primary keys to find the verified originals in
the open page, checking cell bytes and SQLite storage classes before
changing the batch's row indices. `RecoveryReview.Checked` supplies just
the checked originals when a page is unavailable or incomplete. The sheet
marks that coverage for display, navigation, pins and transfers. Both paths
keep the existing browse request. A changed document, Stop, close review
or hidden workspace can withdraw the result while the physical session
still reports its transaction state.

The live SQLite profile records the observed main database separately
from the configured path. A table layout digest includes device and inode.
Existing symlinks are followed when checking the configured name, and a
separate VFS check detects a moved file. `target_digest` and `edit_binding`
omit the optional desktop `safety` settings. The latter omits them before
serialization because edit bindings depend on the exact JSON field order
after the three cosmetic fields are removed.
Removing a field moves the last entry into its slot. These
checks cannot distinguish a replacement PostgreSQL server that presents
the same observable identity and data.

The worker returns `TransactionReceipt` for a confirmed manual Begin,
Commit or Rollback. `PrimaryOutcome` keeps the status of the write or
transaction visible through the automatic read that follows. Jobs records
the operation and the read separately. A late Stop can withdraw the page
without changing an acknowledged write.

Startup loads application state and locked recovery independently. A failed
read preserves the other source. Local persistence requires a lock and two
successful reads, so a degraded startup cannot overwrite the damaged file.
An unavailable connection keeps its original ID on the recovered SQL.

`StateWriter` handles History and the last connection. It accepts one
snapshot at a time and coalesces later changes in the UI. Explicit changes
use the `StatePublication` service. Its `OrderedState` layer consumes any
older receipt, then publishes the complete candidate before making it
visible. A failed explicit change never enters the next automatic save.
The independent `ArchiveWriter` receives version-6 session snapshots on a
bounded FIFO. A `FrameUpdate.Display` repaints newly arrived rows without
scheduling a checkpoint. A transition still schedules recovery when several
replies arrive together. `ArchivePurpose.Recovery` releases the submitted
snapshot after writing. Only `.Close` returns the exact archive in the
receipt for comparison with the live close decision.
Separate errors let an archive warning persist across a
successful History write without hiding the result of a query or Apply.

Close decisions bind a typed choice to the displayed evidence, owning window
and close epoch. Ordinary close waits for state publication and a matching
archive receipt. Revoking a pending Discard enqueues a compensating snapshot
of the live state. The recovery worker drains accepted writes on shutdown
even if the state writer has stopped. Apply and replacement of an uncertain
session have explicit durability barriers. The archive carries SQL, bindings,
layout and detached edit intent. Results, passwords, parameter values and
execution authority stay in memory.

`Workbench.restore` reconstructs saved workspace order before assigning
local document IDs. Unassigned drafts and profile IDs missing from the
workspace list follow the explicit entries in stable
order. `Archived.append` remaps active tabs, split partners, cursors and
bindings together on publication. `WorkspaceView.table_slots` contains
the increasing positions of table documents among the SQL buffers. Older
archives with no slots put tables after SQL. `pinned` counts the leading
pinned documents. Dragging a tab changes its position while preserving
the IDs used by split panes, workers and outstanding edits.
An explicit startup file has its own
`StartupRun` bound to its workspace, document, SQL text and edit revision.
**Try Rowboat** checks the full saved connection list before dispatch and
again before publication. A worker reserves a new private SQLite file,
verifies its identity and loads the sample shop in a transaction. The
profile and three saved queries share one state publication. The first
query uses `StartupRun` with an additional destination check against the
file created by that job. Recovery carries no permission to rerun it.

Saved table recovery has two worker steps. `ResumeTable.check` verifies
the actual database, catalog entry and ordered column signature. The UI
accepts the receipt only for the current `ResumeRequest`, physical session,
host and displayed document. It resolves a saved filter from the current
state. `TableReset` binds any decision to proceed without that filter to
the reason, object kind and column digest. A Structure tab stops here. For
Data, `TableView.load_page` rechecks the target and columns inside a read
snapshot. A hidden workspace, Stop, a changed filter or a new document can
prevent publication. The original view remains recoverable until a complete
replacement page fits. A rejected receipt still updates session health.

Ordinary Data requests carry `TableData`, a bounded grid and optional
`Structure` from the same read. The PostgreSQL metadata query gathers keys,
indexes and definition evidence together. Raw foreign-key column names
remain separate from display text. Optional definitions can be dropped to
fit the workspace allowance. `TableRequest` checks the document, session
generation, execution, view and exact page predicate before publication.
Relationship history moves only after the destination passes these checks.
`TableVisit` separates a local view switch from a new read. Parking another
table releases both its rows and definition; the in-memory selection witness
is bounded to 64 KiB and requires an unchanged unique row with a complete
non-null key.

## Desktop interaction

The Connections chooser enumerates `engines()`. `desktop/app/ui_capabilities.blood`
combines descriptor capabilities with workspace checks for individual
actions. Staging and Apply use the same transaction policy as the worker.
`ConnectionEditor` selects the form, and `ExplorerScope` distinguishes a
server reconnect, a local attachment and a schema filter. Saved profiles
retain the exact imported database and username until each field is edited.
`DocumentView` binds queued events to their visible tab, mode, session and
current dialog. `ExecutionView` checks the displayed operation, pane and
transaction state. Run and parameter entry also check the editor source,
caret and selection. A replacement text document can reuse a revision
number, so source comparisons include the text. A result's `RunSource` and
`ResultTarget` retain its provenance even after the editor changes. Export,
snapshot and review actions check that provenance and the displayed grid
projection. SQL file tasks carry a `TaskKey` and operate on the filesystem
without a database session. A delayed save advances only the baseline of
the submitted version.

`RunCapture` separates three kinds of evidence. A `Linked` execution owns
the editor text and range, parameter snapshot and submitted SQL. Both
the document and the submission must fit their respective 1 MiB limits.
`Result` retains just the exact submission for a pin or consented sharing.
`Omitted` preserves the reason, with no SQL or permission to substitute
new text. All three account for retained memory. The query progress record
holds the original template until the terminal receipt. It moves into
History only after submission, before any failed editing run can restore
an older grid. A replacement flag controls error redaction even when the
expanded SQL has been omitted.

`Editor` caches either a sorted vector of statement ranges or a
`BoundaryIssue` with a UTF-8 byte offset. Current uses a binary search on
the range ends. The boundary scan borrows the document and never prepares
SQL. `QuoteMode` distinguishes a complete literal from a segment of a
PostgreSQL continuation, including the alternate backslash rules used
to detect ambiguous parameter locations. `sql_region` shares the rules
for comments and quoted regions with named-parameter discovery. The
latter checks the submitted range,
including explicit selections, and stores the positions of each distinct
name by index. Highlighting has a separate budget; exhausting it cannot
extend, truncate or authorize the execution range.

`highlight_sql` produces a sparse vector of up to 262,144 syntax runs.
`SyntaxWindow` starts at the first visible run and supplies the neutral
gaps. SQL editors, review SQL and library excerpts use the same palette
mapping. Sparse `LineMark` entries at grapheme boundaries roughly every
512 bytes of a wide line keep scrolling and hit testing local.
`SourcePosition` checkpoints every 4 KiB track LF-based source lines,
Unicode scalar columns and the UTF-16 offsets used by the macOS input
method. Display cells count graphemes independently.

`Workbench.surface_sizes` measures the registered monospace face through
`ui.WindowHost` and updates each pane after a font or geometry change.
`paint_mono` aligns fallback glyphs to the resulting cells. On Linux a
private Noto Emoji outline face supplies joined emoji to the grayscale
glyph atlas. `Editor.display_pane` scrolls a temporary viewport during IME
composition. Cancelling restores the original viewport, selection and
mirror; committing creates one undoable edit. The editor reuses index
storage across revisions and releases excess capacity when an index shrinks.

Each window starts with space for 128 scene nodes. The UI grows this
reservation on demand, including routing, focus and accessibility storage.
The clip index grows with the frame. On macOS the R8 glyph atlas starts at
2048×128 and can grow to 2048×2048 while preserving texel positions. Direct
uploads require unified memory, shared storage and exclusive access to all
in-flight slots. Busy or growing atlases use ordered blits. During complete
window occlusion, ordinary Metal presentation waits for exposure. Layout,
input, timers, synchronous draws and offscreen capture retain their own
scheduling. Standard macOS windows use AppKit's title bar and content
rectangle. The host converts logical content sizes to decorated frame
sizes. Only windows requesting a unified toolbar extend under its controls.

The workspace header and document strip share one row. Menu triggers use
scene IDs so the host can measure the presenting control after a resize or
keyboard activation. A hover starts one 320 ms deadline in the event loop.
Disabled actions expose their explanation through the accessibility tree;
the tooltip uses their presented bounds and the menu's visible clip.
Collapsing Explorer changes the available work area without overwriting the
stored divider width. A tab close carries the document ID and table identity.
Closing a clean background document skips activation and any pending table
reload. File checks and confirmations use the foreground close path.

The SQL libraries and grouped Connections list cache their filtered indices
and use `ui.VList` inside a native scroll view. Keyboard pickers and portable
profile previews use `ui.ListAt` for their fixed-height choices. Manual
scrolling and keyboard reveal are independent. The scene reports actual
viewport bounds after layout so the UI can reveal a selection accurately
after a resize or a typography change. Saved query actions keep their hit
areas and keyboard order while their icons appear on hover or focus. The
grid tracks actual input focus separately from the focus to restore after
a dialog. Cell access uses the selected physical column and row-edit guards.

Quick Open and Open table share a search index. The active Explorer and
the wider catalog are independently bounded. PostgreSQL applies `USAGE`
and `SELECT` before limiting the wider catalog. The merge keeps current
scope order, compares qualified identifiers and disambiguates components
that contain dots or quotes. The picker ranks names locally. `PickRank`
compares match tier, then gaps between matching Unicode scalars. Favorites
precede recent and remaining relations on a tie. A favorite records the
profile ID, verified target digest and qualified name. Explorer builds
its Favorites group from the visible catalog, so a bookmark cannot
restore a missing relation or bypass a schema filter.

Completion and draft inspection share a worker and `CompletionCache`.
`SuggestionReads` withdraws pending work cooperatively so a foreground
query can proceed on the same session after the active read drains.
After 320 ms without a change, `DraftInspection` queues at most 256 KiB
of SQL. The worker checks the tokens locally and may read catalog metadata
on a verified idle session. It never submits the draft to a driver.
Inspection allows 1.5 seconds for database work, up to eight relations
per draft and 32 cached column lists. It drops column defaults and returns
up to 512 hover hints and 32 issues with UTF-8 byte ranges. The editor
checks the worker serial, document revision, session, activity and scope
before displaying them. Explicit refresh invalidates the annotations.

`SqlFix` describes a replacement in the inspected UTF-8 text. A pass
offers at most 24 edits and 64 KiB of titles and replacement text. Wildcard
expansion uses local sources in projection order. JOIN suggestions use
outgoing foreign keys and preserve the pair order of composite keys.
The editor rechecks the inspection ticket and applies a single undoable
splice. Explorer generates a separate SELECT draft. Neither path submits
a job to run the draft.

`definition_references` reuses the scope analysis without a `Database`
effect. An editor lookup selects the direct source under the caret. Each
`PlanOutline` retains sources from its original SQL, with aliases and
declared names. A node can address a source only when the match is unique
and the node is visible. A multi-source chooser filters locally. Only the
chosen `Table` goes to `LookupName`; the worker resolves it against the
live session search path and reads its structure. The dialog checks the
returned name, explicit schema and current session before enabling Copy.

`GridOrigin`, `RecordOrigin` and `FieldTarget` keep sorting, selection,
clipboard, inspector and value operations attached to the displayed result
or pin. `desktop/grid/sheet.blood` maps visible columns and rows back to
source ordinals. `RowProjection.Identity` stores only the row count.
`Sheet.column_order` is a permutation of physical ordinals, including
hidden columns. `arrange` projects visible frozen columns first and
leaves database sorting in `TableView.order`. Header drags change the
permutation on release. A click returns the physical column for sorting.
Named layouts store column settings under the profile ID, verified target,
optional table name and ordered column digest. Applying a layout checks
the displayed grid and preserves filters and row order.
Find and sorting use `Indexed`, reusing the ordinal vector on rebuild;
source order breaks ties. Loaded exports use the same projection type.
Editing retains the source evidence separately from the overlay,
so users can inspect the original value and copy the staged value. The
adjacent and expanded Review share Apply eligibility. The expanded Review's
palette remembers the selected change and restricts commands to that view.
SQL results inherit the workspace's inspector dock, including a prior result
held during a new editing proof. Selection, field search and expanded JSON
nodes stay with the individual sheet. Table and pin layouts stay independent.
During delivery a value inspector can follow an unchanged physical cell
through sorted insertions. Range actions and writes still require the
current projection and an idle operation.

`SelectionStats` visits at most 8,192 cells per turn, using the same source
ordinals and staged overrides as clipboard projection. A changed `GridOrigin`
discards the accumulator and invalidates copy actions. `DecimalTotal` adds
signed digits by place, normalizes carries and divides once for the average.
The accumulator supports 384 integer and 390 fractional places. A rounded
average is marked in the UI. SQLite provides a storage tag per retained
cell so dynamic numeric expressions and numeric-looking strings can be
distinguished without retaining a second set of rows. The terminal stream
report accounts for these tags in the result budget. SQL copy uses the
engine's identifier and literal adapters and validates the output size
before changing the clipboard.

`StudyPanel` binds charts and column profiles to the grid origin and uses
the visible row projection with physical column ordinals. It holds plot
coordinates or row indices and counts. Only graphics use floating-point
coordinates. Frequency groups compare storage tags and bytes; decimal
extrema use the grid’s numeric ordering. `SelectionTarget` projects the
whole primary key or a declared relationship into the SQL literal writer.
Arbitrary query results use a `VALUES` CTE without replaying source SQL.

`TimelineRun` captures the original editor revision and span before the
terminal receipt can restore a previous grid. Only submitted runs enter
the timeline. It shares History’s parameter error redaction. `PlanSnapshot`
retains bounded summaries by tree position for successive plans in one
session, tab, database and schema. Predicate changes are reported without
printing predicate contents. Neither structure enters session recovery.

`ForeignPeek` binds the hovered glyph to the physical row, column, grid
revision and session. After 320 ms the worker verifies the destination,
resolves one outgoing key and reads a bound parent filter in a temporary
snapshot. The lookup has a 1.5-second deadline, a 64 KiB key limit and
a 256 KiB response allowance. Moving away withdraws outstanding reads.
Click-through revalidates the ticket and uses the ordinary navigation trail.
Both paths bind the source cell's storage class. On SQLite an equality
filter can retain an integer, real or non-UTF-8 text value. Saved filters
keep this optional tag; decoding validates the cell representation and
the query builder binds the value through the driver.

Run & Compare passes through the usual parameter and write review. It
reserves the previous snapshot's cost before dispatch, publishes that pin
only after successful queueing, then pairs it with a complete result from
the same job, document and session. Both drivers enforce the single
statement limit. The comparison worker and mapping editor are shared with
manual snapshots. When both inputs have SQLite storage tags, key matching
and cell comparison use them to distinguish integer, real and text values.
A failed rerun leaves the baseline available. Partial coverage is preserved
for both paths.

`TransactionTimer` follows the physical session generation and a monotonic
clock, including in background workspaces. A completed transaction boundary
can reset its age even if the batch ends in another open transaction.
Rolling back to a savepoint invalidates cached pages but preserves the age.
Only warning thresholds persist.

A sheet's input ID includes the projection revision. Changing the displayed
order retires pointer capture. Scrolling and resizing keep the same ID
so wheel events and drags continue to arrive. `View.input_layout` records
the geometry with the presented frame, including the frozen routes used
for a batch of events. On a new press the sheet checks that geometry
before opening a menu, following a link or selecting a cell. A mismatch
clears the prior selection. Painting and hit testing use the same rule
for which rows have visible text.

`GridAddress` keeps the output's identity alongside its current input ID.
When only the projection changes, `FocusBook` can restore the keyboard to
the replacement grid if the old grid held focus or the toolkit cleared it.
It checks again on the delivery frame so a user moving to Find or the
inspector keeps typing there. A page change or F6 explicitly requests
focus. If another sorted batch arrives first, the pending request follows
the same output to its new input ID.

`NumberRank` distinguishes finite values, zero, infinities, NaN and
unrecognized values. `Magnitude` records the exponent and significant
digit range in the original text. Comparing those digits avoids a loss
of precision for large integers and high-scale decimal values. The stored
cell still has its exact bytes for copying, comparison and row validation.

`ToolRequest` records the owner, document and page of a worker operation.
A dismissed inspection can drop its presentation while still reconciling
the physical session's transaction state. Write and publication receipts
must always be processed. `RestoreGate` checks the reviewed SQLite file,
Explorer scope and other sessions on that file before entering the provider. Preflight failure
keeps the old grids; provider entry invalidates potentially affected results
even if the restore subsequently fails.

The assistant tracks the active surface separately from the contents the
user reviewed. Reopening a conversation preserves exclusions and redactions.
A changed source or target expires stale approval. Investigation uses a
private, read-only profile scoped to the active destination. An external
agent with shell access is trusted code and can run other commands.

Dashboard timers can submit only built-in samples. A custom query requires
an enabled definition and an explicit action. Each sample, its errors and
the previous values for deltas belong to the current in-memory session.

## Reviewed operations and protocols

For a writable profile with confirmation enabled, the desktop checks the
expanded SQL batch before queuing Run. Unrecognized statements and apparent
function calls require review. Apply and Commit have separate prompts.
`WriteReview` captures the session, target, transaction, activity, result
and proposed operation. Confirmation consumes the review and requires a
match with the live workspace. Run expands its parameters again and checks
the exact SQL. Apply still checkpoints `ApplyStarted` before dispatch.
Neither the confirmation nor its expanded preview enters recovery.
The check is advisory and does not change driver permissions or CLI policy.

`QueryGuard` applies different admission rules to a plan, an MCP tool
and a view definition. `PlanIntent.Estimate` and `PlanIntent.Analyze`
are distinct through review and execution. MCP only requests estimates.
PostgreSQL Analyze executes SQL and can run functions with side effects.
Planning and admission checks do not replace database permissions.
`EngineDescriptor.read_batch` admits all statements before dispatch. A
chained ending requires the ability to start and verify a new transaction;
plain endings and savepoints have their own checks.

Reviewable SQL, an executable plan and a successful outcome have different
types. The schema and role editors capture the target and metadata used
for review. Live comparison reserves both workspaces and checks both sides
again. Restore checks the input identity and destination. The SQLite online
backup API supplies a transactional copy boundary. Private staged files are
published with exclusive destination creation for exports and backups.
`publish_checked` syncs and verifies the staged file, checks cancellation,
then runs the provider's final validation before linking the destination.
`BackupProvider.admit` rejects unsupported client and SSH combinations
before launching a helper. A forwarded PostgreSQL backup requires a DNS
hostname and a cached Podman client.
Ordinary import parses the entire input before dispatch. Streaming import
binds a preview to its source fingerprint, reads bounded batches and verifies
EOF before commit. Each route executes one parameterized INSERT per row.
Ordinary JSON imports validate superseded values before taking the last
value of a repeated binary field. The streaming reader requires a single
string field in a binary wrapper and rejects other nested data.

The CLI's `check_command` and MCP's `Inspection.admit` check operation
support before connecting. In `src/mcp/`, `mcp_protocol.blood`,
`mcp_tools.blood` and `mcp.blood` separate protocol
negotiation, typed tool admission and transport ownership. Offline discovery
has its own worker. A single writer budgets both copies of a result and
handles output failure. No connection survives a database tool call.

## Verification and extension

`make check` tests and runs `scripts/check-engines.py` before Blood checks
and lint. The script scans for misplaced engine switches, provider dispatch
and native driver access. `make test` exercises registry mappings, reduced
descriptors, provider layers and UI choices. `session_model_tests.blood`
explores state transitions with `verify.spec` and replays traces against
fresh fixtures, including native SQLite sessions. `pg_control_tests.blood`
checks reply ordering and transaction state. After `make deps`, run
`python3 scripts/test-engine-extension.py --full` to add three compatible
registrations to a disposable copy and run all tests with that registry.

After building the CLI, `scripts/engine-admission-tests.py` checks rejected
CLI and MCP operations with helper stubs and tests live targets on private
fixtures. See [Testing](TESTING.md) for native window tests, fault injection
and package checks.

Start with `blood guide`, `blood guide std` and `blood guide list`. Keep a
new domain operation in the shared package if both interfaces can use it.
Express the smallest necessary services in its signature. Test failure,
stale evidence and cancellation alongside success. Use deterministic layers
for pure transition tests and `verify.property` for bounded input spaces.
Changes to the pinned native host belong in the patch series; generated
`pkg/*/upstream` trees are replaced during bootstrap.
