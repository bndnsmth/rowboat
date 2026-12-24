// Exercise the real bridge and observe PGresults before Rowboat flattens them.
#include <libpq-fe.h>
#include <stdio.h>
#include <string.h>

int rb_pg_rows(PGconn *db, int limit);

static int check(PGconn *db, int limit) {
    int chunked = EXPECT_BUNDLED && limit > 1;
    ExecStatusType expected = chunked ? PGRES_TUPLES_CHUNK : PGRES_SINGLE_TUPLE;
    int rows = 0, largest = 0, done = 0;
    if (!PQsendQuery(db, "SELECT i FROM row_probe ORDER BY i") || !rb_pg_rows(db, limit))
        return 0;

    for (;;) {
        // Match the bridge caller's readiness check, including the second
        // parse inside PQgetResult. The runner bounds blocking reads.
        while (PQisBusy(db))
            if (!PQconsumeInput(db)) return 0;
        PGresult *r = PQgetResult(db);
        if (!r) break;
        ExecStatusType status = PQresultStatus(r);
        int n = PQntuples(r);
        int valid = !done && ((status == PGRES_TUPLES_OK && n == 0) ||
                              (status == expected && n >= 1 && n <= (chunked ? limit : 1)));
        done = status == PGRES_TUPLES_OK;
        for (int i = 0; valid && i < n; ++i) {
            char value[16];
            snprintf(value, sizeof value, "%d", ++rows);
            valid = PQnfields(r) == 1 && strcmp(PQgetvalue(r, i, 0), value) == 0;
        }
        if (!valid)
            fprintf(stderr, "Unexpected result: %s (%d rows), at row %d\n", PQresStatus(status), n, rows);
        PQclear(r);
        if (!valid) return 0;
        if (n > largest) largest = n;
    }
    printf("limit=%d %s rows=%d largest=%d\n", limit, PQresStatus(expected), rows, largest);
    return done && rows == 97 && (!chunked || largest >= 2);
}

int main(void) {
    PGconn *db = PQconnectdb("hostaddr=127.0.0.1 dbname=workbench user=postgres sslmode=disable");
    int ok = PQstatus(db) == CONNECTION_OK && check(db, 32) && check(db, 1);
    if (!ok) fprintf(stderr, "Row delivery check failed: %s\n", PQerrorMessage(db));
    PQfinish(db);
    return !ok;
}
