[![BloodPkg](https://bloodpkg.org/badge/bndnsmth/rowboat.svg)](https://bloodpkg.org/pkg/bndnsmth/rowboat/)

<div align="center">
  <img src="packaging/dev.bndnsmth.rowboat.svg" width="96" height="96" alt="Rowboat">
  <h1>Rowboat</h1>
  <p><strong>All SQL. No distractions.</strong></p>
  <p>A native PostgreSQL and SQLite workbench for Linux and macOS.<br>
  One desktop app, a standalone CLI and a read-only MCP server, built in <a href="https://github.com/anomalyco/blood">Blood</a>.</p>
  <p><a href="#get-started">Get started</a> · <a href="#try-a-small-database">Try the sample</a> · <a href="docs/USAGE.md">User guide</a> · <a href="docs/MCP.md">MCP</a></p>
</div>

![Rowboat showing a SQL join and 30 recent orders from the sample SQLite shop](docs/captures/query.png)

Use **Quick Open** to jump to an orders table. Hover over a foreign key
to see the customer behind an order. Choose **Run & Compare** after
editing a query to see which rows changed and how long each run took.

- **Write SQL.** Generate a SELECT from Explorer, expand `*`, or insert a
  JOIN condition based on a foreign key. Hover over a column for its type
  and keys. Review and undo suggested corrections before you run anything.
- **Organize a workspace.** Bookmark tables and views in Explorer. Drag SQL
  and table tabs into place and pin the ones you use most. Their order
  returns when you reopen the workspace offline.
- **Explore results.** Drag headers, freeze any column and save named layouts.
  Chart loaded rows, profile a column or turn a selection into an editable
  query. Select a range to copy its sum, average or SQL.
- **Revisit a query.** Restore an earlier version from the tab’s timeline.
  Compare execution plans to see how an edit changed the database’s approach.
- **Review changes.** Stage edits and check the original values and generated
  SQL before applying them. Mark a connection **Production** for a visible
  warning and [optional write confirmations](docs/USAGE.md#environment-and-write-confirmations).
  Track open transactions across workspaces with adjustable time warnings.
  Direct SQL can take effect immediately.
- **Make it yours.** Choose from 22 palettes, follow your desktop or Omarchy
  theme, and set separate interface and editor fonts.

Rowboat is [MIT licensed](LICENSE) and works without a Rowboat account.
The [optional AI tools](docs/USAGE.md#optional-ai) use an agent you install
and the context you choose to share.

## Get started

### Install

Install the latest [published release](https://github.com/bndnsmth/rowboat/releases)
with [mise](https://mise.jdx.dev/):

```sh
mise use -g github:bndnsmth/rowboat@latest
rowboatctl --version
rowboat
```

Or download the archive and `.sha256` file for your platform. After
[verifying and extracting](docs/DISTRIBUTION.md#using-an-archive), run
`bin/rowboat` in place or use `bash install.sh` for both commands and a
desktop launcher. The macOS archive includes `Rowboat.app`.

| Platform | Targets | Requirements |
| --- | --- | --- |
| Linux | x86-64, ARM64 | glibc 2.35+, Wayland or X11 for the desktop |
| macOS | Apple Silicon, Intel | macOS 15+, ad hoc signed, unnotarized |

See [platform requirements](docs/DISTRIBUTION.md#platform-requirements) for graphics
libraries, credentials, SSH and backup tools. To run the code in this checkout,
build from source.

### Build from source

On Linux or Apple Silicon, install [mise](https://mise.jdx.dev/) and the
[native dependencies](docs/DISTRIBUTION.md#source-build). From the repository root:

```sh
mise install
make deps check test release
bin/rowboatctl --version
bin/rowboat
```

This builds both commands with Blood 0.0.19. The
[Intel Mac build](docs/DISTRIBUTION.md#cross-architecture-checks-and-ci)
uses a separate compilation step on Linux.

## Try a small database

With no saved connections, choose **Try Rowboat** in Connections. Rowboat
creates a private SQLite **Sample shop**, opens three example queries and
runs **Recent orders**. You can explore the shop without a server or login.
Right-click the `amount` header and choose **Profile column…**. Then run
**Best sellers** and choose **Query actions → Quick charts…**. Switch to
**Scatter** to compare units sold with sales for each product.

![Quick charts showing sales for eight products in the sample shop](docs/captures/quick-charts.png)

If you already have connections, you can try the walkthrough in a temporary
directory. Run these commands from an extracted archive or a built source
tree. The last command opens the desktop and **runs** the sample query.

```sh
(
  set -eu
  demo=$(mktemp -d)
  echo "Example directory: $demo"
  unset ROWBOAT_URL KEEL_URL KEEL_DATA_DIR ROWBOAT_PASSWORD KEEL_PASSWORD
  export ROWBOAT_DATA_DIR="$demo/state"
  bin/rowboatctl --database-file "$demo/shop.sqlite" --create query --file docs/examples/shop.sql
  bin/rowboatctl profiles add-file "$demo/shop.sqlite" --name Shop
  bin/rowboatctl --connection Shop --read-only relationships orders --schema main
  bin/rowboat --connection Shop --query docs/examples/orders.sql
)
```

You should see 30 orders, starting with **4019** for **Saffron Press**.
The shell restores your environment when you quit. The printed directory
keeps the database and drafts until you remove it.

### Try an edit

The sample query joins two tables, so its grid is read-only. Open the source
table to change the status of one order:

1. Press **Ctrl+P** on Linux or **⌘P** on macOS, type `orders` and open **main.orders**.
2. Select `open` in the **status** column of order **4019**. Press Enter,
   replace it with `paid` and press **Ctrl+Enter** or **⌘Return**.
3. Check the key, original value and proposed change. **Undo** leaves the
   database untouched. **Apply change** saves the edit in the default autocommit mode.
4. Return to **Recent orders** (or `orders.sql`) and run it again to see the updated status.

![Review changes shows the original status, proposed status and SQL for order 4019](docs/captures/changes.png)

## CLI and MCP

`rowboatctl` works with the desktop closed. Give it a saved profile, a
PostgreSQL URL or a SQLite file. For example, with a saved `Reports` profile:

```sh
rowboatctl --connection Reports --read-only tables
rowboatctl --connection Reports --read-only query --format json-envelope \
  --sql 'SELECT id, status FROM orders ORDER BY id LIMIT 20'
rowboatctl skills get core --full
```

Use `query-stream` for newline-delimited JSON. The
[automation guide](docs/USAGE.md#automation-and-data-movement) covers limits,
exit codes, imports, exports and backups.

`rowboatctl mcp` serves ten read-only tools over stdio. It exposes **every
supported profile in its store**. Use a separate `ROWBOAT_DATA_DIR` and
restricted database roles to limit access. [Set up an MCP client →](docs/MCP.md)

## Learn more

- [Daily work and keyboard shortcuts](docs/USAGE.md#daily-work) · [Features and limits](docs/FEATURES.md)
- [Release builds and installation](docs/DISTRIBUTION.md) · [Security](SECURITY.md)
- [Architecture](docs/ARCHITECTURE.md) · [Adding an engine](docs/ENGINES.md)
- [Contributing](CONTRIBUTING.md) · [Running tests](docs/TESTING.md)
- [Third-party notices](docs/NOTICES.md) · [License](LICENSE)
