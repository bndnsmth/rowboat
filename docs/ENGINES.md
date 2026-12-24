# Adding a database engine

Start in `engines.blood`. An `Engine` identifies an executable registration.
Its pure `EngineDescriptor` selects a driver, SQL rules, providers and policies
before a connection exists. A driver owns the live protocol. A provider implements
one operation family, such as catalog reads or backups. Several engines can
share a driver while choosing different providers.

## Register a compatible engine

For a server that works through libpq, use the PostgreSQL registration as a
checklist. Reuse `.Libpq` only if connection setup, session settings, result
metadata and transaction acknowledgements all work. Verify each SQL provider
separately. For example, a server may support `.PgCatalog` table reads while
lacking role management. Leave `tools.roles` at `.None` in that case.

1. In `engines.blood`, add a `ProfileEngine` variant and `ProfileEngine.wire`
   mapping. The wire string must equal the JSON spelling. Keep stored
   identities stable. `.Unsupported` profiles must survive a save and
   cannot open a session.
2. Add an `Engine` variant with a unique `@cli.Value` name.
   Update the length and contents of `engines()` in enum order. Add the inverse
   `ProfileEngine.executable` mapping and update its unsupported-engine message.
   `Engine.from_wire` searches the registry.
3. Supply `Engine.info`: a stable unique chooser key, distinct label and default
   schema. Keep `primary_url` on `URL_ENGINE` alone. `FILE_ENGINE` and `URL_ENGINE`
   select defaults; never compare against them to infer behavior.
4. Add `Engine.descriptor` with the matching profile and explicit required
   providers. Start optional `ConnectionFeatures`, `SchemaFeatures` and
   `ServerTools` narrowly. If a required provider cannot fulfill its contract,
   implement a provider variant or model unavailability and guard every caller
   before enabling the engine. Protocol compatibility alone cannot establish
   support for plans, backups, DDL or edits.

## Wire the policy through the application

Keep offline decisions pure. Derive coarse availability in
`EngineDescriptor.supports`; use `Engine.require` or operation-specific admission
for errors. Check supported role actions (`RoleFeatures`) and object kinds
(`ObjectKinds`) individually. Metrics, roles, objects and comparison require
session origin evidence; inspection is independent. `Engine.comparable` requires
the same engine at both ends. Capability checks never grant write access or
replace read-only, permission, transaction or stale-session checks.

- **Connections.** In `src/connections/`, follow `connection_adapters.blood`
  for file rules, network defaults, login, TLS and URL handling. In
   `profiles.blood`, validate the profile against the selected descriptor with
   `Profile.check_adapter`. A `.Network` registration supplies `NetworkDefaults`
   for port, initial database, username and TLS mode. A `.File` registration
   supplies path rules. `FileAccess` makes read-only, opening an existing file
   and creating a missing one separate cases. Check `portable.blood` round trips.
  `parse_url` must resolve a unique scheme before interpreting credentials or
  defaults. Give each `UrlRegistration` its own canonical scheme and optional
  alias. Multiple registrations can share the `.PgUrl` parser. The scheme
  selects the policy for `--url`, `ROWBOAT_URL` and `profiles add-url`; these
  entry points reject ambiguous schemes. Test explicit
   `Engine.parse_connection_url` and password-free `Profile.url` too.
   `UrlBinding.Selected` pins an explicit choice. `UrlBinding.Scheme` lets
   the URL choose. Only a compatible profile can become a `ConnectForm`:
   never discard hidden TLS or SSH fields to make an import fit the form.
- **Secrets.** Keep passwords in the nonserializable `Request`. Follow
  `Target.resolve` and `Request.secret` in `transport.blood`; gate environment
  and keyring use on `.Credentials`. Check `Profile.same_login` before reusing
  a session secret. Test TLS and SSH independently, including rejection before
  launching helpers.
- **SQL.** Check `sql.Dialect` bindings and `sql_syntax` in
  `src/query/dialect.blood`. Exercise quoting, statement boundaries, read guards
  and highlighting together. In `src/query/format.blood`, `format_sql` can use
  the pretty printer directly; `format_edit` checks token preservation for
  editor replacements. Choose `IdentifierRules`, `CatalogNames` and
  `LiteralSyntax` independently. Validate live targets with `Table.check_for`;
   quoting cannot prevent server-side truncation. Render identifiers with
   `EngineDescriptor.quote` and controls with `TransactionControl.render`.
   `EngineDescriptor.read_batch` checks the whole read-only submission before
   dispatch. Its `admit_control` check treats `AND CHAIN` as another Begin.
   Test plain transaction endings separately so a user can still roll back.
- **Sessions.** In `src/database/database.blood`, `TransactionPolicy.read_scope`
  and `edit_scope` use failure and savepoint semantics to protect caller-owned
  transactions. `.ManualTransactions` requires an active transaction to
  support the post-query context check. A server where a statement failure
  aborts the transaction must support savepoints to offer Begin. Set
  `SessionPolicy` separately for idle verification, export during a transaction
  and empty-result description.
