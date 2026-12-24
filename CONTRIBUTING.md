# Contributing

The desktop, CLI and MCP server use Blood 0.0.19. Install the
[native dependencies](docs/DISTRIBUTION.md#source-build) for your platform,
then use the tools in `mise.toml`. Read the [architecture](docs/ARCHITECTURE.md),
[engine guide](docs/ENGINES.md) and [testing guide](docs/TESTING.md).

```sh
mise trust
mise install
make deps check test release
mise run fmt
mise run lint:distribution
```

`make check` runs the engine boundary checks, `blood check` and `blood lint`.
Run compiler commands sequentially within a checkout. Use `mise run dev` to
launch the development app with a dedicated `ROWBOAT_DATA_DIR`. Use the
[native suites](docs/TESTING.md#native-desktop) for input, rendering, recovery
and workspace changes. Record which platforms and interactions you verified.

## Database and data safety

- Integration tests use explicitly provisioned disposable databases, never saved
  profiles or discovered user connections.
- Keep driver mechanics/catalog SQL in adapters and typed optional providers.
- Quote identifiers by dialect, parameterize values, require complete primary
  keys for edits, and retain optimistic conflict detection.
- Separate review from mutation. Never substitute sample data for a live result.
- Do not commit real profiles, credentials, query history, database files,
  private keys, raw logs or unreviewed screenshots.

Keep generated files in ignored `.deps/`, `bin/`, `dist/` or `.local/`
directories. Update `docs/FEATURES.md` for capability changes. Use only
disposable, fictional data for screenshots. Rebuild generated dependencies
from their pinned inputs and patches; edits to `pkg/*/upstream` are temporary.

Before committing, stage the intended files, inspect the diff and run
`mise run audit:secrets`. Inspect new assets and generated reports separately
for private material. See [SECURITY.md](SECURITY.md).
