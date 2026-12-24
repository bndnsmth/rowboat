#!/usr/bin/env python3
"""Build a version-6 offline workspace for the native headless smoke test."""
import hashlib
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
root.mkdir(mode=0o700, exist_ok=True)
owner = "shop-demo"
query = Path("docs/examples/orders.sql").read_text()
saved = {"id": "q1", "name": "Recent orders", "sql": query}
metadata = {"folder": "Sales", "connection_id": owner}
daily = """SELECT placed, sum(total_cents) / 100.0 AS revenue
FROM orders
WHERE placed >= :start_date
  AND status = :status
  AND total_cents > :minimum
GROUP BY placed
ORDER BY placed DESC;"""
lookup = """SELECT id, name, email
FROM customers
WHERE name LIKE :customer;"""
state = {
    "connections": [{"id": owner, "name": "Shop", "group": "Development", "color": "blue",
                     "engine": "Sqlite", "host": "", "port": 0, "username": "", "database": "",
                     "ssl_mode": "disable", "read_only": False, "file": {"path": "/demo/shop.sqlite"}}],
    "snippets": [
        saved,
        {"id": "q2", "name": "Customer lookup", "sql": lookup},
        {"id": "q3", "name": "Daily revenue", "sql": daily},
    ],
    "query_metadata": {"q1": metadata, "q2": {"folder": "Support"}, "q3": metadata},
    "snippet_templates": [{"id": "s1", "name": "Select by key", "trigger": "sel",
                           "body": "SELECT ${1:id} FROM ${table:orders} WHERE ${1} = ${0}"}],
    "history": [
        {"id": f"h{i}", "connection_id": owner, "sql": sql,
         "executed_at": f"2026-12-22T1{i}:28:08Z", "elapsed_ms": 2 + i, "row_count": rows}
        for i, (sql, rows) in enumerate([(query, 30), (lookup, 2), (daily, 8)])
    ],
}
session = {
    "version": 6,
    "active_tab": 8,
    "tabs": [
        {"id": 7, "connection_id": owner, "title": "Recent orders", "sql": query},
        {"id": 8, "connection_id": owner, "title": "Daily total", "sql": daily},
    ],
    "workspaces": [{
        "documents": {"7": {"Saved": {"baseline": {"snippet": saved, "metadata": metadata}}}},
        "connection_id": owner, "active_tab": 8, "open": True, "focused_pane": 0,
        "view": {"on_table": True, "selected": 0, "panes": {}, "cursors": {"7": 24, "8": 11}, "tables": [{
            "table": {"name": "orders", "schema": "main"}, "kind": "TABLE",
            "target": hashlib.sha256(b"offline-demo").hexdigest(),
            "shape": hashlib.sha256(b"demo-columns").hexdigest(),
            "column_count": 6, "hidden": [4], "freeze": True, "widths": [], "auto_last": False, "structure": False,
            "filter": "Omitted", "order": [["placed", False], ["id", True]],
        }]},
    }],
}
for name, data in [("state", state), ("session", session)]:
    with (root / f"{name}.json").open("x") as handle:
        json.dump(data, handle)
