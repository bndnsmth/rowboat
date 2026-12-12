//! Disposable fixtures. No user profiles, keyring or external URLs.
use super::*;
use crate::{
    app::{Event, Workbench},
    connection_ui::Remedy,
    namespace_ui::Discovery,
};
use gpui_kit::Focusable;
use rowboat_core::Database;
use std::time::Instant;

fn file_profile(path: &std::path::Path) -> ConnectionProfile {
    ConnectionProfile {
        name: "Recovery probe".into(),
        engine: Engine::Sqlite,
        file: Some(SqliteFileOptions {
            path: path.to_owned(),
            mode: SqliteOpenMode::CreateIfMissing,
        }),
        ..Default::default()
    }
}

fn configure(
    cx: &mut TestAppContext,
    w: AnyWindowHandle,
    s: &Entity<Workbench>,
    p: ConnectionProfile,
) {
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.owner = Some(p.id.clone());
            s.tabs[0].connection_id = s.owner.clone();
            s.tabs[0].editor.update(cx, |e, cx| {
                e.set_value("DELETE FROM must_stay_idle", w, cx);
                e.set_selected_range(7..7, cx);
                e.focus(w, cx);
            });
            s.edit_state(|state| state.connections.push(p));
        });
        w.draw(cx).clear(cx);
    })
    .unwrap();
}

fn wait_discovery(cx: &mut TestAppContext, w: AnyWindowHandle, s: &Entity<Workbench>) {
    for _ in 0..2000 {
        if cx
            .update_window(w, |_, w, cx| {
                s.update(cx, |s, cx| {
                    s.poll(w, cx);
                    matches!(s.namespace.discovery, Discovery::Ready | Discovery::Failed)
                })
            })
            .unwrap()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("Explorer never settled");
}

#[gpui_kit::test]
fn startup_locate_preserves_policy_caret_and_saved_profile(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let old = dir.path().join("missing.sqlite");
    let new = dir.path().join("moved.sqlite");
    let db = runtime
        .handle()
        .block_on(Database::connect(&file_profile(&new), ""))
        .unwrap();
    runtime.handle().block_on(db.query("CREATE TABLE must_stay_idle(id INTEGER PRIMARY KEY); INSERT INTO must_stay_idle VALUES(8)", 0)).unwrap();
    let (w, s) = crate::workbench_tests::workspace(cx, 741, runtime.handle());
    configure(
        cx,
        w,
        &s,
        ConnectionProfile {
            read_only: true,
            ..file_profile(&old)
        },
    );
    click(cx, w, "connect-workspace");
    settle(cx, w, &s);
    cx.read(|cx| assert_eq!(s.read(cx).recovery_action(), Some(Remedy::Locate)));
    assert!(!old.exists());
    click(cx, w, "fix-connection");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![new.clone()]));
    cx.run_until_parked();
    cx.read(|cx| {
        let s = s.read(cx);
        let form = s.form.as_ref().unwrap();
        assert!(s.connection_flow.reconnecting && form.read_only);
        assert_eq!(form.file_mode, SqliteOpenMode::OpenExisting);
        assert_eq!(
            form.fields["file_path"].read(cx).value().as_ref(),
            new.to_str().unwrap()
        );
        assert!(s.database.is_none());
    });
    click(cx, w, "connect");
    settle(cx, w, &s);
    wait_discovery(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        let s = s.read(cx);
        assert!(s.database.is_some() && s.error.is_none(), "{:?}", s.error);
        assert!(s.profile.as_ref().unwrap().read_only);
        assert_eq!(s.state.connections[0].file.as_ref().unwrap().path, old);
        assert_eq!(s.catalog[0].table.name, "must_stay_idle");
        let e = s.tabs[0].editor.read(cx);
        assert_eq!(e.value().as_ref(), "DELETE FROM must_stay_idle");
        assert_eq!(e.cursor(), 7);
        assert!(e.focus_handle(cx).is_focused(w));
        assert_eq!(s.query_run_invocations, 0);
    })
    .unwrap();
    assert_eq!(
        runtime
            .handle()
            .block_on(db.query("SELECT id FROM must_stay_idle", 1))
            .unwrap()[0]
            .rows[0][0]
            .display(),
        "8"
    );
    assert!(!old.exists());
}

