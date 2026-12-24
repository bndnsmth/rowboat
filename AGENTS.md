# Rowboat

Native Blood workbench, CLI and read-only MCP server for PostgreSQL and SQLite.
Manage tools with the project `mise.toml`. Preserve independent work.

- Start with `blood guide`, `blood guide std` and `blood guide list`. Run `make deps` before the first build.
- Keep shared contracts in `model.blood`, engine registration in `engines.blood`, and driver mechanics and catalog SQL in the providers. See `docs/ENGINES.md`.
- Use real database operations. Never present fixture data as live results.
- Never persist passwords in connection JSON or logs. Treat SQL, history and recovery files as sensitive.
- Quote identifiers by dialect, bind values and verify complete primary keys and concurrent changes before editing. Never retry an uncertain write automatically.
- Run `make check test` after edits (`blood check`, lint and `blood test` sync the workspace). Run compiler commands sequentially in each checkout. Use explicit disposable databases and private state for integration tests.
- Update `docs/FEATURES.md` for capability changes and document verification limits. Run `mise run lint:distribution` and `mise run audit:secrets` before submitting changes.
- Do not deploy or change user-wide or system configuration.
