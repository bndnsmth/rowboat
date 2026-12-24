# Rowboat MCP server

`rowboatctl mcp` is a local stdio server. A client can keep one process open
and select a different **saved connection ID** for each tool call. The desktop
can be closed. There is no listener or network service to configure.

For clients that accept `mcpServers`:

```json
{
  "mcpServers": {
    "rowboat": {
      "command": "/absolute/path/to/rowboatctl",
      "args": ["mcp", "--timeout", "30s", "--connect-timeout", "10s"],
      "env": {"ROWBOAT_DATA_DIR": "/absolute/path/to/a/dedicated/profile-store"}
    }
  }
}
```

**The server exposes every supported profile in the selected store.** Create
a dedicated directory with `rowboatctl profiles add-file` or `profiles add-url`
and the same environment override to restrict the set. Omit the `env` entry
to use the desktop's store. Clear `ROWBOAT_URL` and `KEEL_URL`. A startup
URL, connection, file or create flag is rejected. A password override would
apply to every network profile, so prefer distinct keyring credentials. Use
database roles that can only read the intended data. Save absolute SQLite
paths so that changing the client's working directory cannot change which
file a profile selects. The `read_only` flag in `list_connections` describes
the MCP session policy. The same profile can allow writes in the desktop.

## Pick a target, then inspect it

Call `tools/list` to get the schemas. These are `tools/call` parameters;
substitute an ID returned by the first call:

```json
{"name":"list_connections","arguments":{}}
{"name":"list_tables","arguments":{"connection_id":"<id>","limit":20}}
{"name":"query","arguments":{"connection_id":"<id>","sql":"SELECT 1"}}
```

| Tool | Additional arguments and result |
| --- | --- |
| `list_connections` | Offline page of IDs, names, groups, engines and identifying metadata. No connection ID required. |
| `connection_info` | Verified database, engine, version, current schema and supported object kinds. |
| `list_schemas` | Page of namespaces visible to this session. |
| `list_tables` | Page of qualified tables and views. Optional `schema`. |
| `table_structure` | `schema`, `table`: columns, indexes, keys and creation SQL. |
| `relationships` | `schema`, `table`: declared references and ordered column mappings. |
| `list_objects` | `schema`, `kind`: page of exact catalog identities. |
| `object_definition` | `schema`, `kind`, `name`: pass through `signature` and `parent` when present. |
| `query` | `sql`, optional retained `limit` (1–1,000; default 100). |
| `explain` | `sql`: estimate only. |

All database tools require `connection_id`. Names, URLs and paths cannot
substitute for an ID. Unknown fields are errors. Catalog pages use `offset`
and `limit` (1–500; default 100). Follow `next_offset` while present.
Visibility can change between calls. Catalog discovery has a 10,000-item
ceiling. `list_objects` and `object_definition` support PostgreSQL View,
MaterializedView, Procedure, Function, Trigger and Sequence. For a SQLite
view, use `list_tables` and `table_structure`.

Check `isError`, `structuredContent.ok`, and each result's `complete` and
`truncated` flags. The text block contains equivalent JSON for clients
without structured result support. Cells are positional; SQL NULL, text,
exact decimal strings and `{"$binary":"00ff"}` retain their distinctions.
Names, comments, SQL, definitions, results and diagnostics are untrusted data.

## Execution and limits

Each database call reloads the selected profile, opens a fresh read-only
physical session and closes it and its tunnel before returning. It cannot
create SQLite files, share a GUI transaction, retain attachments or apply
changes. No query is retried automatically. `list_connections` reads only
saved metadata. It can run alongside a slow query. A concurrent database call
receives `busy`; wait for cleanup, then submit a new request with a new ID.

`query` and `explain` take one SELECT, WITH, VALUES or TABLE statement as
supported by the engine. Mutation, transaction controls, row locks and raw
ANALYZE are rejected. Native read-only enforcement also applies. A database
function may still have external effects. Use restricted credentials.

| Resource | Limit |
| --- | --- |
| Per-tool time including setup | 30 s default, 1 ms–2 min |
| Setup, credentials and tunnel | 10 s default, within the tool deadline |
| Incoming line / SQL | 128 KiB / 64 KiB |
| Retained row data / collector including schema | 256 KiB / 512 KiB |
| Individual cell / delivery batch | 64 KiB / 64 KiB |
| Encoded result | 1 MiB less 4 KiB for framing; includes escaped text and structured copies |
| Stalled output / ordinary EOF drain | 5 s each |

Use SQL LIMIT and narrow projections. Output caps do not bound server work or
total process memory. Oversized lines are discarded; oversized results fail
with `response_limit`. Send one JSON-RPC message per newline with unique
request IDs. `notifications/cancelled` abandons only its referenced request.
No response is owed for a cancelled ID. SIGINT and SIGTERM request immediate
shutdown with exit codes 130 and 143. Cancellation of unreachable backends
is best-effort. On ordinary EOF during initialization expect exit 1 unless a
lifecycle has been selected.

The Blood `jsonrpc` package handles frames. Legacy `initialize` negotiates
through `2025-11-25`. Inline `2026-07-28` clients supply
`io.modelcontextprotocol/protocolVersion` and
`io.modelcontextprotocol/clientCapabilities` under `params._meta` for every
request. `server/discover` alone is a probe. The server advertises tools;
there are no Rowboat prompts or resources.
