BEGIN;
CREATE TABLE customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    region TEXT NOT NULL
);
CREATE TABLE orders (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER REFERENCES customers(id),
    placed TEXT NOT NULL,
    status TEXT NOT NULL,
    total_cents INTEGER NOT NULL
);
CREATE TABLE products (id INTEGER PRIMARY KEY, name TEXT NOT NULL, sku TEXT UNIQUE);
CREATE TABLE order_items (
    order_id INTEGER REFERENCES orders(id),
    product_id INTEGER REFERENCES products(id),
    quantity INTEGER,
    PRIMARY KEY(order_id, product_id)
);
CREATE VIEW open_orders AS SELECT * FROM orders WHERE status = 'open';
INSERT INTO customers VALUES
    (1,'North Star','West'), (2,'Blue Harbor','East'), (3,'Juniper House','South'), (4,'Saffron Press','North'),
    (5,'Cedar & Pine','West'), (6,'Mill Street','North'), (7,'Cobalt Studio','South'), (8,'Field Supply','East');
WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<80)
INSERT INTO orders
SELECT 4018+x, (x*3)%8+1, date('2026-12-22','-' || x || ' days'),
       CASE x%5 WHEN 1 THEN 'open' WHEN 2 THEN 'shipped' WHEN 3 THEN 'processing' ELSE 'paid' END,
       1250+(x*12497)%90000
FROM n;
COMMIT;