#[gpui_kit::test]
fn startup_unavailable_keyring_never_overwrites_manual_password(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let (w, s) = crate::workbench_tests::workspace(cx, 742, runtime.handle());
    let profile = ConnectionProfile::default();
    configure(cx, w, &s, profile.clone());
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.profile = Some(profile);
            s.tx.send(Event::Connected(Err(
                rowboat_services::ConnectionIssue::Keyring,
            )))
            .unwrap();
            s.poll(w, cx);
            assert_eq!(s.recovery_action(), Some(Remedy::Password));
        })
    })
    .unwrap();
    click(cx, w, "fix-connection");
    cx.simulate_input(w, "temporary-only");
    cx.read(|cx| {
        let s = s.read(cx);
        let f = s.form.as_ref().unwrap();
        assert!(
            s.connection_flow.reconnecting && !f.keyring_loading && f.credential_request.is_none()
        );
        assert_eq!(f.password_value(cx), "temporary-only");
        assert!(
            !serde_json::to_string(&s.state)
                .unwrap()
                .contains("temporary-only")
        );
        assert_eq!(s.query_run_invocations, 0);
    });
}

#[gpui_kit::test]
fn startup_retry_respects_moved_focus_and_old_explorer_cannot_replace_new_session(
    cx: &mut TestAppContext,
) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let p = file_profile(&dir.path().join("retry.sqlite"));
    let db = runtime
        .handle()
        .block_on(Database::connect(&p, ""))
        .unwrap();
    let old = runtime
        .handle()
        .block_on(db.namespace_catalog(None))
        .unwrap();
    runtime
        .handle()
        .block_on(db.query("CREATE TABLE fresh(x INTEGER)", 0))
        .unwrap();
    let (w, s) = crate::workbench_tests::workspace(cx, 743, runtime.handle());
    configure(cx, w, &s, p.clone());
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.profile = Some(p.clone());
            s.tx.send(Event::Connected(Err(
                rowboat_services::ConnectionIssue::Refused,
            )))
            .unwrap();
            s.poll(w, cx);
            assert_eq!(s.recovery_action(), Some(Remedy::Retry));
            s.recover_connection(w, cx);
            s.explorer_filter.update(cx, |i, cx| i.focus(w, cx));
        })
    })
    .unwrap();
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert!(s.explorer_filter.read(cx).focus_handle(cx).is_focused(w));
            assert!(s.database.is_some() && s.namespace.known && !s.busy);
            let old_route = s.tx.clone();
            let request = s.namespace.request;
            s.connect_profile(p, String::new(), cx);
            old_route
                .send(Event::DatabaseContext(Box::new(
                    crate::namespace_ui::DatabaseEvent::Discovered {
                        request,
                        result: Some(old),
                    },
                )))
                .unwrap();
            s.poll(w, cx);
            assert!(s.catalog.is_empty() || s.catalog[0].table.name == "fresh");
        })
    })
    .unwrap();
    settle(cx, w, &s);
    wait_discovery(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.catalog.len(), 1);
        assert_eq!(s.catalog[0].table.name, "fresh");
        assert_eq!(s.query_run_invocations, 0);
        assert_eq!(s.tabs[0].editor.read(cx).cursor(), 7);
    });
}

async fn seed(db: &Database, tables: usize) {
    db.query("BEGIN", 0).await.unwrap();
    for start in (0..tables).step_by(100) {
        let sql = (start..tables.min(start + 100))
            .map(|i| format!("CREATE TABLE item_{i}(id INTEGER PRIMARY KEY);"))
            .collect::<String>();
        db.query(&sql, 0).await.unwrap();
    }
    db.query("COMMIT", 0).await.unwrap();
}

#[gpui_kit::test]
fn startup_catalog_overflow_keeps_sql_usable_and_retry_is_independent(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let path = dir.path().join("overflow.sqlite");
    let db = runtime
        .handle()
        .block_on(Database::connect(&file_profile(&path), ""))
        .unwrap();
    runtime.handle().block_on(seed(&db, 10001));
    let (w, s) = crate::workbench_tests::workspace(cx, 744, runtime.handle());
    connect(cx, w, &s, &path);
    wait_discovery(cx, w, &s);
    let generation = cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.namespace.discovery == Discovery::Failed && s.namespace.known);
        s.session_generation
    });
    run(cx, w, &s, "SELECT 734");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["734"]);
        assert!(s.error.is_none() && s.transaction_known && s.namespace.known);
        assert!(s.namespace.discovery == Discovery::Failed);
    });
    runtime
        .handle()
        .block_on(db.query("DROP TABLE item_0", 0))
        .unwrap();
    click(cx, w, "retry-explorer");
    wait_discovery(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.catalog.len(), 10000);
        assert_eq!(s.session_generation, generation);
        assert_eq!(first_column(s), ["734"]);
        assert_eq!(s.query_run_invocations, 1);
    });
}

