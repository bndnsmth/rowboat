use rowboat_core::{ConnectionProfile, Database, Engine, sql::quote_ident};
use rowboat_services::definition_references;

#[test]
fn names_stay_with_their_scope_and_quoted_alias() {
    let sql = r#"SELECT "p".id FROM "Business"."People" AS "p" JOIN public.pets q ON q.id="p".id"#;
    let references = definition_references(Engine::Postgres, sql, None).unwrap();
    assert_eq!(
        references.iter().map(|r| r.label()).collect::<Vec<_>>(),
        ["Business.People", "public.pets"]
    );
    assert!(references[0].matches_plan_relation("p"));
    for token in ["\"p\"", "People"] {
        let targets = definition_references(Engine::Postgres, sql, sql.find(token)).unwrap();
        assert_eq!(targets[0].label(), "Business.People");
    }
    let sql = "SELECT a.id FROM first a; SELECT a.id FROM second a";
    assert_eq!(
        definition_references(Engine::MySql, sql, sql.rfind("a.id")).unwrap()[0].label(),
        "second"
    );
}

#[test]
fn ambiguous_aliases_ctes_literals_and_oversized_drafts_do_not_target_tables() {
    for (sql, needle) in [
        ("SELECT t.id FROM a t, b t", "t.id"),
        ("WITH a AS (SELECT 1) SELECT * FROM a", "FROM a"),
        ("SELECT fake.id FROM (SELECT 1 AS id) fake", "fake.id"),
        ("SELECT 'items' FROM items", "tems'"),
        ("SELECT 1 /* items */ FROM items", "items */"),
    ] {
        let caret = if needle == "FROM a" {
            sql.len()
        } else {
            sql.find(needle).unwrap()
        };
        assert!(
            definition_references(Engine::Postgres, sql, Some(caret)).is_err(),
            "{sql}"
        );
    }
    let sql = format!("SELECT a.id FROM a /*{}*/", "λ".repeat(140_000));
    assert!(definition_references(Engine::Sqlite, &sql, Some(7)).is_err());
}

#[tokio::test]
async fn sqlite_shadowing_and_case_insensitive_qualification() -> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let db = Database::connect(
        &ConnectionProfile {
            engine: Engine::Sqlite,
            file: Some(rowboat_core::SqliteFileOptions {
                path: directory.path().join("definitions.sqlite"),
                mode: rowboat_core::SqliteOpenMode::CreateIfMissing,
            }),
            ..Default::default()
        },
        "",
    )
    .await?;
    db.query(
        "CREATE TABLE Items(base_id INTEGER); CREATE TEMP TABLE items(temp_id INTEGER)",
        0,
    )
    .await?;
    for (source, schema, column) in [
        ("ITEMS", "temp", "temp_id"),
        ("\"MAIN\".\"items\"", "main", "base_id"),
    ] {
        let sql = format!("SELECT t.{column} FROM {source} t");
        let refs = definition_references(Engine::Sqlite, &sql, Some(7))?;
        let (table, info) = refs[0].load(&db).await?;
        assert_eq!(table.schema, schema);
        assert_eq!(info.columns[0].name, column);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "Uses only the disposable PostgreSQL and MySQL Base fixtures"]
async fn live_definition_uses_session_namespace_then_honors_explicit_qualification()
-> anyhow::Result<()> {
    for (engine, port, username) in [
        (Engine::Postgres, 15435, "postgres"),
        (Engine::MySql, 13309, "root"),
    ] {
        let db = Database::connect(
            &ConnectionProfile {
                engine,
                host: "127.0.0.1".into(),
                port,
                username: username.into(),
                database: "rowboat".into(),
                ssl_mode: "disable".into(),
                ..Default::default()
            },
            "rowboat-test",
        )
        .await?;
        let id = uuid::Uuid::new_v4().simple().to_string();
        let first = format!("ux_a_{id}");
        let second = format!("ux_b_{id}");
        let a = quote_ident(engine, &first);
        let b = quote_ident(engine, &second);
        let table = quote_ident(engine, "Mixed name");
        let result = async {
            db.query(&format!("CREATE SCHEMA {a}; CREATE SCHEMA {b}"), 0).await?;
            db.query(&format!("CREATE TABLE {a}.{table} (first_id INTEGER PRIMARY KEY); CREATE TABLE {b}.{table} (second_id INTEGER PRIMARY KEY)"), 0).await?;
            let switch = if engine == Engine::Postgres {
                format!("SET search_path TO {b}, {a}")
            } else { format!("USE {b}") };
            db.query(&switch, 0).await?;
            for (source, namespace, key) in [
                (table.clone(), &second, "second_id"),
                (format!("{a}.{table}"), &first, "first_id"),
            ] {
                // The bogus function makes executing the editor text an error.
                let sql = format!("SELECT nonexistent_function(t.{key}) FROM {source} AS t");
                let refs = definition_references(engine, &sql, sql.find("t."))?;
                let (target, meta) = refs[0].load(&db).await?;
                anyhow::ensure!(&target.schema == namespace && target.name == "Mixed name");
                anyhow::ensure!(meta.columns.len() == 1 && meta.columns[0].name == key);
            }
            Ok::<_, anyhow::Error>(())
        }.await;
        for name in [a, b] {
            db.query(
                &format!(
                    "DROP SCHEMA IF EXISTS {name}{}",
                    if engine == Engine::Postgres {
                        " CASCADE"
                    } else {
                        ""
                    }
                ),
                0,
            )
            .await?;
        }
        result?;
    }
    Ok(())
}
