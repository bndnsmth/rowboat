//! Disposable local fixtures only. The network cases use the explicit test ports.
use anyhow::Result;
use rowboat_core::{
    BrowseRequest, Cell, ConnectionProfile, Database, Engine, Filter, FilterExpr, FilterOp,
    SqliteFileOptions, SqliteOpenMode, TableRef,
};
use rowboat_services::{ExportRequest, TransferControl, TransferFormat, export_matching};

async fn check(engine: Engine) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let pg = engine == Engine::Postgres;
    let db = Database::connect(
        &ConnectionProfile {
            engine,
            file: (engine == Engine::Sqlite).then(|| SqliteFileOptions {
                path: dir.path().join("matching.sqlite"),
                mode: SqliteOpenMode::CreateIfMissing,
            }),
            host: "127.0.0.1".into(),
            port: if pg { 15435 } else { 13309 },
            username: if pg { "postgres" } else { "rowboat" }.into(),
            database: "rowboat".into(),
            ssl_mode: "disable".into(),
            ..Default::default()
        },
        "rowboat-test",
    )
    .await?;
    let table = TableRef {
        schema: match engine {
            Engine::Sqlite => "main",
            Engine::Postgres => "public",
            Engine::MySql => "rowboat",
        }
        .into(),
        name: format!("rb_matching_{}", uuid::Uuid::new_v4().simple()),
    };
    let name = &table.name;
    db.query(
        &format!(
            "CREATE TABLE {name} (id INTEGER PRIMARY KEY, label TEXT, bucket INTEGER, seq INTEGER)"
        ),
        1,
    )
    .await?;
    db.query(&format!("INSERT INTO {name} VALUES (7,'a''b',1,1),(3,'a''b',1,1),(4,'a''b',1,2),(1,'a''b',2,3),(9,'skip',3,0),(6,NULL,4,1),(8,'a''b',0,0)"),1).await?;
    let request = BrowseRequest {
        filters: vec![Filter {
            column: "bucket".into(),
            op: FilterOp::NotEq,
            value: Cell::Text("0".into()),
        }],
        sort: Some(("bucket".into(), false)),
        then_by: vec![("seq".into(), true)],
        limit: 2,
        offset: 2,
    };
    let expr = FilterExpr::Or(vec![
        FilterExpr::Leaf(Filter {
            column: "label".into(),
            op: FilterOp::Eq,
            value: Cell::Text("a'b".into()),
        }),
        FilterExpr::Leaf(Filter {
            column: "label".into(),
            op: FilterOp::IsNull,
            value: Cell::Null,
        }),
    ]);
    let page = db.browse_filtered(&table, &request, Some(&expr)).await?;
    assert_eq!(
        page.rows.iter().map(|r| r[0].display()).collect::<Vec<_>>(),
        ["3", "7"]
    );
    let export = ExportRequest {
        destination: dir.path().join("all.csv"),
        sql: String::new(),
        table: Some(table.clone()),
        format: TransferFormat::Csv,
        options: Default::default(),
    };
    let summary = export_matching(
        &db,
        &export,
        &request,
        Some(&expr),
        &TransferControl::default(),
    )
    .await?;
    assert_eq!(summary.rows, 5);
    let contents = std::fs::read_to_string(export.destination)?;
    assert_eq!(
        contents.lines().collect::<Vec<_>>(),
        [
            "id,label,bucket,seq",
            "6,\\N,4,1",
            "1,a'b,2,3",
            "3,a'b,1,1",
            "7,a'b,1,1",
            "4,a'b,1,2"
        ]
    );
    assert!(!db.in_transaction().await?);
    db.query(&format!("DROP TABLE {name}"), 1).await?;
    Ok(())
}

#[tokio::test]
async fn matching_sqlite() -> Result<()> {
    check(Engine::Sqlite).await
}

#[tokio::test]
#[ignore = "disposable PostgreSQL on port 15435"]
async fn matching_postgres() -> Result<()> {
    check(Engine::Postgres).await
}

#[tokio::test]
#[ignore = "disposable MySQL on port 13309"]
async fn matching_mysql() -> Result<()> {
    check(Engine::MySql).await
}