#[gpui_kit::test]
fn startup_context_mismatch_blocks_dispatch_and_retry_does_not_replay(cx: &mut TestAppContext) {
    use crate::namespace_ui::DatabaseEvent;
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 748, runtime.handle());
    connect(cx, w, &s, &dir.path().join("context.sqlite"));
    wait_discovery(cx, w, &s);
    run(cx, w, &s, "SELECT 42");
    let wrong = runtime.handle().block_on(async {
        Database::connect(&file_profile(&dir.path().join("other.sqlite")), "")
            .await
            .unwrap()
            .namespace_catalog(None)
            .await
            .unwrap()
    });
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.discover_explorer(cx);
            s.receive_database_context(
                DatabaseEvent::Discovered {
                    request: s.namespace.request,
                    result: Some(wrong),
                },
                cx,
            );
            assert!(!s.sql_session_ready());
            s.run_query(cx);
            assert!(!s.busy && s.error.as_ref().unwrap().contains("not submitted"));
            assert_eq!(s.state.history.len(), 1);
        })
    });
    click(cx, w, "retry-explorer");
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert!(s.sql_session_ready() && s.error.is_none());
            assert_eq!(first_column(s), ["42"]);
            assert_eq!(s.state.history.len(), 1);
            // A background request that lost the lease to SQL must not turn a
            // healthy catalog into a failure or suppress the post-DDL refresh.
            s.discover_explorer(cx);
            let request = s.namespace.request;
            s.tabs[0].editor.update(cx, |e, cx| {
                e.set_value("CREATE TABLE fresh(id INTEGER)", w, cx)
            });
            s.run_query(cx);
            s.receive_database_context(
                DatabaseEvent::Discovered {
                    request,
                    result: None,
                },
                cx,
            );
            assert!(s.busy);
        })
    })
    .unwrap();
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.namespace.discovery == Discovery::Ready);
        assert_eq!(s.catalog[0].table.name, "fresh");
        assert_eq!(s.state.history.len(), 2);
    });
}

#[gpui_kit::test]
fn execution_detaching_selected_schema_returns_explorer_to_main(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 749, runtime.handle());
    connect(cx, w, &s, &dir.path().join("detach.sqlite"));
    wait_discovery(cx, w, &s);
    run(
        cx,
        w,
        &s,
        "CREATE TABLE main.kept(id INT); ATTACH ':memory:' AS aux; CREATE TABLE aux.gone(id INT)",
    );
    cx.update(|cx| s.update(cx, |s, cx| s.load_namespace(Some("aux".into()), false, cx)));
    settle(cx, w, &s);
    cx.read(|cx| assert_eq!(s.read(cx).namespace_scope(), Some("aux")));
    run(cx, w, &s, "DETACH aux");
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.sql_session_ready() && s.error.is_none(), "{:?}", s.error);
        assert_eq!(s.namespace_scope(), Some("main"));
        assert!(s.namespace_switch_allowed());
        assert_eq!(s.catalog.len(), 1);
        assert_eq!(s.catalog[0].table.name, "kept");
        assert_eq!(s.state.history.len(), 2);
    });
}

fn network_workspace(
    cx: &mut TestAppContext,
    runtime: tokio::runtime::Handle,
    engine: Engine,
    id: u64,
) -> (AnyWindowHandle, Entity<Workbench>, Database, String) {
    let (db, profile, schema) = runtime
        .block_on(crate::pass5_tests::fixture_prefix(engine, "execution"))
        .unwrap();
    let (w, s) = crate::workbench_tests::workspace(cx, id, runtime);
    configure(cx, w, &s, profile.clone());
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.connect_profile(profile, "rowboat-test".to_owned(), cx)
        })
    });
    settle(cx, w, &s);
    wait_discovery(cx, w, &s);
    cx.read(|cx| assert!(s.read(cx).sql_session_ready()));
    (w, s, db, schema)
}

