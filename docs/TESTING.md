# Testing

Use the Rust toolchain pinned in the root `mise.toml`. Tests must never discover
or reuse saved user connections. Database integration tests target only the
explicit disposable fixtures below.

## Local checks

```sh
mise install
mise run fmt
mise run check
mise run lint
mise run lint:distribution
mise run test
```

Normal workspace tests cover parsers, exact values, SQL builders, SQLite files,
persistence, cancellation and CLI subprocesses. Network tests are ignored unless
explicitly requested. A passing build is not evidence of correct native GUI
focus, rendering, dialogs or platform integration.

## Headless GUI regressions

The separate manifest enables GPUI's in-memory TestPlatform against actual
application modules without opening desktop windows:

```sh
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target -- --test-threads=1
cargo clippy --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target --all-targets -- -D warnings
cargo fmt --manifest-path crates/rowboat/editor-tests/Cargo.toml -- --check
```

Its additional network cases also remain opt-in. TestPlatform success does not
replace native keyboard, rendering, connection and file-dialog acceptance.

`ai_performance` covers tabbed draft settings, reviewed-context-only submission,
automatic untouched-preview updates, preservation of edited/redacted context,
stale/cancelled response rejection, follow-up review and suggestion tabs that never
execute SQL. It uses disposable SQLite and fake/nonexistent executables. Services and CLI AI
tests exercise all three stream adapters, incompatible installations, explicit
sharing consent, connection-disable policy, bounded output, cancellation, private
temporary-file cleanup and database-environment removal. They never contact a
user's installed agent, model account or saved connection. See [AI assistance](AI.md)
for the separate real-account acceptance boundary.

Codex fixtures replay its nonfatal disabled-host startup notice followed by valid
advice, while decoder regressions still reject actual tool events, unknown item
errors and failed turns. Provider-switch GUI tests verify draft-only override
clearing and preservation when reselecting the same provider.

`ai_ux` checks the top-right global entry, welcome-without-SQL-or-sharing behavior,
sidebar docking/narrow overlay and pointer resize, plus shared dialog keyboard
resizing, maximize/restore, window-size clamping and retained preference drafts.
The connection-form keyboard regression traverses the header and corner grip and keeps
Tab/Shift+Tab within the modal. Passive advice-formatting tests keep incomplete
SQL fences non-actionable and render remote image/link text without activation.

