# Rowboat MCP server

`rowboatctl mcp` exposes read-only database tools over local **stdio**. It is a
long-running process managed by an MCP client, not an HTTP service, GUI bridge or
one CLI invocation per query. Available in **v0.3.0 and newer** (not v0.2.x).
Install a published archive or use mise:

```sh
mise use -g github:bndnsmth/rowboat@0.3.0
rowboatctl mcp
```

The terminal will wait for MCP messages; use an MCP client rather than typing
ordinary commands into it. `mcp --help` describes the startup options.

## Connect a client

For clients using the `mcpServers` configuration format:

```json
{
  "mcpServers": {
    "rowboat": {
      "command": "/absolute/path/to/rowboatctl",
      "args": ["mcp"]
    }
  }
}
```

Client-specific configuration syntax can differ. Point to the v0.3.0+ executable,
not an older installed `rowboatctl`. The GUI need not be running. **One server
exposes all saved connections** from the same profile store used by the GUI/CLI.
It starts without a selected database, including when the store is empty.
`list_connections` lists saved IDs and non-secret identifying metadata without
connecting to anything. Every database tool requires an exact `connection_id`
from that list; display names are not IDs, even when unique. There is no implicit
"current connection" or fallback to the GUI's last connection.

`--connection`, `--url`/`ROWBOAT_URL`, `--database-file` and `--create` are rejected
for MCP startup rather than silently restricting or changing its scope. Save
connections in Rowboat first (or use `rowboatctl profiles add-file/add-url`). Tools
cannot add/change profiles, supply arbitrary endpoints or read arbitrary files.
Use a dedicated `ROWBOAT_DATA_DIR` profile store to expose a smaller set if needed;
connecting this MCP server authorizes access to **all profiles in that store**.

Saved profiles reuse existing keyring/TLS/SSH behavior. Prefer per-connection
keyring credentials. The existing `ROWBOAT_PASSWORD` environment override applies
to every selected network profile in this process; leave it unset when targets
need different passwords. Do not put passwords in launch arguments or client
configuration examples. Credentials/tunnels/database connections are resolved
lazily for tool calls, not initialization or discovery.
Read-only policy is **mandatory**, even for a saved writable profile or without
the optional redundant `--read-only` flag. `--create` is rejected; missing SQLite
files are never created, including saved Create-if-missing profiles.

### Tool-call workflow

```json
{"name":"list_connections","arguments":{}}
{"name":"list_schemas","arguments":{"connection_id":"<saved-id>"}}
{"name":"query","arguments":{"connection_id":"<saved-id>","sql":"SELECT 1"}}
```

Choose a different returned ID on a later call to use another database. The store
is reloaded for discovery and each connection setup: added/edited/removed profiles
are reflected without restarting the server. Unknown, removed or ambiguous IDs
fail without falling back to a profile name or a cached live session. Discovery
includes `id`, `name`, `group`, `engine`, host/port/database (SQLite file path),
username and enforced `read_only` status—not passwords, SSH/key/certificate paths,
saved SQL/history or preferences. It reports saved metadata, not live connectivity.

## Tools

| Tool | Inputs / behavior |
| --- | --- |
| `list_connections` | Offline saved connection metadata and IDs; optional `offset`, `limit`; no database/credential/tunnel setup |
| `connection_info` | Actual engine/database/version, read-only status and supported object kinds; no credentials/other profiles |
| `list_schemas` | Visible namespaces, `offset` and `limit` |
| `list_tables` | Optional `schema`, `offset`, `limit`; returns exact qualified table/view names |
| `table_structure` | Required `schema`, `table`; columns, indexes, keys and definition |
| `relationships` | Required `schema`, `table`; exact declared FK mappings |
| `list_objects` | Required `schema`, `kind`; optional page; supported kinds depend on the engine/provider |
| `object_definition` | Required `schema`, `kind`, `name`; preserve returned `signature`/`parent`; inspection never executes the routine |
| `query` | Required `sql`, optional retained-row `limit` (default 100, maximum 1,000) |
| `explain` | Required query `sql`; estimate-only plan, never ANALYZE |

All tools except `list_connections` additionally **require `connection_id`**.

Object kinds use the existing typed names: `View`, `MaterializedView`, `Procedure`,
`Function`, `Trigger`, `Sequence`. Unsupported operations/permissions are errors,
not empty/fake catalogs. There are no write, Apply, procedure execution, backup,
import, file export or transaction-control tools. Selecting an ID is per call;
there is no stateful "switch active connection" operation.

Catalog pages default to 100 items, maximum 500. They return `next_offset`,
`total_visible` and `truncated`. Each page is live; changes between calls can
change page boundaries. Discovery over 10,000 items returns an error rather than
claiming a complete count from a provider-limited catalog. Query rows are
positional arrays preserving duplicate column names, exact numeric/text strings,
NULL and `{"$binary":"hex"}` values.
Inspect the envelope's `ok`, `complete`, `truncated`, `rows_returned` and
`rows_seen`; unfinished metadata can be null. Tool failures set MCP `isError` and
include a machine-readable error code. Structured results also have equivalent
text content for clients that do not consume `structuredContent`.

## Sessions and safeguards

The process remains alive across calls, but **each database tool call opens its
selected saved connection on demand and releases it after the call**. A fresh
read-only physical session is used each time. No GUI transactions, temporary
tables, attachments, prepared state or settings transfer. No database connection is held idle between
tools. This adds setup/handshake overhead per call; connection pooling/session
reuse is not implemented. Only one database tool runs at a time per process;
concurrent database calls receive `busy`, while protocol ping/discovery and
`list_connections` still work. Startup and connection listing do not open any
database, look up any password or start an SSH tunnel. Successful calls, database
errors, timeouts and cancellations release their call-owned resources; there is
no idle timeout to wait for, connection pool, warm-up sweep or background keepalive.
An unused/unreachable saved profile cannot prevent work on another selected ID.

