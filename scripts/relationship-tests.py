#!/usr/bin/env python3
"""Native FK graph, table-history and preview checks on isolated databases."""
from pathlib import Path
import argparse
import runpy
import time

dialog = runpy.run_path(str(Path(__file__).with_name("dialog-tests.py")))
grid = dialog["grid"]
wait, desktop = grid["wait"], grid["desktop"]


class Driver(grid["GridDriver"]):
    endpoint = ()

    def snap(self, name):
        engine = "pg" if self.pg else "sqlite"
        return desktop["Driver"].snap(self, f"{engine}-links-{name}")

    def view(self):
        return self.data()["workspaces"][0]["view"]

    def active(self):
        v = self.view()
        return v["tables"][v["selected"]]["table"]["name"] if v["tables"] else None

    def arrive(self, name):
        wait(lambda: self.active() == name, f"Did not arrive at {name}")

    def open_preview(self, name):
        self.command("open table")
        self.text(name)
        self.key("Return", "alt")
        self.arrive(name)
        assert self.view()["preview"] == 1
        assert len(self.view()["tables"]) == 2

    def exercise(self):
        self.setup(*self.endpoint)
        self.sql("""CREATE TABLE orders(id INTEGER PRIMARY KEY, customer_id INTEGER REFERENCES customers(id),
                    reference TEXT NOT NULL, amount INTEGER NOT NULL);
                    CREATE TABLE products(id INTEGER PRIMARY KEY, title TEXT NOT NULL, price INTEGER);
                    CREATE TABLE order_items(order_id INTEGER REFERENCES orders(id),
                      product_id INTEGER REFERENCES products(id), quantity INTEGER,
                      PRIMARY KEY(order_id, product_id));
                    INSERT INTO orders VALUES(10,1,'NS-001',350),(11,1,'NS-002',175),(12,2,'SP-001',825);
                    INSERT INTO products VALUES(20,'Oak desk',175),(21,'Lamp',65);
                    INSERT INTO order_items VALUES(10,20,2),(11,20,1);""")
        self.start("--connection", "Workshop")
        self.table()
        self.key("Right")
        assert self.copy() == "North Star"
        self.command("related rows")
        time.sleep(.25)
        self.snap("children")
        self.key("Return")
        self.arrive("orders")
        assert self.copy() == "10"
        self.key("Right")
        self.key("Right")
        self.snap("orders")
        assert self.copy() == "NS-001"
        self.command("related rows")
        time.sleep(.25)
        self.snap("both")
        if not self.pg:  # Outgoing keys first in SQLite; PostgreSQL orders by source.
            self.key("Down")
        self.key("Return")
        self.arrive("order_items")
        self.key("Right")
        assert self.copy() == "20"
        self.snap("links-in-grid")
        self.click(418, 183)  # Direct product_id FK on the first filtered row.
        time.sleep(.25)
        self.snap("from-cell")
        self.key("Return")
        self.arrive("products")
        self.key("Right")
        assert self.copy() == "Oak desk"
        self.key("Left", "alt")
        self.arrive("order_items")
        assert self.copy() == "20"
        for table, cell in (("orders", "NS-001"), ("customers", "North Star")):
            self.key("Left", "alt")
            self.arrive(table)
            assert self.copy() == cell
        self.key("Right", "alt")
        self.arrive("orders")
        assert self.copy() == "NS-001"
        self.command("relationship diagram")
        time.sleep(.35)
        self.snap("diagram")
        self.key("Page_Down")
        self.key("Return")
        time.sleep(.3)
        self.key("Home")
        self.key("Page_Down")
        self.key("Return")
        time.sleep(.3)
        self.key("Home")
        self.snap("expanded")
        self.key("minus")
        self.drag(400, 424, 451, 467)
        self.snap("panned")
        self.key("Home")
        self.click(263, 147)
        self.text("products")
        self.snap("search")
        self.key("Return")
        time.sleep(.35)
        self.snap("product")
        self.click(1157, 735)
        self.arrive("products")
        self.key("Home", "ctrl")
        self.key("Right")
        assert self.copy() == "Oak desk"
        self.key("w", "ctrl")
        self.arrive("orders")
        self.key("Left", "alt")
        self.arrive("customers")
        assert self.copy() == "North Star"
        self.command("refresh table")
        time.sleep(.3)
        assert self.copy() == "North Star"
        self.sql("UPDATE customers SET name='Cardinal' WHERE id=1")
        self.command("refresh table")
        time.sleep(.3)
        self.run("wl-copy", "no selection")
        assert self.copy() == "no selection", "Stale selection after underlying change"
        self.snap("cleared")
        self.open_preview("products")
        self.open_preview("order_items")
        self.snap("preview")
        offset = 62 if self.pg else 0
        self.modified_click("alt", 66, 319 + offset)
        self.arrive("orders")
        assert self.view()["preview"] == 1 and len(self.view()["tables"]) == 2
        self.snap("keep-control")
        self.click(503, 70)  # Keep preview
        wait(lambda: self.view().get("preview") is None, "Preview not kept")
        self.snap("kept")
        self.click(145, 351 + offset)  # Row whitespace before the SELECT and bookmark buttons
        self.arrive("products")
        assert len(self.view()["tables"]) == 3 and self.view().get("preview") is None
        self.command("relationship diagram")
        time.sleep(.3)
        dialog["resolution"](self, 800, 540)
        self.key("Page_Down")
        self.snap("narrow")
        self.click(594, 476)
        self.arrive("order_items")
        wait(lambda: self.view()["tables"][self.view()["selected"]]["structure"],
             "Open structure selected a data tab")
        time.sleep(.2)
        self.snap("structure")
        original = dialog["crop"](self.env, 266, 220, 440, 154)
        self.key("f", "ctrl")
        self.text("PRODUCT_ID")
        self.key("a", "ctrl")
        assert self.copy() == "PRODUCT_ID", "Find did not focus structure search"
        assert dialog["crop"](self.env, 266, 220, 440, 154) != original, "Column list stayed unfiltered"
        self.snap("filtered")
        self.key("Escape")
        assert dialog["crop"](self.env, 266, 220, 440, 154) == original, "Escape did not clear the filter"
        self.click(742, 113)  # Copy DDL
        ddl = self.run("wl-paste", "-n")
        assert all(s in ddl.lower() for s in ("create table", "order_items", "quantity", "product_id")), ddl
        dialog["resolution"](self, 1280, 800)
        self.snap("wide")
        self.quit()
        saved = (self.state / "session.json").read_text()
        assert "NS-001" not in saved and "North Star" not in saved and "Oak desk" not in saved
        print(("PostgreSQL" if self.pg else "SQLite") +
              ": FK trail, diagram expansion, drag, search, data, narrow structure, column search, DDL copy, selection proof, click and Alt-click passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("sqlite", "postgres", "both"), default="both")
    args = parser.parse_args()
    if args.engine != "postgres":
        grid["run"](Driver)
    if args.engine != "sqlite":
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Driver.endpoint = db
            grid["run"](Driver)