#[gpui_kit::test]
#[ignore = "Explicit disposable PostgreSQL15435 only"]
fn execution_dropping_explorer_schema_keeps_sql_context(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let (w, s, peer, schema) = network_workspace(cx, runtime.handle(), Engine::Postgres, 750);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.load_namespace(Some(schema.clone()), false, cx)
        })
    });
    settle(cx, w, &s);
    cx.read(|cx| assert_eq!(s.read(cx).namespace_scope(), Some(schema.as_str())));
    let name = rowboat_core::sql::quote_ident(Engine::Postgres, &schema);
    run(cx, w, &s, &format!("DROP SCHEMA {name}"));
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.sql_session_ready() && s.error.is_none(), "{:?}", s.error);
        assert_eq!(s.namespace_scope(), Some("public"));
        assert!(s.namespace_switch_allowed());
        assert_eq!(s.state.history.len(), 1);
    });
    run(cx, w, &s, "SELECT current_schema()");
    cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["public"]));

    // A concurrent drop after loading the catalog must fail the explicit
    // selection. Only the subsequent Verify context may fall back.
    run(cx, w, &s, &format!("CREATE SCHEMA {name}"));
    let pick = |cx: &mut TestAppContext| {
        cx.update_window(w, |_, w, cx| {
            s.update(cx, |s, cx| {
                s.show_namespaces(w, cx);
                s.choose_namespace(schema.clone(), false, w, cx);
            })
        })
        .unwrap();
        settle(cx, w, &s);
    };
    pick(cx);
    cx.read(|cx| assert_eq!(s.read(cx).namespace_scope(), Some(schema.as_str())));
    runtime
        .handle()
        .block_on(peer.query(&format!("DROP SCHEMA {name}"), 0))
        .unwrap();
    pick(cx);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(!s.sql_session_ready() && s.error.is_some());
    });
    click(cx, w, "retry-explorer");
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.sql_session_ready() && s.namespace_switch_allowed() && s.error.is_none());
        assert_eq!(s.namespace_scope(), Some("public"));
        assert_eq!(s.state.history.len(), 3);
    });
}

#[gpui_kit::test]
fn execution_toolbar_rollback_removes_uncommitted_sqlite_tables(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 751, runtime.handle());
    connect(cx, w, &s, &dir.path().join("rollback.sqlite"));
    wait_discovery(cx, w, &s);
    run(
        cx,
        w,
        &s,
        "PRAGMA foreign_keys=ON; BEGIN; CREATE TABLE parent(id INTEGER PRIMARY KEY);
        CREATE TABLE transient(id INT REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED);
        INSERT INTO transient VALUES(1)",
    );
    cx.update(|cx| s.update(cx, |s, cx| s.transaction("COMMIT", cx)));
    settle(cx, w, &s);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            // Unlike PostgreSQL, SQLite keeps the failed transaction open.
            assert!(
                s.error.as_ref().is_some_and(|e| e.contains("FOREIGN KEY")),
                "{:?}",
                s.error
            );
            assert!(s.transaction && s.catalog.iter().any(|t| t.table.name == "transient"));
            s.transaction("ROLLBACK", cx);
        })
    });
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.sql_session_ready() && !s.transaction);
        assert!(s.catalog.is_empty());
        assert_eq!(s.state.history.len(), 1);
    });
}

