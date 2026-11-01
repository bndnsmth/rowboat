//! Typed shared database/provider operations only; no catalog SQL in the MCP layer.
use super::tools::{Page, Plan};
use crate::response::Response;
use anyhow::{Result, ensure};
use rowboat_admin::objects::ObjectKind;
use rowboat_admin::{object_editor, query::read_query_sql};
use rowboat_core::{Database, QueryCancellation, QueryEvent, QueryStreamOptions};
use serde::Serialize;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub(super) fn page<T: Serialize>(items: Vec<T>, page: Page) -> Result<Value> {
    let total = items.len();
    ensure!(
        total <= 10_000,
        "MCP discovery exceeds 10000 visible items; narrow the scope or use a bounded catalog query"
    );
    let end = page.offset.saturating_add(page.limit).min(total);
    let next = (end < total).then_some(end);
    let items = items
        .into_iter()
        .skip(page.offset)
        .take(page.limit)
        .collect::<Vec<_>>();
    Ok(
        json!({"ok":true,"items":items,"offset":page.offset,"next_offset":next,"total_visible":total,"truncated":next.is_some(),"snapshot":"live; pages are not transactionally stable across tool calls"}),
    )
}

pub(super) async fn execute(db: &Database, plan: Plan) -> Result<Value> {
    Ok(match plan {
        Plan::Info => {
            let catalog = db.namespace_catalog(None).await?;
            let object_kinds = rowboat_admin::providers::supported_object_kinds(db.engine())
                .iter()
                .copied()
                .filter(|kind| *kind != ObjectKind::Role)
                .collect::<Vec<_>>();
            json!({"ok":true,"engine":db.engine(),"database":catalog.database,"current_schema":catalog.current_schema,"server_version":db.server_version().await?,"read_only":true,"object_kinds":object_kinds,"session_policy":"fresh read-only physical session per tool call"})
        }
        Plan::Schemas(paging) => {
            let mut namespaces = db.namespace_catalog(None).await?.namespaces;
            namespaces.sort();
            page(namespaces, paging)?
        }
        Plan::Tables {
            schema,
            page: paging,
        } => {
            let mut tables = db.namespace_catalog(schema.as_deref()).await?.tables;
            tables.sort_by(|a, b| {
                (&a.table.schema, &a.table.name).cmp(&(&b.table.schema, &b.table.name))
            });
            page(tables, paging)?
        }
        Plan::Structure(table) => {
            json!({"ok":true,"table":table,"structure":db.structure(&table).await?})
        }
        Plan::Relationships(table) => {
            json!({"ok":true,"table":table,"relationships":db.relationships(&table).await?})
        }
        Plan::Objects {
            schema,
            kind,
            page: paging,
        } => page(
            object_editor::list_objects(db, &schema, kind).await?,
            paging,
        )?,
        Plan::Definition(identity) => {
            let identity = object_editor::ObjectIdentity {
                engine: db.engine(),
                schema: identity.schema,
                kind: identity.kind,
                name: identity.name,
                signature: identity.signature,
                parent: identity.parent,
            };
            let snapshot = object_editor::inspect_object(db, &identity).await?;
            json!({"ok":true,"identity":snapshot.identity(),"definition":snapshot.definition(),"catalog":snapshot.catalog(),"warnings":snapshot.warnings()})
        }
        Plan::Query { sql, limit } => query(db, &read_query_sql(db.engine(), &sql)?, limit).await?,
        Plan::Explain(sql) => {
            let sql = read_query_sql(db.engine(), &sql)?;
            json!({"ok":true,"analyze":false,"plan":rowboat_admin::explain::execute(db, &sql).await?})
        }
    })
}

async fn query(db: &Database, sql: &str, limit: usize) -> Result<Value> {
    let started = Instant::now();
    let mut response = Response::with_budget(512 * 1024);
    let mut stream = db
        .query_stream(
            sql,
            QueryStreamOptions {
                cancellation: QueryCancellation::RetireSession,
                row_limit: Some(limit),
                byte_limit: Some(256 * 1024),
                batch_rows: 64,
                channel_capacity: 1,
                batch_bytes: 64 * 1024,
                max_cell_bytes: 64 * 1024,
                stall_timeout_ms: 2000,
            },
        )
        .await?;
    let mut failure = None;
    loop {
        let event = stream.recv().await;
        let Some(event) = event else {
            failure = Some((
                "query_error",
                "Query ended without a terminal completion".to_owned(),
            ));
            break;
        };
        if !response.observe(&event) {
            failure = Some((
                "response_limit",
                "Query retention exceeded 512 KiB; narrow the projection or row limit".to_owned(),
            ));
            break;
        }
        match event {
            QueryEvent::Complete { .. } => break,
            QueryEvent::Error { message, cancelled } => {
                failure = Some((
                    if cancelled {
                        "cancelled"
                    } else {
                        "query_error"
                    },
                    message,
                ));
                break;
            }
            _ => (),
        }
    }
    if failure.is_some() {
        stream.cancel();
    }
    let _ = tokio::time::timeout(Duration::from_secs(2), stream.close()).await;
    ensure!(response.results.len() <= 1, "Expected one query result");
    let mut value = response.envelope(started.elapsed().as_millis() as u64, None);
    if let Some((code, message)) = failure {
        value["ok"] = json!(false);
        value["status"] = json!("error");
        value["error"] = json!({"code":code,"message":message});
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_pages_never_claim_completeness_for_provider_limited_discovery() {
        assert!(
            page(
                vec![0; 10_001],
                Page {
                    offset: 0,
                    limit: 1
                }
            )
            .is_err()
        );
        let first = page(
            vec![0; 10_000],
            Page {
                offset: 0,
                limit: 1,
            },
        )
        .unwrap();
        assert_eq!(first["total_visible"], 10_000);
        assert_eq!(first["next_offset"], 1);
        let past_end = page(
            vec![0; 3],
            Page {
                offset: usize::MAX,
                limit: 500,
            },
        )
        .unwrap();
        assert_eq!(past_end["items"], json!([]));
        assert!(past_end["next_offset"].is_null());
        assert_eq!(past_end["truncated"], false);
    }
}