- **Catalog and tools.** Route namespace discovery, completion, browsing,
  structure and relationships through `src/catalog/adapter_catalog.blood`.
  Check namespace semantics and database switching separately. Review
  `src/query/explain.blood` (executing `ANALYZE` is opt-in) and
   `src/transfer/backup_provider.blood` (snapshot or external client).
   `BackupProvider.admit` checks the selected route before secret lookup or
   helper launch. Keep provider-specific publication checks in the provider.
   For example, a SQLite snapshot rechecks sidecars after the staged file
   has been synced, just before publication.
- **Object review.** Project catalog data into `ObjectEdits` before it
  reaches `desktop/review/objects.blood`. Keep editor defaults and supported
  modes together. `src/comparison/comparison_adapter.blood` dispatches
  attribute comparison. The provider returns paired differences and patches;
  shared code verifies the original pair and plans against the destination.
  Reuse the editor's decoders for equivalent metadata, such as trigger mode.
- **DDL and edits.** In `src/schema/schema_adapter.blood`, align
  `EngineDescriptor.plans_schema`, `Engine.admit_ddl` and rendering. For
  live changes `has_schema_tool` also requires `.SchemaReview`: server DDL
  needs origin evidence, while file DDL uses file identity. Recheck the
  evidence with `TableReview.current` before executing.
  In `src/edit/edit_adapter.blood`, verify origin capture, target identity,
  locking and `verify_edit_write`. Choose `OriginProof`, `OriginalComparison`
  and `ValueModel` explicitly. Check `src/edit/value_adapter.blood` and
  `src/transfer/edit_import_adapter.blood` for consistent conversions. Reject
  ambiguous or stale targets before writing.
- **Entry points.** Keep provider switches out of frontends. Check CLI
  `check_command` in `src/cli/control.blood` and MCP `Inspection.admit` in
  `src/mcp/mcp_tools.blood` before opening a connection. Discovery can list
  kinds supported by any engine; recheck the selected profile for each call.
  `desktop/connections/connections_view.blood` enumerates `engines()`. Use
   `ConnectionEditor.for_adapter` and `ExplorerScope.for_adapter` in
   `desktop/app/ui_capabilities.blood` for presentation. A schema filter or
   attachment selector is independent of the ability to switch databases.
   `Engine.shared_database` keeps local file paths out of assistant metadata.
   Repeat admission in the operation even when the UI hides the action.

## Implement a new driver

If the client library or protocol changes, complete the registration and policy
work above plus the following:

1. Add an `EngineDriver` variant in `engines.blood` and a resource-owning
   `LiveDriver` case in `src/database/drivers.blood`.
   Follow `sqlite.blood` or `postgres.blood` for a dedicated implementation.
   Cover handshake errors, forwarding, bind limits, `Session.open`, idle
   verification, epoch, transaction state, query dispatch and control.
   Preserve the selected engine on the linear `Session`. Release resources
   exactly once across retirement, disconnect and close.
2. Keep native bindings in `src/database/native.blood` and any C bridge in
   `native/`. Review `package.blood`, `scripts/native-deps.sh` and
   `scripts/bundled-drivers.sh` for system and bundled linking. Extend
   `scripts/check-engines.py` and its tests to recognize new driver files,
   entry points and native symbols without widening frontend access.
3. Keep shared operations on `needs { Database }`. The `Connected` layer in
   `database.blood` supplies that service using `Drivers`, `Events` and the
   clock. Feed bound values and results through the driver and `Collector`;
   honor `Options`, limits, metadata, cancellation and sink failures. Never
   emit completion for an unfinished result.
4. Implement `Session.start_transaction` and `Session.control` against actual
   protocol replies. Preserve bounded cleanup after cancellation, retire
   unusable handles and report uncertain commits as unconfirmed. Test lost
   replies, failed rollback and savepoint recovery.

## Verify from the repository root

```sh
make check  # check-engines-tests.py, check-engines.py, blood check, blood lint
make test   # blood test
python3 scripts/test-engine-extension.py --full
make cli
python3 scripts/engine-admission-tests.py
```

The extension probe copies the source and prepared dependencies into a
temporary directory. It prepends three registrations in `engines.blood`
only: a second file engine, a server with reduced capabilities and a server
with a distinct URL scheme, login defaults and read-only role directory.
It builds offline and runs the boundary checks and Blood tests without
cached verdicts. Omit `--full` for a focused run. The fixture fails if its
registration anchors change; update it when you add a real engine. It tests
reuse and admission, and makes no server compatibility claim.

The admission script uses Linux helper stubs and a private PostgreSQL fixture.
Add fixtures for the new engine. Extend `engine_registry_tests.blood`,
`src/connections/connection_url_tests.blood`, provider tests and
`desktop/app/engine_choices_tests.blood`. Test reduced descriptors without
adding placeholder registrations. Assert that rejected CLI and MCP requests
leave credentials, network endpoints, files and saved state untouched.