#[gpui_kit::test]
#[ignore = "Explicit disposable PostgreSQL15435 only"]
fn execution_toolbar_end_verifies_postgres_local_search_path(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let (w, s, admin, schema) = network_workspace(cx, runtime.handle(), Engine::Postgres, 752);
    let quoted = rowboat_core::sql::quote_ident(Engine::Postgres, &schema);
    for command in ["COMMIT", "ROLLBACK"] {
        run(
            cx,
            w,
            &s,
            &format!("BEGIN; SET LOCAL search_path TO {quoted}"),
        );
        cx.update(|cx| {
            s.update(cx, |s, cx| {
                assert!(s.transaction);
                assert_eq!(
                    s.namespace
                        .snapshot
                        .as_ref()
                        .unwrap()
                        .current_schema
                        .as_ref(),
                    Some(&schema)
                );
                s.transaction(command, cx);
            })
        });
        settle(cx, w, &s);
        cx.read(|cx| {
            let s = s.read(cx);
            assert!(s.sql_session_ready() && !s.transaction);
            assert_eq!(
                s.namespace
                    .snapshot
                    .as_ref()
                    .unwrap()
                    .current_schema
                    .as_deref(),
                Some("public"),
                "{command}"
            );
        });
    }
    // A deferred violation is reported at COMMIT, after the server has
    // discarded both the transaction-local path and the uncommitted row.
    runtime
        .handle()
        .block_on(admin.query(
            &format!(
                "CREATE TABLE {quoted}.duplicate(id INT UNIQUE DEFERRABLE INITIALLY DEFERRED);
                 INSERT INTO {quoted}.duplicate VALUES (1)"
            ),
            0,
        ))
        .unwrap();
    run(
        cx,
        w,
        &s,
        &format!("BEGIN; SET LOCAL search_path TO {quoted}; INSERT INTO duplicate VALUES (1)"),
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.open_table(crate::pass5_tests::table(&schema, "duplicate"), cx)
        })
    });
    settle(cx, w, &s);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.transaction && s.error.is_none());
            assert_eq!(s.table_result.rows.len(), 2);
            s.transaction("COMMIT", cx);
        })
    });
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.sql_session_ready() && !s.transaction);
        assert!(
            s.error.as_ref().unwrap().contains("duplicate key"),
            "{:?}",
            s.error
        );
        assert_eq!(
            s.namespace
                .snapshot
                .as_ref()
                .unwrap()
                .current_schema
                .as_deref(),
            Some("public")
        );
        assert_eq!(
            s.table_result.rows.len(),
            1,
            "Rolled-back row still visible"
        );
    });
    // If even the table was rolled back, a failed refresh must not
    // replace the original constraint error or expose the previous page.
    run(
        cx,
        w,
        &s,
        &format!(
            "BEGIN; CREATE TABLE {quoted}.transient AS SELECT 1 AS n;
         INSERT INTO {quoted}.duplicate VALUES (1)"
        ),
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.open_table(crate::pass5_tests::table(&schema, "transient"), cx)
        })
    });
    settle(cx, w, &s);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert_eq!(s.table_result.rows.len(), 1);
            s.transaction("COMMIT", cx);
        })
    });
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.sql_session_ready() && !s.transaction);
        assert!(
            s.error.as_ref().unwrap().contains("duplicate key"),
            "{:?}",
            s.error
        );
        assert!(s.table_result.rows.is_empty());
        assert_eq!(s.state.history.len(), 4);
    });
    runtime
        .handle()
        .block_on(crate::pass5_tests::cleanup(&admin, &schema))
        .unwrap();
}

#[gpui_kit::test]
#[ignore = "Explicit disposable MySQL13309 only"]
fn execution_toolbar_end_closes_only_the_requested_mysql_transaction(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let (w, s, admin, schema) = network_workspace(cx, runtime.handle(), Engine::MySql, 753);
    let table = format!(
        "{}.items",
        rowboat_core::sql::quote_ident(Engine::MySql, &schema)
    );
    run(
        cx,
        w,
        &s,
        &format!("CREATE TABLE {table}(id INT PRIMARY KEY); SELECT CONNECTION_ID()"),
    );
    let id = cx.read(|cx| s.read(cx).tabs[0].results[1].rows[0][0].display());
    for mode in ["CHAIN", "RELEASE"] {
        for command in ["ROLLBACK", "COMMIT"] {
            run(
                cx,
                w,
                &s,
                &format!(
                    "SET SESSION completion_type='{mode}'; START TRANSACTION; INSERT INTO {table} VALUES(1)"
                ),
            );
            cx.update(|cx| {
                s.update(cx, |s, cx| {
                    assert!(s.transaction && s.error.is_none(), "{:?}", s.error);
                    s.transaction(command, cx);
                })
            });
            settle(cx, w, &s);
            cx.read(|cx| {
                let s = s.read(cx);
                assert!(
                    s.sql_session_ready() && !s.transaction && s.error.is_none(),
                    "{mode} {command}: {} {:?}",
                    s.status,
                    s.error
                );
            });
            run(
                cx,
                w,
                &s,
                "SELECT CONNECTION_ID(), @@session.completion_type",
            );
            cx.read(|cx| {
                let s = s.read(cx);
                let row = &s.current_result().unwrap().rows[0];
                assert_eq!(row[0].display(), id);
                assert_eq!(row[1].display(), mode);
            });
            let changed = runtime
                .handle()
                .block_on(admin.query(&format!("DELETE FROM {table}"), 0))
                .unwrap();
            assert_eq!(changed[0].rows_affected, u64::from(command == "COMMIT"));
        }
    }
    runtime
        .handle()
        .block_on(crate::pass5_tests::cleanup(&admin, &schema))
        .unwrap();
}

