# Testing Rowboat

Run commands from the project root with the [build dependencies](DISTRIBUTION.md#source-build)
installed. Use a temporary filesystem that permits executable files and
Unix sockets. Keep test output private. It can include SQL, row values and
screenshots. Use disposable databases and a dedicated `ROWBOAT_DATA_DIR`.

## Blood tests

```sh
make deps
make check test release
```

`make check` exercises the [engine boundaries](ENGINES.md), runs
`blood check` and lints the workspace. `make test` runs the Blood suites,
including native SQLite operations, `verify.property` checks and `verify.spec`
transaction traces. Set `BLOOD_NO_VERDICT_CACHE=1` to run every test again.
Compiler commands sync the workspace; run them sequentially per checkout.

To focus on pointer events and selection while a grid changes:

```sh
blood test -k 'Find cannot redirect' -k 'wheel and column drag bursts' \
  -k 'a stale press' -k 'unpainted strips' -k 'foreign-key glyph' \
  -k 'read-only presses' -k 'held edge selection' -k 'a displayed read-only grid' \
  -k 'Find keeps focus across' -k 'sorted streaming restores'
```

After `make deps`, run `python3 scripts/test-engine-extension.py --full`
to check that a new registration can reuse a driver while selecting its own
capabilities. The script changes `engines.blood` only in a temporary copy.
`python3 scripts/idna-data.py --check` verifies the Unicode data for hostnames
and text search.

## Integration fixtures

`ROWBOAT_TEST_CTL` and `ROWBOAT_TEST_GUI` select the executables to test.
They default to `bin/rowboatctl` and `bin/rowboat`. Use absolute paths to
test extracted packages. Run Python with assertions enabled.

The Linux database suites use rootless Podman and a cached
`docker.io/library/postgres:18` image. Each fixture gets a private cluster,
a random password and a loopback port. Start with:

```sh
python3 scripts/native-tests.py engine-admission object-identity pg-read pg-rows pipe -j 1
```

`engine-admission` rejects invalid SQL, incompatible endpoints and oversized
identifiers before invoking helpers. `object-identity` checks exact names,
overloads, permissions and MCP paging. `pg-read` and `pg-rows` use local
relays to interrupt PostgreSQL replies, test cancellation and verify which
rows were delivered. `pipe` checks closed pipes and sockets.

For `pg-read` and `pg-rows` on a machine without Podman, set
`ROWBOAT_TEST_POSTGRES_BIN` to a directory containing `initdb`, `postgres`
and `pg_ctl`. Run `python3 scripts/pg-read-tests.py` and
`python3 scripts/pg-rows-tests.py` directly. The fixture creates a temporary
loopback-only cluster and stops it on exit.

To exercise the linked C client directly, run `python3 scripts/pg-rows-probe.py`
with `pg_config` on `PATH`. For static clients, run `make BUNDLED=1 deps` and
`python3 scripts/pg-rows-probe.py --bundled .deps/drivers` with matching
`CC` and `LDFLAGS`.

### TLS, SSH and backup

On Linux, install OpenSSL, OpenSSH and jq. Cache the PostgreSQL image and
the base image in `packaging/ssh-test.Containerfile`. With loopback ports
12222 and 15434 free, run:

```sh
podman build --pull=never -t localhost/rowboat-ssh-test:1 -f packaging/ssh-test.Containerfile packaging
bash scripts/transport-tests.sh
```

The test generates temporary keys, checks server and client certificates,
rejects the wrong SSH host key, cancels a tunneled request and verifies
backup, restore and rollback. Set `ROWBOAT_TEST_GUI` to include the desktop
SSH checks.

## Native desktop

```sh
python3 scripts/native-tests.py --list
python3 scripts/native-tests.py grid-burst recovery result-order -j 2
python3 -u scripts/native-tests.py -j 3 --output "$(mktemp -d)"
```

With no suite names the runner executes every suite. It writes a JSON
report, private logs and captures. The Linux window tests use a headless
Sway session with private Wayland input devices. They need a render node
(`ROWBOAT_RENDER_DEVICE` defaults to `/dev/dri/renderD128`), Sway, Xwayland,
wtype, grim, wl-clipboard, C and desktop development headers, Python
GObject/AT-SPI and image support, D-Bus, Secret Service and the PostgreSQL
fixture. Accessibility and keyring tests use private buses.

| Focus | Suites | What to check |
| --- | --- | --- |
| Workbench | `workspace-bars`, `menu`, `preference`, `settings` | Check Explorer width, filter and focus across toggles, menu placement and shortcuts, disabled Run, transaction recovery, source warnings with Find open, and Preferences at small sizes. |
| First run | `sample-shop` | Start with empty private storage, create the sample at 760 × 540, run all three examples and verify rows with `rowboatctl`. Restart, filter to zero matches and remove the last profile. Check visibility, file permissions and that recovery never reruns the query. |
| Explore results | `exploration` | On both engines check chart axes, skipped values, column distributions, exact selection and related SQL, restoration after a failed run and plan changes with and without a kept baseline. Reopen the workspace and verify no timeline or SQL replay. |
| SQL iteration | `iteration` | On both engines check editor and grid Find, Replace all and Undo, local filters, chart navigation and profile drill-down. Compare a draft and two runs, restore an earlier version and execute the filtered table draft separately. Verify History only gains the requested runs. |
| Workspace options | `workspace-options` | On SQLite and PostgreSQL, bookmark a table, drag and pin tabs, rearrange and freeze columns, restore a named layout and restart. Check alias hover, a misspelled column, Production prompts, cancellation, Commit and staged Apply against the stored rows. |
| Query and grid tools | `query-tools` | On both engines, generate and undo SQL edits, insert a JOIN, copy statistics, run copied predicates and values, follow a hover preview, compare changed rows and recover the baseline after an error. Check the Production prompt on a rerun, background transaction age in a narrow window, savepoint rollback, a new transaction and saved thresholds. On SQLite, compare numeric and text cells with the same digits and follow both keys to their distinct parents. |
| Documents | `navigation`, `library`, `stream` | Hover and middle-click close target the intended draft. Tab reveals saved query actions. Grid focus, timing tips, cancellation and the full Query details agree with delivered rows. |
| X11 | `x11`, `clipboard` | Moving the pointer outside a focused window dismisses its tooltip. Switching windows and copying or pasting large selections work through Xwayland. |
| Grid input | `grid-burst`, `result-order`, `invoice` | A click still targets the displayed cell after scrolling, sorting or filtering. Find retains focus as rows arrive. |
| Editing | `pg-edit`, `savepoint`, `transaction`, `context-control` | Concurrent changes block writes. Interrupted acknowledgments never trigger automatic retries. |
| Recovery | `recovery`, `storage`, `reconnect-edits`, `resume` | Drafts survive interrupted saves, the correct table is restored and SQL runs only on request. |
| Catalog | `catalog-search`, `table-views`, `schema-sqlite`, `schema-postgres` | Ambiguity, permission failures and changes to the live schema preserve the correct selection and review state. |
| Editor | `execution`, `source`, `completion`, `edit-latency`, `large-editor`, `ime` | Shift+↑/↓ through the first and last lines, SQL boundaries, Unicode offsets, input composition, completion requests and editor memory after close. |
| Connection handling | `connection`, `quick-login`, `handshake`, `connection-recovery` | Credential scope, cancellation, temporary probes and reconnecting across windows. |

For a visual smoke test, run `bash scripts/capture.sh`. It creates an
isolated SQLite shop and offline workspace. ImageMagick writes 1280×800
previews under `.deps/captures/`.

## macOS and distribution

On macOS, `bash scripts/test-metal.sh` checks ARC compilation, glyph storage,
atlas growth, exposure, rendering, modal callbacks and keyboard handling.
With WindowServer available, add `--appkit-wake` to exercise secondary windows.
The probe checks that the traffic lights clear the content area and that
programmatic resizing preserves the requested Metal view dimensions.
Linux and headless captures cannot verify AppKit placement. In a logged-in
macOS session, check the main and detached windows, including the title-bar
drag region, and try ⌘B and Shift+↑/↓ from both ends of a multiline draft.
Check hover hints, pointer exit, and middle-click close with a three-button mouse.
For the workspace changes, drag a table tab ahead of a SQL tab, pin it,
then quit and reopen. Verify the pin, column order and frozen columns.
Try ⌘D with the Explorer filter focused, inspect a column through a SQL
alias, and check the Production badge in a narrow window. With a disposable
writable profile, verify that ⌘Return leaves the write prompt open, Escape
cancels it and the database remains unchanged. Generate a SELECT, expand
`*` and undo with ⌘Z. Check the foreign-key card, copy a statistic and a
WHERE clause, and inspect before/after values in **Run & Compare**. Begin
a transaction, switch workspaces and verify the **TX** indicator, then
return and roll back. Profile a column, change chart axes, generate a
related SELECT and restore an earlier revision. Compare two plans and
check that switching chart types and resizing dialogs work with Metal.
For the next release, check Find in both the SQL editor and grid, Replace
all and Undo, a chart point and histogram interval, removing a local filter,
opening a filtered page as SQL and restoring a revision from Compare SQL.
These checks still need a logged-in Mac.
The package test checks Keychain symbols and dictionary creation without
reading or writing credentials.

Check VoiceOver, real input methods, interactive Keychain authorization and
visible presentation in a logged-in session. Start with a fresh private data
directory and choose **Try Rowboat**. Check that Recent orders opens on its
own and the shortcut disappears from Connections even when a search has no
matches. For a focus check, use the
[SQLite sample](../README.md#try-a-small-database), pin the result and enter
`Saffron Press` in Find one character at a time. Four orders should remain.
Stage the [sample edit](../README.md#try-an-edit), quit keeping drafts and
reopen. Check that the edit is available offline. Reconnect, validate and
review the original and proposed values before Apply.

See [packaging](DISTRIBUTION.md#packaging) for archive, installer, desktop
startup and mise checks. Run `mise run lint:distribution` and
`mise run audit:secrets` before submitting changes.
