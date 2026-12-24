#!/usr/bin/env python3
"""Exercise overflow, grants and keyboard search on real 10,000-name catalogs."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import statistics
import time

latency = runpy.run_path(str(Path(__file__).with_name("edit-latency-tests.py")))
stream, tx, grid = latency["stream"], latency["tx"], latency["grid"]
desktop, Atspi = stream["desktop"], stream["Atspi"]
button, item, field = Atspi.Role.PUSH_BUTTON, Atspi.Role.LIST_ITEM, Atspi.Role.ENTRY
selected, focused = Atspi.StateType.SELECTED, Atspi.StateType.FOCUSED
cpu = next(row.split(":", 1)[1].strip() for row in Path("/proc/cpuinfo").read_text().splitlines()
           if row.startswith("model name"))


class Driver(stream["Driver"]):
    def snap(self, label):
        return desktop["Driver"].snap(self, "catalog-" + self.schema + "-" + label)

    def quick(self):
        self.key("p", "ctrl")
        self.find("Quick Open", Atspi.Role.DIALOG)
        self.find("Search", field, focused)

    def match(self, title):
        return self.find(title + " · ", item, selected)

    def key_to_match(self, key, title):
        """Time wtype launch through the first AT-SPI tree containing the new selection."""
        expected = title + " · "
        start = time.perf_counter_ns()
        self.run("wtype", "-k", key)
        while time.perf_counter_ns() - start < 2_000_000_000:
            rows = self.cache.GetItems(dbus_interface=stream["at"]["PREFIX"] + "Cache", timeout=3)
            for *_, name, role, description, bits in rows:
                if (role == int(item) and name.startswith(expected) and
                        bits[int(selected) // 32] & (1 << (int(selected) % 32))):
                    return round((time.perf_counter_ns() - start) / 1e6, 3)
            time.sleep(.002)
        raise AssertionError(f"{key}: expected {title}")

    def search(self):
        assert self.find("Search", field, focused).text() == ""
        report = {"cpu": cpu, "gui_sha256": hashlib.sha256(desktop["GUI"].read_bytes()).hexdigest(),
                  "objects": 10000, "samples_ms": []}
        self.paste("ledger_")
        self.match(f"{self.schema}.ledger_0000")
        self.find("First 80 matches")
        for digit in "381264975" * 3:
            for key, suffix in ((digit, f"{digit}000"), ("BackSpace", "0000")):
                elapsed = self.key_to_match(key, f"{self.schema}.ledger_{suffix}")
                report["samples_ms"].append(elapsed)
        samples = report["samples_ms"]
        report["median_ms"] = round(statistics.median(samples), 3)
        report["p95_ms"] = round(statistics.quantiles(samples, n=20, method="inclusive")[18], 3)
        out = desktop["OUT"]
        out.mkdir(exist_ok=True, parents=True)
        (out / f"search-{self.schema}.json").write_text(json.dumps(report, indent=2) + "\n")
        print(f"{self.schema}: {len(samples)} keys, 10,000 names: {report['median_ms']} ms median, "
              f"{report['p95_ms']} ms p95 (wtype launch through selected accessible match)")
        self.text("9876")
        self.match(f"{self.schema}.ledger_9876")
        self.snap("tail")
        self.key("a", "ctrl")
        self.paste("ldgr 9876")
        self.match(f"{self.schema}.ledger_9876")
        self.key("Escape")
        self.find("SQL editor", field, focused)


class SQLite(Driver):
    schema = "main"
    catalog_timeout = 45

    def retry_catalog(self):
        self.find("Retry", button).press()
        # Retry remains visible while the 10,000-object catalog is rebuilding.
        # Wait for the healthy Explorer action before checking its contents.
        def ready():
            tree = self.tree()
            for node in tree:
                if any(s in node.name for s in ("Query deadline exceeded", "Catalog read timed out",
                                                "Database context verification timed out")):
                    raise AssertionError(f"SQLite catalog retry failed: {node.name}")
            return any(n.role == button and n.name == "Refresh" for n in tree)

        stream["wait"](ready, "SQLite Explorer did not recover after Retry", timeout=self.catalog_timeout)

    def exercise(self):
        self.setup()
        for start in range(0, 9999, 200):
            sql = "".join(f"CREATE VIEW ledger_{i:04d} AS SELECT {i} AS id;"
                          for i in range(start, min(9999, start + 200)))
            self.sql("BEGIN;" + sql + "COMMIT;")
        self.sql("CREATE TABLE overflow(id INTEGER)")
        with self.window():
            # Opening this fixture parses 10,001 schema definitions before
            # discovery can report overflow. Time the keystrokes separately.
            self.find("Explorer unavailable", timeout=self.catalog_timeout)
            self.find("Retry", button)
            script = "PRAGMA cache_size=-7143; SELECT 734 AS id;"
            assert self.run_all(script, 1)["row_count"] == 1
            self.key("Page_Down", "alt")
            assert self.first_cell() == "734"
            self.quick()
            self.find("All-schema search unavailable")
            self.snap("overflow")
            self.key("Escape")
            self.sql("DROP TABLE overflow")
            # SQL still needs to verify the destination. It must not retry an
            # oversized catalog on each query just because the file is local.
            assert not self.run_all("SELECT 735 AS id;", 2).get("error")
            assert self.first_cell() == "735"
            self.find("Explorer unavailable")
            self.retry_catalog()
            self.find("10000 · p1", timeout=15)
            assert self.first_cell() == "735"
            self.history(2)
            self.quick()
            self.find("10000 tables and views across schemas")
            self.search()
            self.history(2)
            self.command("focus table explorer")
            self.find("Filter objects", field, focused)
            self.key("End")
            self.find("10000 · p50")
            self.find('"main"."ledger_9998"')
            self.key("Return", "alt")
            self.find("1 row, 1 column", Atspi.Role.TABLE, focused)
            self.key("Home", "ctrl")
            assert self.copy() == "9998"
            self.command("show sql editor")
            assert self.find("SQL editor", field, focused).text() == "SELECT 735 AS id;"
            self.history(2)
            self.run_all("PRAGMA cache_size", 3)
            assert self.first_cell() == "-7143"
            self.detached()
        print("SQLite: overflow, independent SQL, same-session retry, page 50 and detached namespace recovery passed")

    def detached(self):
        # A fallback is only known once its catalog succeeds. Drop a selected
        # attachment just as main crosses the bound: Retry should be the action
        # that observes the scope change and retires the original table tabs.
        sql = ("ATTACH DATABASE ':memory:' AS archive; CREATE TABLE archive.receipts(id INTEGER PRIMARY KEY);"
               "INSERT INTO archive.receipts VALUES (42);")
        assert not self.run_all(sql, 4).get("error")
        self.command("switch schema")
        self.text("archive")
        self.key("Return")
        self.find("Choose Explorer namespace · archive")
        self.command("focus table explorer")
        self.find("Filter objects", field, focused)
        self.key("Home")
        self.key("Return")
        self.find("1 row, 1 column", Atspi.Role.TABLE, focused)
        self.key("Home", "ctrl")
        assert self.copy() == "42"
        tables = lambda: [t["table"] for t in self.data()["workspaces"][0]["view"].get("tables", [])]
        stream["wait"](lambda: tables() == [{"schema": "archive", "name": "receipts"}], "Missing archive view")
        self.command("show sql editor")
        assert not self.run_all("CREATE TABLE main.overflow(id); DETACH DATABASE archive; SELECT 736;", 5).get("error")
        self.find("Explorer unavailable")
        self.find("Choose Explorer namespace · archive")
        assert tables() == [{"schema": "archive", "name": "receipts"}]
        self.snap("fallback-blocked")
        self.sql("DROP TABLE overflow")
        self.retry_catalog()
        self.find("Choose Explorer namespace · main")
        self.find("10000 · p1")
        stream["wait"](lambda: not tables(), "Verified fallback kept a detached table in recovery")
        self.key("Page_Up", "alt")
        assert self.first_cell() == "736"
        self.snap("fallback-verified")
        self.history(5)


class CatalogTrace(latency["Delay"]):
    """Count the two forms of verification independently of user SQL."""
    catalogs = identities = 0

    def classify(self, tag, body):
        if tag in (b"Q", b"P"):
            sql = body.split(b"\0", 2)[int(tag == b"P")].strip().lower()
            if sql.startswith(b"with visible_names as ("):
                self.catalogs += 1
            elif sql.startswith(b"select pg_catalog.current_database(),pg_catalog.current_schema()"):
                self.identities += 1
        return super().classify(tag, body)


class Postgres(Driver):
    schema = "archive"
    endpoint = ()

    def sql(self, text):
        return tx["Driver"].sql(self, text)

    def fixtures(self):
        self.sql("""
            CREATE ROLE catalog_reader;
            CREATE SCHEMA billing;
            CREATE SCHEMA archive;
            CREATE SCHEMA "billing.eu";
            CREATE SCHEMA no_scope;
            CREATE VIEW public.invoices AS SELECT 11 AS id;
            CREATE VIEW billing.invoices AS SELECT 22 AS id;
            CREATE VIEW archive.invoices AS SELECT 33 AS id;
            CREATE VIEW "billing.eu".orders AS SELECT 44 AS id;
            CREATE VIEW billing."eu.orders" AS SELECT 55 AS id;
            CREATE VIEW no_scope.hidden_schema AS SELECT 66 AS id;
            GRANT SELECT ON no_scope.hidden_schema TO catalog_reader;
            GRANT USAGE ON SCHEMA billing,archive,"billing.eu" TO catalog_reader;
        """)
        for start in range(0, 9994, 500):
            self.sql(f"""DO $$ BEGIN
                FOR i IN {start}..{min(9993, start + 499)} LOOP
                    EXECUTE format('CREATE VIEW archive.ledger_%s AS SELECT %s AS id',
                                   to_char(i, 'FM0000'),i);
                END LOOP;
            END $$""")
        self.sql("""
            GRANT SELECT ON ALL TABLES IN SCHEMA public,archive,billing,"billing.eu" TO catalog_reader;
            CREATE TABLE billing.hidden_table(id int);
        """)

    def exercise(self):
        self.setup(*self.endpoint)
        self.fixtures()
        fault = CatalogTrace(self.endpoint[0])
        with fault.serve() as port:
            settings = self.data("state")
            settings["connections"][0]["port"] = port
            (self.state / "state.json").write_text(json.dumps(settings))
            with self.window():
                self.find("customers")
                assert not self.run_all("SET ROLE catalog_reader", 1).get("error")
                self.quick()
                self.find("10000 tables and views across schemas")
                with fault.measure(verification=False) as p:
                    self.search()
                    self.command("open table")
                    self.find("Open table", Atspi.Role.DIALOG)
                    self.find("10000 tables and views across schemas")
                    self.paste("hidden_")
                    self.find("No matches")
                    self.key("a", "ctrl")
                    self.paste("INVOICES")
                    self.match("public.invoices")
                    self.find("archive.invoices · View", item)
                    self.find("billing.invoices · View", item)
                    self.snap("duplicates")
                    self.key("a", "ctrl")
                    self.paste("orders")
                    self.find('"billing.eu"."orders" · View', item)
                    self.find('"billing"."eu.orders" · View', item)
                    self.snap("dots")
                    self.key("a", "ctrl")
                    self.paste('"billing"."eu.orders"')
                    self.match('"billing"."eu.orders"')
                    self.history(1)
                assert p.exchanges == 0 and p.simple == 0 and p.execute == 0, p
                self.key("Return", "alt")
                self.find("1 row, 1 column", Atspi.Role.TABLE, focused)
                self.key("Home", "ctrl")
                assert self.copy() == "55"
                self.command("show sql editor")
                self.find("Choose Explorer namespace · public")
                self.history(1)
                self.sql("GRANT SELECT ON billing.hidden_table TO catalog_reader")
                self.find("Refresh", button).press()
                self.quick()
                self.find("All-schema search unavailable")
                self.paste("invoices")
                self.match("public.invoices")
                assert not any("billing.invoices" in n.name for n in self.tree())
                self.key("Escape")
                self.sql("REVOKE SELECT ON billing.hidden_table FROM catalog_reader")
                self.quick()
                self.find("10000 tables and views across schemas")
                self.paste("billing.invoices")
                self.match("billing.invoices")
                self.key("Escape")
                self.history(1)
                self.retry(fault)
                assert fault.accepted == 1
        print("PostgreSQL: grants, local search, duplicate and quoted names, overflow, SQL-only verification and retry passed")

    def retry(self, fault):
        self.sql("REVOKE SELECT ON pg_catalog.pg_namespace FROM PUBLIC")
        before = fault.catalogs, fault.identities
        assert not self.run_all("SELECT 736", 2).get("error")
        self.find("Explorer unavailable")
        assert (fault.catalogs, fault.identities) == (before[0] + 1, before[1] + 1)
        self.sql("GRANT SELECT ON pg_catalog.pg_namespace TO catalog_reader")
        assert not self.run_all("SELECT 737", 3).get("error")
        assert self.first_cell() == "737"
        self.find("Explorer unavailable")
        assert (fault.catalogs, fault.identities) == (before[0] + 1, before[1] + 2)
        self.find("Retry", button).press()
        self.find("customers")
        assert self.first_cell() == "737"
        assert not self.run_all("SELECT 738", 4).get("error")
        assert self.first_cell() == "738"
        assert (fault.catalogs, fault.identities) == (before[0] + 3, before[1] + 2)
        # The transaction control has its own explicit catalog refresh.
        self.sql("REVOKE SELECT ON pg_catalog.pg_namespace FROM catalog_reader")
        assert not self.run_all("SELECT 739", 5).get("error")
        self.find("Explorer unavailable")
        self.find("Begin", button).press()
        self.find("Commit", button)
        self.sql("GRANT SELECT ON pg_catalog.pg_namespace TO catalog_reader")
        self.find("Rollback", button).press()
        self.find("Transaction rolled back")
        self.find("customers")
        assert self.first_cell() == "739"
        assert (fault.catalogs, fault.identities) == (before[0] + 5, before[1] + 3)
        self.history(5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--case", choices=("sqlite", "postgres", "all"), default="all")
    case = parser.parse_args().case
    if case in ("sqlite", "all"):
        grid["run"](SQLite)
    if case in ("postgres", "all"):
        with grid["edit"]["fixtures"]["postgres"]() as db:
            Postgres.endpoint = db
            grid["run"](Postgres)