#[gpui_kit::test]
#[ignore = "Explicit disposable PostgreSQL15435 and MySQL13309 only"]
fn execution_lock_deadlines_do_not_replay_blocked_writes(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    for engine in [Engine::Postgres, Engine::MySql] {
        let (w, s, blocker, schema) = network_workspace(cx, runtime.handle(), engine, 754);
        let table = format!("{}.items", rowboat_core::sql::quote_ident(engine, &schema));
        runtime.handle().block_on(async {
            blocker.query(&format!("CREATE TABLE {table}(id INT PRIMARY KEY, n INT); INSERT INTO {table} VALUES (1,0)"), 0).await.unwrap();
            blocker.begin().await.unwrap();
            blocker.query(&format!("UPDATE {table} SET n=1 WHERE id=1"), 0).await.unwrap();
        });
        run(
            cx,
            w,
            &s,
            if engine == Engine::Postgres {
                "SET lock_timeout='100ms'"
            } else {
                "SET SESSION innodb_lock_wait_timeout=1"
            },
        );
        run(cx, w, &s, &format!("UPDATE {table} SET n=2 WHERE id=1"));
        runtime.handle().block_on(blocker.rollback()).unwrap();
        cx.read(|cx| {
            let s = s.read(cx);
            assert_eq!(
                s.tabs[0].query_progress.as_ref().unwrap().failure_title(),
                "Query timed out",
                "{engine:?} {:?}",
                s.error
            );
            assert!(s.sql_session_ready() && !s.transaction);
        });
        run(cx, w, &s, &format!("SELECT n FROM {table}"));
        cx.read(|cx| {
            let s = s.read(cx);
            assert_eq!(first_column(s), ["0"]);
            assert_eq!(s.state.history.len(), 3);
        });
        runtime
            .handle()
            .block_on(crate::pass5_tests::cleanup(&blocker, &schema))
            .unwrap();
        cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
    }
}

#[gpui_kit::test]
fn execution_destinations_keep_completed_prefix_empty_and_partial_results(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 745, runtime.handle());
    cx.simulate_window_resize(w, gpui_kit::size(gpui_kit::px(960.), gpui_kit::px(640.)));
    connect(cx, w, &s, &dir.path().join("results.sqlite"));
    cx.update(|cx| {
        s.update(cx, |s, _| {
            s.edit_state(|st| st.preferences.query_row_limit = 2)
        })
    });
    run(
        cx,
        w,
        &s,
        "CREATE TABLE items(id INTEGER); INSERT INTO items VALUES (1),(2),(3); SELECT id FROM items WHERE 0; SELECT id FROM items ORDER BY id; SELECT * FROM missing",
    );
    cx.read(|cx| {
        let s = s.read(cx);
        let tab = &s.tabs[0];
        let p = tab.query_progress.as_ref().unwrap();
        assert_eq!(p.failure_summary(), "Query failed · 4 complete results");
        assert!(
            p.result_label(1, &tab.results[1], false)
                .contains("3 affected")
        );
        assert!(p.result_label(2, &tab.results[2], false).contains("0 rows"));
        assert!(
            p.result_label(3, &tab.results[3], false)
                .contains("2 retained · partial")
        );
        assert!(p.timing.as_ref().unwrap().first_row_ms.is_some());
    });
    click(cx, w, "select-result");
    cx.simulate_keystrokes(w, "home down down enter");
    cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    cx.read(|cx| assert_eq!(s.read(cx).tabs[0].result_index, 2));
    let mut visual = VisualTestContext::from_window(w, cx);
    assert!(visual.debug_bounds("empty-query-rows").is_some());
    assert!(visual.debug_bounds("query-feedback").is_some());
    click(cx, w, "select-result");
    cx.simulate_keystrokes(w, "end enter");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["1", "2"]);
        assert_eq!(s.query_run_invocations, 1);
    });
    run(cx, w, &s, "UPDATE items SET id=id; SELECT 42");
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(
            s.status.contains("2 results · 1 retained · 3 affected"),
            "{}",
            s.status
        );
        assert!(s.error.is_none());
    });
}