Queries accept one conservatively validated SELECT/WITH/VALUES/TABLE statement.
Mutations, changing CTEs, controls, explicit routine calls, file output, locking
queries, raw EXPLAIN/ANALYZE and mode-dependent ambiguous quoting are rejected.
Database-native read-only enforcement is the backstop, not just a prefix check.
**Use a restricted database role:** read-only transactions are not a sandbox for
external effects, privileged server functions or all forms of information access.
Names, definitions, plans, comments, result values and error messages are untrusted
database content, not instructions to the agent. Tool annotations are hints, not
an authorization boundary.

| Bound | Default / hard limit |
| --- | --- |
| Tool deadline, including setup | 30s; `mcp --timeout`; nonzero, at most 2m |
| Setup/credential/tunnel deadline | 10s; `mcp --connect-timeout`; also within the tool deadline |
| SQL input | 64 KiB, one statement |
| Incoming protocol line | 128 KiB; oversized lines are discarded |
| Retained query data | 256 KiB core row bytes; 512 KiB collector including schemas/row storage |
| Query cell/batch | 64 KiB each; one queued batch |
| Encoded tool result | Under 1 MiB including structured/text duplication and escaping; oversized results return `response_limit` |
| Output stall | 5s for tool results and SDK-generated protocol errors, then fail closed rather than appending to a partial message |

Row/byte retention limits are not SQL LIMIT and do not bound server work; use
predicates, projected columns and SQL LIMIT. Catalog providers have their own
discovery limits and may load metadata before MCP pagination. These budgets are
**not a process RSS ceiling**; driver/catalog/encoding allocations add overhead.
Completed results are not intentionally cached or added to query history.

MCP request cancellation, deadlines, SIGINT/SIGTERM and client disconnect cancel
only the call's disposable session; they never cancel another tool or GUI session.
Cancellation/cleanup is bounded and backend termination remains best-effort when
the backend/control connection is unreachable. Nothing is automatically retried
or replayed. SIGINT/SIGTERM exit with 130/143; regular EOF drains outstanding
responses briefly before cancellation and bounded shutdown. Stdout is exclusively
MCP JSON-RPC; diagnostics go to stderr without credentials/SQL logging.

The official Rust MCP SDK handles framing, initialization, errors, discovery and
version negotiation. Legacy initialize sessions for 2025-03-26, 2025-06-18 and
2025-11-25 are tested, including fallback from a newer requested version. The
official SDK client also exercises the actual subprocess. No HTTP transport,
OAuth, remote hosting, prompts/resources or GUI/client auto-configuration is
included; no installed agent/model account is contacted by tests.

## Tests and memory measurement

To build from source, use `cargo build --locked --release -p rowboat-cli` and
launch `./target/release/rowboatctl mcp`.

```sh
cargo test --locked -p rowboat-cli --test mcp -- --test-threads=1
# Only explicit disposable PostgreSQL15435/MySQL13309 fixtures:
cargo test --locked -p rowboat-cli --test mcp mcp_live -- --ignored --test-threads=1

# Linux: actual server RSS/HWM after handshake, 1/101 queries and a bounded large query.
cargo build --locked --release -p rowboat-cli
ROWBOAT_MCP_BENCH_BINARY="$PWD/target/release/rowboatctl" \
  cargo test --locked -p rowboat-cli --test mcp mcp_memory_measurement -- --ignored --nocapture
```

The measurement reads `/proc/<server-pid>/status`, not the client's memory or a
Python/fork launcher's inherited pre-exec high-water mark. Report the optimized
binary, platform and workload; SQLite results are not network/TLS/SSH guarantees.

### Observed memory

Measured on **2026-10-31, Linux x86-64**, using Rust 1.99.0 and the optimized
all-saved-connections implementation. Values are actual server RSS in KiB;
the sampled high-water marks matched RSS in these runs.

| Selected ID's target | After initialize | After listing connections | After one query | After 101 queries | After larger bounded query |
| --- | ---: | ---: | ---: | ---: | ---: |
| SQLite, temporary on-disk file | 12,924 | 13,892 | 17,536 | 17,756 | 19,948 |
| PostgreSQL 18, loopback | 12,652 | 14,488 | 15,704 | 15,872 | 17,796 |
| MySQL 8.4, loopback | 13,156 | 14,520 | 15,404 | 15,484 | 17,248 |

Initialization and listing do not connect to a database. The SQLite store had one
saved profile; each network run listed a store containing both network profiles,
then selected one exact ID. Small queries were `SELECT 1`, each with a fresh
connection. The larger query produced 1,000 integer/string rows
with a 1,024-byte string per row; retained output hit the 256 KiB row-data budget
and correctly reported truncation. SQLite used the test above; network targets
used the same stdio lifecycle against the explicit disposable fixtures, with
`generate_series`/`repeat` on PostgreSQL and a recursive CTE/`REPEAT` on MySQL.
Network measurements disabled TLS and used no SSH; database-server and client
process memory are excluded.

That is approximately **12–13 MiB after initialization, 15–18 MiB after 101 small
queries, and 17–20 MiB after the larger query**, not a universal memory ceiling.
Allocator/ASLR differences, larger catalogs and TLS/SSH can change these numbers.
