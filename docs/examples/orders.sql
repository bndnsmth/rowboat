SELECT o.id, c.name AS customer, c.region, o.placed, o.status,
       printf('%.2f', o.total_cents / 100.0) AS amount
FROM orders AS o
JOIN customers AS c ON c.id = o.customer_id
ORDER BY o.placed DESC, o.id
LIMIT 30;
