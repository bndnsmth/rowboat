//! Shared conservative read-query admission; actual native read-only sessions
//! remain the backstop against callable functions and engine-specific behavior.
use rowboat_admin::query::read_query_sql;
use rowboat_core::Engine;

#[test]
fn read_query_accepts_one_query_and_preserves_dialect_opaque_tokens() {
    for engine in [Engine::Postgres, Engine::MySql, Engine::Sqlite] {
        for sql in [
            "SELECT 1",
            "/* before */ SELECT '; DELETE FROM x' AS value; -- after",
            "WITH x AS (SELECT 1 AS id) SELECT id FROM x",
            "SELECT 'INSERT UPDATE CALL INTO FOR' AS words",
        ] {
            assert!(read_query_sql(engine, sql).is_ok(), "{engine:?}: {sql}");
        }
    }
    assert!(read_query_sql(Engine::Sqlite, "SELECT [select], `odd;name` FROM [table]").is_ok());
    assert!(read_query_sql(Engine::Postgres, "SELECT $$; DELETE FROM x$$").is_ok());
}

#[test]
fn read_query_rejects_controls_hidden_batches_output_and_mode_dependent_boundaries() {
    for engine in [Engine::Postgres, Engine::MySql, Engine::Sqlite] {
        for sql in [
            "",
            "SELECT 1; SELECT 2",
            "SELECT 1;;",
            "SELECT 1; COMMIT",
            "BEGIN",
            "ROLLBACK",
            "CALL f()",
            "EXPLAIN ANALYZE SELECT 1",
            "SELECT 1 INTO output",
            "SELECT * FROM x FOR UPDATE",
            "WITH x AS (DELETE FROM y RETURNING *) SELECT * FROM x",
            "WITH x AS (SELECT 1) UPDATE y SET x=1",
        ] {
            assert!(read_query_sql(engine, sql).is_err(), "{engine:?}: {sql}");
        }
    }
    assert!(read_query_sql(Engine::MySql, "SELECT 1 /*! INTO OUTFILE '/tmp/no' */").is_err());
    assert!(read_query_sql(Engine::MySql, "SELECT 1 -- comment\r; DELETE FROM x").is_err());
    assert!(read_query_sql(Engine::MySql, r"SELECT 'a\'; SELECT 2; -- '").is_err());
    assert!(read_query_sql(Engine::Postgres, r"SELECT 'a\'; SELECT 2; -- '").is_err());
}
