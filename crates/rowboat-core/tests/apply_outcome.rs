//! Fault injection on the explicit disposable PostgreSQL fixture only.
use anyhow::{Result, ensure};
use rowboat_core::{ApplyState, Cell, ConnectionProfile, Database, Engine, RowChange, TableRef};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

#[tokio::test]
#[ignore = "Requires disposable PostgreSQL on 15435"]
async fn lost_commit_reply_is_never_reported_as_rollback() -> Result<()> {
    let mut profile = ConnectionProfile {
        engine: Engine::Postgres,
        host: "127.0.0.1".into(),
        port: 15435,
        username: "postgres".into(),
        database: "rowboat".into(),
        ssl_mode: "disable".into(),
        ..Default::default()
    };
    let observer = Database::connect(&profile, "rowboat-test").await?;
    let table = TableRef {
        schema: "public".into(),
        name: format!("lost_ack_{}", uuid::Uuid::new_v4().simple()),
    };
    let name = rowboat_core::sql::qualified_table(Engine::Postgres, &table);
    observer
        .query(&format!("CREATE TABLE {name}(id integer PRIMARY KEY)"), 0)
        .await?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    profile.port = listener.local_addr()?.port();
    let relay = tokio::spawn(async move {
        let (mut client, _) = listener.accept().await?;
        let mut pg = TcpStream::connect("127.0.0.1:15435").await?;
        client.set_nodelay(true)?;
        pg.set_nodelay(true)?;
        let (mut cr, mut cw) = client.split();
        let (mut sr, mut sw) = pg.split();
        // Forward all traffic except PostgreSQL's CommandComplete(COMMIT).
        // Read framed replies so fragmentation cannot turn the fault into a race.
        tokio::select! {
            _=tokio::io::copy(&mut cr,&mut sw)=>anyhow::bail!("Client disconnected before commit"),
            r=async{
                loop{
                    let kind=sr.read_u8().await?;
                    let len=sr.read_u32().await?;
                    ensure!((4..=1024*1024).contains(&len));
                    let mut body=vec![0;len as usize-4];
                    sr.read_exact(&mut body).await?;
                    if kind==b'C' && body==b"COMMIT\0"{return Ok::<(),anyhow::Error>(());}
                    cw.write_u8(kind).await?;
                    cw.write_u32(len).await?;
                    cw.write_all(&body).await?;
                }
            }=>r,
        }
    });
    let result = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let db = Database::connect(&profile, "rowboat-test").await?;
        let insert = RowChange::Insert {
            values: vec![("id".into(), Cell::Text("1".into()))],
        };
        let report = db
            .apply_changes_report(&table, std::slice::from_ref(&insert))
            .await;
        ensure!(
            report.state == ApplyState::Unknown && report.result.is_err(),
            "{report:?}"
        );
        relay.await??;
        ensure!(
            observer.query(&format!("SELECT id FROM {name}"), 2).await?[0]
                .rows
                .len()
                == 1
        );
        ensure!(db.apply_changes_report(&table, &[insert]).await.state == ApplyState::NotSubmitted);
        Ok::<(), anyhow::Error>(())
    })
    .await;
    observer.query(&format!("DROP TABLE {name}"), 0).await?;
    result?
}