The [dialog walkthrough](ux/README.md#dialogs-and-menus) covers the compact and
full-size native checks. `pass21_themes` tests filtered shortcut drafts;
`pass22_library` tests first Escape and association ownership. `pass12_tests`
distinguishes typed insert fields from omitted defaults, `pass14_tools` checks
Escape before a file backup, and `navigation_recovery` checks the scrolling
Explorer against fixed controls.

`pass22_library` checks quiet close against the current saved copy, changed
and deleted files, edits during the disk check and unbound drafts.
`pass19_navigation` checks History scope across workspace
changes. `pass22_execution`
uses disposable SQLite to exercise selection-only Run, named fields and raw
JSON, empty text versus NULL, exact numbers, error redaction, IME, undo and
editor/plan → Structure → Back. Undoing a line comment with the caret in the
middle of three statements must leave only the middle statement in scope for
Run. A separate sentinel table must stay empty after Run Selection on a
commented insert and after toggling twice on an adjacent partial line.
Inspecting Structure must preserve the original SQL, caret and plan
without browsing rows or executing the SQL again.

For a native check, start with a fresh `ROWBOAT_DATA_DIR` containing only a
disposable SQLite profile. At 960×640 with 16 px interface text, tab through
the parameter fields and switch to raw JSON and back. Try a bad number, then
correct it and run. Compare History and Saved SQL colors with the editor,
including comments, quoted Unicode, numbers and `:name` parameters. Check both
UTC date hints, the keyboard focus indicator and Escape back to the editor.
Verify the workspace count with a second, offline workspace. Check dialog names
and menu state with a screen reader, and compare the activity rail during a
slow query with reduced motion enabled and disabled.

On Linux, a private Sway/Wayland session with a disposable SQLite profile and
an isolated D-Bus session exposed the dialog, named parameters, validation
alert, Explorer table, History filters and SQL excerpts through AT-SPI.
Opening Back up and Restore from the Command Palette exposed the target on
both file pickers and the replacement warning on the focused restore field.
Arrowing from Text to Number reported Text as checked and Number as focused.
Two recovered offline workspaces counted as two in the switcher. The same
activity-rail crop matched across frames with the portal’s reduced-motion
preference on and changed after switching it off. These checks exercise the
accessibility tree and rendering; spoken output still needs a walkthrough.

`pass14_tools::frozen_restore_owner_can_cancel_and_release_without_replay`
holds a write lock with an external SQLite handle and clicks the rendered
Cancel button after the restore worker starts. It checks cleanup, unchanged
target contents, an unrelated open transaction and the diagnostic allowlist.
The companion same-file tests cover aliases, stale callbacks, edit proofs,
read-only pins and replacing the connected database at the confirmed path.
`pass14_sqlite_backup` also replaces a reviewed snapshot while preserving its
size and mtime and changes a source through WAL alone. Both restores must
stop with the destination intact.

`assistant` checks snapshot provenance, opt-in selected values, explicit trusted
consent/revocation, editable pinned previews, bounded conversation follow-ups,
new SQL tabs without execution, Ctrl+Enter input ownership and stale-response
rejection after a session change. Service tests verify all three trusted tool
configurations/decoders, opt-in gating, private exact-target read-only profiles
and tool-payload exclusion. The CLI `ai` regression launches fake agents for all
three providers; those agents use the actual built CLI against an explicitly
created disposable SQLite file, verify SELECT output and reject a write. No
installed agent/model account or user connection is used. The SQLite target matrix
covers open-existing/create-if-missing profiles with both absolute and relative
paths. Service tests check missing files are never created and TLS/SSH paths retain
their original working-directory resolution (not live TLS/SSH connections).

The sidebar regression also checks the 40px single-row Context toolbar,
mouse/keyboard re-expansion, sharing/draft/pinned-preview preservation, automatic
collapse on Send, and pending activity throughout partial responses and cancellation.
Focused performance review checks the same activity indicator's pending/completed
lifecycle. Native acceptance should compare waiting frames from a delayed fake
agent to verify motion, then check that the indicator disappears on completion.
With reduced motion enabled it should remain a static activity indicator instead.

Sidebar regressions also preserve edited/redacted previews across repeated Review
context clicks and closing/reopening, and preserve explicit sharing exclusions
instead of reapplying global defaults on every reopen.
Activation cases start with AI off or the connection blocked, cancel/confirm the
trust warning, then click the actual rendered Send button and verify a completed
fake-agent response. Separate cases cover advice-only activation without tools,
unchanged unrelated connection blocks and preferences becoming read-only during
confirmation. Enabling alone must not invoke the agent or execute SQL.
An isolated native Wayland check also started with AI off, confirmed investigation,
observed the checked toggle/enabled Send button, then clicked Send and received a
fake-agent response after a real read-only query returned `id = 7` from disposable SQLite.

Native AI acceptance should use an isolated `ROWBOAT_DATA_DIR`, a disposable
SQLite file and a fake agent. Inspect the welcome, context review, completed
advice/SQL card and resized views; verify no agent invocation occurs before
**Analyze query**, and no suggested SQL is executed. Do not restart an existing
user preview or copy its saved profiles into automated test fixtures.

For native sidebar acceptance, also exercise non-modal work, Ctrl+Enter Send,
context review, trusted consent, a fake-agent read-only CLI investigation, SQL
cards and resizing. After Send, expand **Context** to access the sharing/trust
controls again. Build both `rowboat` and `rowboat-cli` so investigation can
resolve `rowboatctl`. Slow virtual-keyboard typing enough for native event
processing; missing automated input is not evidence of a successful send.

`connection_polish` covers inline validation/focus and revealing advanced errors,
real disposable SQLite test success/failure, stale-feedback invalidation, original
host/live-schema context, and clicking/dragging the results scrollbars without SQL
execution. `connection_navigation` covers URL import and live PostgreSQL database
switching; `pass8_tests` retains the MySQL/namespace navigation regressions.
`pass20_connections` and `close_lifecycle_tests` cover the empty-main-window
Connections default, archived-only recovery, restored drafts/explicit startup SQL,
last-workspace close/move, satellite commands/rehosting, browser/form cancellation,
and guarded shutdown with writer acknowledgements. These use injected writers and
disposable recovery/SQLite data, never saved user connections.

`startup_execution` covers recovery actions, editor focus, stale catalog replies,
the 10,000-table boundary, result selection mid-stream, inline errors and
post-query verification. `startup_sources` covers first launch and SQLite naming.
The opt-in timing probe measures separate SQLite handshake/catalog reads and
elapsed time from GUI Connect to simulated input and the first retained row.
Run the probe on its own; see [measurement notes](ux/README.md#connection-and-execution-checks).

```sh
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target -- startup_execution startup_sources pass13_completed_write --test-threads=1
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target startup_catalog_probe -- --ignored --nocapture --test-threads=1
# Only on the disposable Base fixtures below, with both MySQL root and rowboat:
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target -- startup_execution::execution_ pass11_live_queue_timing --ignored --test-threads=1
cargo test --locked -p rowboat-core --test live_namespace_pass8 --test sqlite_schema_pass16 -- --include-ignored --test-threads=1
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target -- startup_network_password navigation_reconnect_live workspace_restore_network pass8_live_namespace pass8_terminal_namespace gui_stream_postgres gui_stream_mysql postgres_database_and_schema_pickers pass13_connection_dead_session pass13_connection_test_network pass11_live_completion_verified --ignored --test-threads=1
```

The network recovery test intentionally uses a wrong password, then checks a
real server deadline, a successful query and PostgreSQL failed-transaction
recovery. The unavailable-keyring case injects a lookup failure; native
authorization dialogs still need a separate platform check.

The execution regressions exercise PostgreSQL and MySQL lock timeouts with a
second session and verify the blocked write never reappears. Toolbar cases check
PostgreSQL `SET LOCAL`, deferred constraint failures on PostgreSQL and SQLite,
open pages after a row or table rolls back, and MySQL `CHAIN`/`RELEASE` with
connection ID, session setting and committed
rows checked independently. Explorer cases cover a dropped schema, a stale
picker selection, a detached database and an empty search path. Catalog tests
distinguish literal internal prefixes from legal names such as `sqliteXreport`
and `pgXtoast_…`. The timing test hovers the rendered result control.

`workspace_restore_` saves an isolated session, mounts a new shell offline and
checks SQL carets, split panes, table layouts and closed-tab undo. Its SQLite
cases cover target replacement, schema changes, saved and temporary filters,
staged edits and leaving a tab during verification. With the disposable **Base**
fixtures below, `workspace_restore_network` also checks lazy loading of qualified
tables on PostgreSQL and MySQL.

`navigation_recovery` covers reconnect entry points, retained SQL/parameters,
transaction guards, unchanged saved profiles, recovery acknowledgement and no SQL
replay using disposable SQLite, including failed-attempt retry, missing-file and
read-only recovery-storage guards. Presentation-only fixtures cover shared paging,
collapse and loaded-object search. Its opt-in sidebar case uses only the explicit
MySQL/PostgreSQL fixtures, creates unique schemas, expands real routine catalogs,
opens/copies definitions, searches by keyboard and rejects stale scope replies.
A procedure body increments a guard table; inspection must leave that counter at
zero. Native visual acceptance remains separate; do not restart a user's running
preview to exercise these changes. A separate opt-in reconnect case verifies new
server sessions, memory-only credentials and MySQL's active database without
changing a saved default.

```sh
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target navigation_reconnect -- --test-threads=1
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target workspace_restore_ -- --test-threads=1
# Only with the disposable Base fixtures running:
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target workspace_restore_network -- --ignored --test-threads=1
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target navigation_sidebar_live_routines_search_inspection_and_scope_isolation -- --ignored --test-threads=1
```

## Disposable server fixtures

Requires rootless Podman and the cached `postgres:18` / `mysql:8.4` images. Scripts
check ownership before reusing/removing labeled containers. They never install
a host database or use a saved Rowboat connection.

| Fixture | PostgreSQL | MySQL | Other |
| --- | --- | --- | --- |
| Base | `127.0.0.1:15435` | `127.0.0.1:13309` | Database `rowboat` |
| TLS | `localhost:15433` | `localhost:13307` | Generated private CA/client/server files |
| SSH/TLS | `15434` | `13308` | SSH `127.0.0.1:12222` |

Fixture-only password: `rowboat-test`. PostgreSQL uses `postgres`; the base MySQL
account is `rowboat` (some administration tests require the disposable root user).
These values are public test data, not production credentials.

Focused workbench cases, **only after verifying both Base endpoints**:

```sh
cargo test --locked -p rowboat-services --test definition_references --test podman_roundtrip -- --include-ignored --test-threads=1
cargo test --locked --manifest-path crates/rowboat/editor-tests/Cargo.toml --target-dir target -- live_diff_ui:: access_ui:: pass11_live_completion_verified --ignored --test-threads=1
```

These check session search-path shadowing and qualification, stale source and
destination evidence, grant review, transactional rollback versus implicit
commits, and cancellation/cleanup of operation-owned Podman clients.
`podman_roundtrip` creates its own temporary servers, restores data on them
and requires cached client images.

```sh
cargo build --locked --release -p rowboat-cli
ROWBOAT_MCP_BENCH_BINARY="$PWD/target/release/rowboatctl" mise run test:integration
mise run db:down
```

`test:integration` starts the explicit fixtures and runs ignored workspace tests
serially. The optimized CLI path is required for the Linux MCP memory workload.
Inspect the scripts' prerequisites before running it. TLS/SSH fixtures
retain private generated files under ignored `.local/` directories for reuse;
do not commit them or publish raw logs.

## MCP server

See [MCP](MCP.md) for the stdio adapter and exact limits. CLI `mcp`
subprocess tests exercise real SQLite operations, SDK client interoperability,
strict discovery/arguments, offline all-profile listing, exact-ID routing across
databases (including duplicate names and live profile-store changes), missing-ID
and ambiguous-ID refusal, mandatory read-only defaults and saved-profile
preservation, missing-file refusal, exact cells/paging/plans, truncation/errors,
protocol cancellation, deadlines, EOF/signals, input/output bounds and stalled
consumers (including SDK-generated Invalid Request responses). Shared provider admission tests cover dialect-specific quoting and
hidden batches. Opt-in network tests create unique namespaces only on the
explicit base PostgreSQL/MySQL fixtures, inspect routines without executing them,
verify native read-only rejection of function writes and deadline recovery.
Linux tests inspect the MCP process's file descriptors to verify no SQLite/WAL
handles stay idle after successful tools, errors or timeouts. Live network tests
route one server between PostgreSQL/MySQL saved IDs, verify fresh backend IDs per
call and observe each backend disappear while the MCP process remains alive.
The core `live_metadata` regression also verifies read-only MySQL `SHOW CREATE`
keeps actual execution headings when native preparation returns no columns,
without replaying SQL or losing headings on empty SELECT results.
Extracted and temporary-prefix installed package smoke tests also exercise MCP
initialization, tool discovery (including required connection IDs), offline empty
connection listing and clean EOF exit using the actual distributed executable.

`mcp_memory_measurement` is an ignored Linux-only workload against an explicitly
selected optimized local executable. It reads server RSS/HWM through `/proc`;
the client and fixture setup are excluded. It does not use installed agents,
accounts, user profiles or client configurations. No server is installed or
published by these tests.

## Credentials

The Linux Secret Service test creates a private D-Bus session and disposable
GNOME keyring, never the user's collection. It requires existing
`dbus-run-session`, `gnome-keyring-daemon`, `gdbus` and `secret-tool`:

```sh
cargo test --locked -p rowboat-services --test keyring_live -- --ignored
```

macOS helper-protocol/cancellation tests use disposable subprocesses without
reading the user's Keychain. Native private-Keychain roundtrip and authorization
UI acceptance remain release requirements.

## Distribution tests

```sh
mise run package
mise run package:test .local/dist/rowboat-VERSION-TARGET.tar.gz
ROWBOAT_DISTRIBUTION_ARCHIVE="$PWD/.local/dist/rowboat-VERSION-TARGET.tar.gz" mise run test:distribution
```

Archive tests execute extracted/temporarily installed commands and real SQLite
queries. The mise test uses an isolated config/cache/install and loopback-only
release API with wrong-platform candidates; it does not contact or publish a
GitHub release. Its explicit Cargo feature keeps it out of ordinary server tests.

CI also checks isolated native GUI startup. Before launch, manually exercise
connection lifecycle, SQL/transactions, edits/review, recovery, keyring, dialogs,
keyboard navigation, narrow windows and light/dark themes on supported machines.
See [DISTRIBUTION.md](DISTRIBUTION.md) for platform verification/signing limits.

## Public reports and assets

Never attach real profiles, passwords, TLS/SSH private keys, query history or
unreviewed SQL/screenshots. The launch demo is explicitly fictional and separate
from test fixtures. Generated reports, binaries, databases and launch ZIP bundles
belong under ignored `.local/` output, not source control.