#[gpui_kit::test]
fn execution_selection_survives_cleanup_and_verification_and_status_follows_tab(
    cx: &mut TestAppContext,
) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 747, runtime.handle());
    connect(cx, w, &s, &dir.path().join("selection.sqlite"));
    wait_discovery(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            // Three frames per SELECT. One GUI poll takes at most eight frames,
            // so the second result is available before the script finishes.
            s.tabs[0].editor.update(cx, |e, cx| {
                e.set_value(
                    "SELECT 10; SELECT 20; SELECT 30; SELECT 40; CREATE TABLE empty(id INTEGER)",
                    w,
                    cx,
                )
            });
            s.run_query_scope(rowboat_core::execution::RunScope::All, false, cx);
            let start = Instant::now();
            while s.tabs[0].results.len() < 2 {
                s.poll(w, cx);
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(s.query_stream.is_some());
            s.select_result(1, cx);
            while s.query_stream.is_some() {
                s.poll(w, cx);
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(s.query_wait_label(), Some("Verifying session…"));
            s.cancel(cx);
            assert!(s.busy && !s.sql_session_ready());
            assert_eq!(s.query_wait_label(), Some("Verifying session…"));
        })
    })
    .unwrap();
    settle(cx, w, &s);
    let tab = cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.sql_session_ready());
            assert_eq!(first_column(s), ["20"]);
            s.open_table(
                TableRef {
                    schema: "main".into(),
                    name: "empty".into(),
                },
                cx,
            );
            s.tabs[0].id
        })
    });
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert!(s.status.contains("main.empty"));
            s.open_sql_document(tab, w, cx);
            assert!(s.visible_status().contains("5 results"));
            s.new_query(None, w, cx);
            assert_eq!(s.visible_status(), "Ready");
            assert_eq!(s.query_run_invocations, 1);
        })
    })
    .unwrap();
}

#[gpui_kit::test]
#[ignore = "Explicit disposable PostgreSQL15435 and MySQL13309 only"]
fn startup_network_password_recovery_and_execution_timeout(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    for engine in [Engine::Postgres, Engine::MySql] {
        let (db, p, schema) = runtime
            .handle()
            .block_on(crate::pass5_tests::fixture_prefix(engine, "startup"))
            .unwrap();
        let (w, s) = crate::workbench_tests::workspace(cx, 746, runtime.handle());
        configure(cx, w, &s, p.clone());
        cx.update(|cx| {
            s.update(cx, |s, cx| {
                s.connect_profile(p, "invalid-fixture-credential".to_owned(), cx)
            })
        });
        settle(cx, w, &s);
        cx.read(|cx| {
            let s = s.read(cx);
            assert_eq!(s.recovery_action(), Some(Remedy::Password), "{:?}", s.error);
            assert!(
                !s.error
                    .as_ref()
                    .unwrap()
                    .contains("invalid-fixture-credential")
            );
        });
        click(cx, w, "fix-connection");
        cx.simulate_input(w, "rowboat-test");
        click(cx, w, "connect");
        settle(cx, w, &s);
        wait_discovery(cx, w, &s);
        cx.read(|cx| {
            let s = s.read(cx);
            assert!(
                s.database.is_some() && s.namespace.known && s.error.is_none(),
                "{:?}",
                s.error
            );
            assert_eq!(s.query_run_invocations, 0);
            assert_eq!(s.tabs[0].editor.read(cx).cursor(), 7);
            assert!(
                !serde_json::to_string(&s.state)
                    .unwrap()
                    .contains("rowboat-test")
            );
        });
        if engine == Engine::Postgres {
            run(cx, w, &s, "SET statement_timeout='100ms'");
            run(cx, w, &s, "SELECT pg_sleep(2)");
        } else {
            // A standalone SLEEP may succeed with 1 on interruption. A second
            // row forces MySQL to deliver the statement deadline as error 3024.
            run(
                cx,
                w,
                &s,
                "SELECT /*+ MAX_EXECUTION_TIME(100) */ SLEEP(1) FROM (SELECT 1 UNION ALL SELECT 2) AS two_rows",
            );
        }
        cx.read(|cx| {
            let s = s.read(cx);
            let tab = &s.tabs[0];
            assert_eq!(
                tab.query_progress.as_ref().unwrap().failure_title(),
                "Query timed out",
                "{engine:?} {:?} {}",
                tab.error,
                s.status
            );
            assert!(tab.error.is_some());
            assert!(s.transaction_known && s.namespace.known);
        });
        run(cx, w, &s, "SELECT 42");
        cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["42"]));
        if engine == Engine::Postgres {
            run(cx, w, &s, "BEGIN; SELECT 1/0");
            cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            assert!(
                VisualTestContext::from_window(w, cx)
                    .debug_bounds("query-session-unverified")
                    .is_some()
            );
            cx.update(|cx| {
                s.update(cx, |s, cx| {
                    assert!(s.transaction && s.transaction_known);
                    assert!(s.tabs[0].query_progress.as_ref().unwrap().unverified);
                    assert!(
                        s.tabs[0]
                            .error
                            .as_ref()
                            .unwrap()
                            .contains("division by zero")
                    );
                    assert!(
                        !s.sql_session_ready()
                            && !s.menu_enabled(crate::chrome_ui::Command::RunAll, cx)
                    );
                    let history = s.state.history.len();
                    s.run_query(cx);
                    assert!(!s.busy && history == s.state.history.len());
                    s.transaction("ROLLBACK", cx);
                })
            });
            settle(cx, w, &s);
            cx.read(|cx| assert!(s.read(cx).sql_session_ready()));
            cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
                .unwrap();
            assert!(
                VisualTestContext::from_window(w, cx)
                    .debug_bounds("query-session-unverified")
                    .is_none()
            );
        }
        cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
        runtime
            .handle()
            .block_on(crate::pass5_tests::cleanup(&db, &schema))
            .unwrap();
    }
}

#[gpui_kit::test]
#[ignore = "local SQLite startup timing probe"]
fn startup_catalog_probe(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    for tables in [5, 5000] {
        let path = dir.path().join(format!("startup-{tables}.sqlite"));
        let profile = file_profile(&path);
        let (handshake, catalog) = rt.handle().block_on(async {
            let db = Database::connect(&profile, "").await.unwrap();
            seed(&db, tables).await;
            drop(db);
            let start = Instant::now();
            let db = Database::connect(&profile, "").await.unwrap();
            let handshake = start.elapsed();
            let start = Instant::now();
            assert_eq!(
                db.namespace_catalog(None).await.unwrap().tables.len(),
                tables
            );
            (handshake, start.elapsed())
        });
        let (w, s) = crate::workbench_tests::workspace(cx, 738, rt.handle());
        cx.update_window(w, |_, w, cx| {
            s.read(cx).tabs[0].editor.clone().update(cx, |e, cx| {
                e.set_value("", w, cx);
                e.focus(w, cx);
            });
            w.draw(cx).clear(cx);
        })
        .unwrap();
        let start = Instant::now();
        connect(cx, w, &s, &path);
        cx.simulate_input(w, "SELECT 42");
        let first_input = start.elapsed();
        cx.update(|cx| {
            s.update(cx, |s, cx| {
                assert_eq!(s.tabs[0].editor.read(cx).value().as_ref(), "SELECT 42");
                s.run_query(cx);
            })
        });
        let first_row = loop {
            let seen = cx
                .update_window(w, |_, w, cx| {
                    s.update(cx, |s, cx| {
                        s.poll(w, cx);
                        s.current_result().is_some_and(|r| !r.rows.is_empty())
                    })
                })
                .unwrap();
            if seen {
                break start.elapsed();
            }
            assert!(start.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(1));
        };
        settle(cx, w, &s);
        cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["42"]));
        eprintln!(
            "{tables} tables: handshake {handshake:?}, catalog {catalog:?}, connect → input {first_input:?}, connect → first row {first_row:?}"
        );
        cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
    }
}
