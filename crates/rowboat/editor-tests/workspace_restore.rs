use super::*;
use crate::{
    app::{Page, TablePage},
    grid_ui::record_inspector::RecordDock,
    session::{SessionState, SessionStore},
};
use gpui_kit::px;
use rowboat_core::{Filter, FilterExpr, FilterOp};
use rowboat_services::{AppState, SavedFilter};

fn table(name: &str) -> TableRef {
    TableRef {
        schema: "main".into(),
        name: name.into(),
    }
}

#[gpui_kit::test]
#[ignore = "Explicit disposable PostgreSQL15435 and MySQL13309 fixtures only"]
fn workspace_restore_network_qualified_name_and_sql_first_lazy_activation(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let rt = runtime.handle();
    for engine in [Engine::Postgres, Engine::MySql] {
        let (db, profile, schema) = rt
            .block_on(crate::pass5_tests::fixture_prefix(engine, "restore"))
            .unwrap();
        let table = crate::pass5_tests::table(&schema, "line items");
        let name = rowboat_core::sql::qualified_table(engine, &table);
        rt.block_on(db.query(
            &format!("CREATE TABLE {name}(id INTEGER PRIMARY KEY, label TEXT)"),
            0,
        ))
        .unwrap();
        rt.block_on(db.query(&format!("INSERT INTO {name} VALUES(1,'before')"), 0))
            .unwrap();
        let (w, s) = crate::workbench_tests::workspace(cx, 777, rt.clone());
        cx.update(|cx| {
            s.update(cx, |s, cx| {
                s.owner = Some(profile.id.clone());
                s.tabs[0].connection_id = s.owner.clone();
                s.connect_profile(profile.clone(), "rowboat-test".to_string(), cx);
            })
        });
        settle(cx, w, &s);
        cx.update(|cx| s.update(cx, |s, cx| s.open_table(table.clone(), cx)));
        settle(cx, w, &s);
        let snapshot = cx
            .update_window(w, |_, w, cx| {
                s.update(cx, |s, cx| {
                    assert_eq!(first_column(s), ["1"], "{:?}", s.error);
                    s.widths = vec![110., 187.];
                    s.grid.auto_last_width = None;
                    s.open_sql_document(s.tabs[0].id, w, cx);
                    s.session_snapshot(cx)
                })
            })
            .unwrap();
        assert!(
            !serde_json::to_string(&snapshot)
                .unwrap()
                .contains("rowboat-test")
        );
        cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
        rt.block_on(db.query(&format!("INSERT INTO {name} VALUES(2,'after')"), 0))
            .unwrap();
        let (w, _shell, workspaces) = crate::pass14_tools::workspace_with_session(
            cx,
            rt.clone(),
            AppState {
                connections: vec![profile.clone()],
                ..Default::default()
            },
            snapshot,
            Default::default(),
        );
        let s = &workspaces[0];
        cx.update_window(w, |_, w, cx| {
            s.update(cx, |s, cx| {
                assert!(s.page == Page::Query && s.database.is_none());
                s.passwords
                    .insert(profile.id.clone(), "rowboat-test".into());
                s.connect_workspace(w, cx);
            })
        })
        .unwrap();
        settle(cx, w, s);
        cx.update_window(w, |_, w, cx| {
            s.update(cx, |s, cx| {
                assert!(
                    s.database.is_some() && s.table.is_none() && s.table_result.rows.is_empty(),
                    "{:?}",
                    s.error
                );
                s.choose_menu(crate::chrome_ui::Command::Database, w, cx);
            })
        })
        .unwrap();
        settle(cx, w, s);
        cx.read(|cx| {
            let s = s.read(cx);
            assert!(s.page == Page::Table);
            assert_eq!(
                s.table.as_ref(),
                Some(&table),
                "{:?} {:?}",
                s.error,
                s.table_tabs.problem
            );
            assert_eq!(s.table_result.rows.len(), 2);
            assert_eq!(s.widths, [110., 187.]);
            assert_eq!(s.query_run_invocations, 0);
            assert_eq!(s.profile.as_ref().unwrap().database, "rowboat");
        });
        cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
        rt.block_on(crate::pass5_tests::cleanup(&db, &schema))
            .unwrap();
    }
}
fn example(
    cx: &mut TestAppContext,
    rt: &crate::app_runtime::AppRuntime,
    dir: &std::path::Path,
) -> (AppState, SessionState) {
    let (w, s) = crate::workbench_tests::workspace(cx, 720, rt.handle());
    connect(cx, w, &s, &dir.join("offline.sqlite"));
    run(
        cx, w, &s,
        "CREATE TABLE cards(id INTEGER PRIMARY KEY, bucket TEXT, title TEXT);
        INSERT INTO cards VALUES(1,'saved-value','database-cell'),(2,'else','private'),(3,'saved-value','other');
        CREATE TABLE notes(id INTEGER PRIMARY KEY, memo TEXT);
        CREATE TABLE events(id INTEGER PRIMARY KEY, memo TEXT);",
    );
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.tabs[0].editor.update(cx, |e, cx| {
                e.set_value("DELETE FROM cards; -- never run", w, cx);
                e.set_selected_range(7..7, cx);
            });
            s.new_query(Some("SELECT '雪'".into()), w, cx);
            s.toggle_editor_split(w, cx);
            s.tabs[s.active_tab]
                .editor
                .update(cx, |e, cx| e.set_selected_range(11..11, cx));
            s.tabs[s.active_tab]
                .parameters
                .update(cx, |e, cx| e.set_value("private-parameter", w, cx));
        });
        w.draw(cx).clear(cx);
        for (panel, size) in [
            (s.read(cx).sidebar_split.clone(), 270.),
            (s.read(cx).editor_split.clone(), 227.),
        ] {
            panel.update(cx, |v, cx| v.resize_panel(0, px(size), w, cx));
        }
        w.draw(cx).clear(cx);
    })
    .unwrap();
    for name in ["notes", "events", "cards"] {
        cx.update(|cx| s.update(cx, |s, cx| s.open_table(table(name), cx)));
        settle(cx, w, &s);
        cx.update(|cx| {
            s.update(cx, |s, cx| match name {
                "notes" => s.table_page = TablePage::Structure,
                "events" => {
                    s.browse_request.filters.push(Filter {
                        column: "memo".into(),
                        op: FilterOp::Eq,
                        value: Cell::Text("ad-hoc-value".into()),
                    });
                    s.refresh_table(cx);
                }
                _ => {
                    let filter = SavedFilter {
                        id: "filter-1".into(),
                        name: "Pinned".into(),
                        connection_id: s.owner.clone().unwrap(),
                        table: table(name),
                        expression: FilterExpr::Leaf(Filter {
                            column: "bucket".into(),
                            op: FilterOp::Eq,
                            value: Cell::Text("saved-value".into()),
                        }),
                    };
                    s.edit_state(|state| state.saved_filters.push(filter));
                    s.browse_request.sort = Some(("id".into(), false));
                    s.browse_request.then_by = vec![("title".into(), false)];
                }
            })
        });
        if name == "cards" {
            click(cx, w, "nested-filters");
            click(cx, w, "load-filter-filter-1");
            click(cx, w, "apply-filter-tree");
        }
        settle(cx, w, &s);
    }
    let (saved, snapshot) = cx
        .update_window(w, |_, w, cx| {
            s.update(cx, |s, cx| {
                assert_eq!(first_column(s), ["3", "1"]);
                s.widths = vec![100., 151., 265.];
                s.grid.auto_last_width = None;
                s.column_layout_mut().freeze = true;
                s.column_layout_mut().hidden.insert(1);
                s.select_grid_cell(1, 2, false, cx);
                s.toggle_record_inspector(w, cx);
                s.grid.record.as_mut().unwrap().dock = RecordDock::Bottom;
                s.view_memory.panes.inspector_height = Some(198);
                let mut profile = s.profile.clone().unwrap();
                profile.name = "Renamed profile".into();
                (
                    AppState {
                        connections: vec![profile],
                        saved_filters: s.state.saved_filters.clone(),
                        ..Default::default()
                    },
                    s.session_snapshot(cx),
                )
            })
        })
        .unwrap();
    let store = SessionStore::at(dir).unwrap();
    store.save(&snapshot).unwrap();
    let raw = std::fs::read_to_string(dir.join("session.json")).unwrap();
    for secret in [
        "private-parameter",
        "database-cell",
        "ad-hoc-value",
        "saved-value",
        "offline.sqlite",
    ] {
        assert!(!raw.contains(secret), "{secret} leaked into recovery");
    }
    let recovered = store.load().unwrap();
    assert_eq!(snapshot, recovered);
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
    (saved, recovered)
}

#[gpui_kit::test]
fn workspace_restore_offline_then_checked_fresh_browse_and_memory_only_reopen(
    cx: &mut TestAppContext,
) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (saved, snapshot) = example(cx, &rt, dir.path());
    let db = rt
        .handle()
        .block_on(rowboat_core::Database::connect(&saved.connections[0], ""))
        .unwrap();
    rt.handle()
        .block_on(db.query("INSERT INTO cards VALUES(4,'saved-value','new')", 0))
        .unwrap();
    let (w, _shell, workspaces) = crate::pass14_tools::workspace_with_session(
        cx,
        rt.handle(),
        saved,
        snapshot.clone(),
        Default::default(),
    );
    let s = &workspaces[0];
    cx.update_window(w, |_, w, cx| {
        w.activate_window();
        w.draw(cx).clear(cx);
    })
    .unwrap();
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.database.is_none() && !s.busy && s.page == Page::Table);
        assert!(s.current_target().is_none() && s.table_result.rows.is_empty());
        assert_eq!(
            s.table_documents(),
            [table("notes"), table("events"), table("cards")]
        );
        assert_eq!(s.table_tabs.index, 2);
        assert_eq!(s.tabs[0].editor.read(cx).cursor(), 7);
        assert_eq!(s.tabs[1].editor.read(cx).cursor(), 11);
        assert_eq!(s.panes.tabs, [Some(s.tabs[1].id), Some(s.tabs[0].id)]);
        assert_eq!(
            s.session_snapshot(cx).workspaces[0].view.tables,
            snapshot.workspaces[0].view.tables
        );
        assert!((f32::from(s.sidebar_split.read(cx).sizes()[0]) - 270.).abs() < 4.);
    });
    click(cx, w, "resume-table");
    settle(cx, w, s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(
            first_column(s),
            ["4", "3", "1"],
            "{:?}, {:?}, {}",
            s.error,
            s.table_tabs.problem,
            s.status
        );
        assert_eq!(s.query_run_invocations, 0);
        assert_eq!(s.browse_request.then_by, [("title".into(), false)]);
        assert!(s.selected.is_none() && s.changes.is_empty());
        assert_eq!(s.column_order(), (vec![0, 2], 1));
        assert_eq!(s.widths[2], 265.);
        assert!(s.record_panel_open());
        assert_eq!(s.grid.record.as_ref().unwrap().dock, RecordDock::Bottom);
        assert_eq!(s.view_memory.panes.inspector_height, Some(198));
    });
    cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    {
        use gpui_kit::{MouseButton, point};
        let mut visual = VisualTestContext::from_window(w, cx);
        let start = visual.debug_bounds("record-resize").unwrap().center();
        let end = point(start.x, start.y - px(28.));
        visual.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        visual.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        visual.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    }
    cx.read(|cx| assert_eq!(s.read(cx).view_memory.panes.inspector_height, Some(226)));
    cx.simulate_keystrokes(w, "ctrl-w");
    settle(cx, w, s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.table_documents(), [table("notes"), table("events")]);
        assert!(
            s.table.is_none()
                && s.table_tabs
                    .problem
                    .as_ref()
                    .unwrap()
                    .0
                    .contains("temporary")
        );
    });
    cx.simulate_keystrokes(w, "ctrl-shift-t");
    settle(cx, w, s);
    cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["4", "3", "1"]));
    cx.update(|cx| s.update(cx, |s, cx| s.switch_table_tab(0, cx)));
    settle(cx, w, s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.table_page == TablePage::Structure && s.table_result.columns.is_empty());
        assert_eq!(s.structure.columns.len(), 2);
    });
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            let id = s.tabs[0].id;
            s.open_sql_document(id, w, cx);
            s.finish_close_query(id, w, cx);
            assert!(
                !serde_json::to_string(&s.session_snapshot(cx))
                    .unwrap()
                    .contains("never run")
            );
            s.tabs[s.active_tab]
                .editor
                .update(cx, |e, cx| e.focus(w, cx));
        })
    })
    .unwrap();
    cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    cx.read(|cx| {
        assert!((f32::from(s.read(cx).editor_split.read(cx).sizes()[0]) - 227.).abs() < 5.)
    });
    cx.simulate_keystrokes(w, "ctrl-shift-t");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.tabs.len(), 2);
        assert_eq!(s.active_tab, 0);
        assert_eq!(s.tabs[0].editor.read(cx).cursor(), 7);
        assert!(s.tabs[0].editor.read(cx).value().contains("never run"));
        assert!(s.tabs[0].results.is_empty());
        assert_eq!(s.query_run_invocations, 0);
        assert!(!s.can_reopen_tab());
    });
    let guard = rt
        .handle()
        .block_on(db.query("SELECT COUNT(*) FROM cards", 1))
        .unwrap();
    assert_eq!(guard[0].rows[0][0].display(), "4");
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn workspace_restore_isolated_undo_offline_order_and_staged_guards(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (saved, mut snapshot) = example(cx, &rt, dir.path());
    let owner = snapshot.workspaces[0].connection_id.clone();
    // An unassigned workspace would sort first if the shell used profile IDs.
    snapshot.tabs.insert(
        0,
        crate::session::TabBuffer {
            id: 5000,
            connection_id: None,
            title: "Scratch".into(),
            sql: "SELECT 5".into(),
        },
    );
    snapshot.workspaces.push(crate::session::WorkspaceBuffer {
        view: Default::default(),
        documents: Default::default(),
        staged: vec![],
        connection_id: None,
        active_tab: 5000,
        split_tab: None,
        focused_pane: 0,
        open: true,
    });
    let (w, shell, _) = crate::pass14_tools::workspace_with_session(
        cx,
        rt.handle(),
        saved,
        snapshot,
        Default::default(),
    );
    let strip = cx
        .update_window(w, |_, w, cx| shell.update(cx, |s, cx| s.test_tick(w, cx)))
        .unwrap();
    let s = &strip[0];
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(s.owner, owner);
            assert_eq!(s.shared.borrow().active_workspace, s.workspace_id);
            s.switch_table_tab(1, cx);
            s.close_document(w, cx);
            assert_eq!(s.table_documents(), [table("notes"), table("cards")]);
            assert!(s.can_reopen_tab());
        });
        strip[1].update(cx, |draft, cx| {
            assert!(draft.owner.is_none() && !draft.can_reopen_tab());
            draft.reopen_tab(w, cx);
            assert!(draft.table_documents().is_empty());
        });
        s.update(cx, |s, cx| {
            s.reopen_tab(w, cx);
            assert_eq!(
                s.table_documents(),
                [table("notes"), table("events"), table("cards")]
            );
            assert_eq!(s.table_tabs.index, 1);
            assert!(s.database.is_none() && !s.busy && s.current_result().is_none());
            s.close_document(w, cx);
            s.connect_workspace(w, cx);
        });
    })
    .unwrap();
    settle(cx, w, s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(first_column(s), ["3", "1"]);
            s.select_grid_cell(0, 2, false, cx);
            s.stage_delete(cx);
            assert_eq!(s.changes.len(), 1);
            assert!(!s.can_reopen_tab());
            s.reopen_tab(w, cx);
            s.close_document(w, cx);
            assert_eq!(s.table_documents(), [table("notes"), table("cards")]);
            assert_eq!(s.current_target(), s.change_target);
            assert_eq!(s.changes.len(), 1);
            assert_eq!(s.query_run_invocations, 0);
        })
    })
    .unwrap();
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn workspace_restore_recent_tabs_are_bounded_and_reopen_newest_first(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let (w, s) = crate::workbench_tests::workspace(cx, 724, rt.handle());
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            for n in 0..26 {
                s.new_query(Some(format!("SELECT 'closed-{n}'")), w, cx);
                s.finish_close_query(s.tabs[s.active_tab].id, w, cx);
            }
            assert_eq!(s.tabs.len(), 1);
            assert!(
                !serde_json::to_string(&s.session_snapshot(cx))
                    .unwrap()
                    .contains("closed-")
            );
            for n in (2..26).rev() {
                s.reopen_tab(w, cx);
                let tab = &s.tabs[s.active_tab];
                assert_eq!(
                    tab.editor.read(cx).value().as_ref(),
                    format!("SELECT 'closed-{n}'")
                );
                assert!(tab.results.is_empty());
            }
            assert!(!s.can_reopen_tab());
            assert_eq!(s.query_run_invocations, 0);
        });
        w.remove_window();
    })
    .unwrap();
}

#[gpui_kit::test]
fn workspace_restore_switch_during_check_and_sql_export_isolation(cx: &mut TestAppContext) {
    use crate::chrome_ui::Command;
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (saved, snapshot) = example(cx, &rt, dir.path());
    let (w, _shell, workspaces) = crate::pass14_tools::workspace_with_session(
        cx,
        rt.handle(),
        saved,
        snapshot,
        Default::default(),
    );
    let s = &workspaces[0];
    click(cx, w, "resume-table");
    settle(cx, w, s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.switch_table_tab(0, cx);
            assert!(s.busy && s.current_target().is_none());
            s.open_sql_document(s.tabs[0].id, w, cx);
        })
    })
    .unwrap();
    settle(cx, w, s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.page == Page::Query && s.current_target().is_none());
        assert_eq!(s.table_document(), Some(&table("notes")));
        assert_eq!(s.query_run_invocations, 0);
    });
    run(cx, w, s, "SELECT id FROM cards");
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.stream_result_source(cx).is_some(), "{:?}", s.error);
            s.switch_table_tab(1, cx);
        })
    });
    settle(cx, w, s);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.page == Page::Table && s.table_tabs.problem.is_some());
            assert!(!s.grid_writable() && s.current_result().is_none());
            for action in [
                Command::Pin,
                Command::StreamCsv,
                Command::ExportMatching,
                Command::ImportCsv,
            ] {
                assert!(!s.menu_enabled(action, cx), "{action:?}");
            }
            assert!(s.stream_result_source(cx).is_none());
            s.disconnect(cx);
            assert_eq!(
                s.table_documents(),
                [table("notes"), table("events"), table("cards")]
            );
            assert!(s.database.is_none() && s.table_result.rows.is_empty());
        })
    });
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn workspace_restore_rejects_same_path_replacement(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (saved, snapshot) = example(cx, &rt, dir.path());
    let path = &saved.connections[0].file.as_ref().unwrap().path;
    let replacement = dir.path().join("replacement.sqlite");
    std::fs::copy(path, &replacement).unwrap();
    std::fs::rename(replacement, path).unwrap();
    let (w, _shell, workspaces) = crate::pass14_tools::workspace_with_session(
        cx,
        rt.handle(),
        saved,
        snapshot,
        Default::default(),
    );
    let s = &workspaces[0];
    click(cx, w, "resume-table");
    settle(cx, w, s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(
            s.database.is_some() && s.current_target().is_none(),
            "{:?}",
            s.error
        );
        assert!(
            s.table_tabs
                .problem
                .as_ref()
                .is_some_and(|(msg, reset)| msg.contains("different target") && !reset)
        );
    });
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn workspace_restore_refuses_retarget_missing_filter_dropped_or_changed_table(
    cx: &mut TestAppContext,
) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (mut saved, snapshot) = example(cx, &rt, dir.path());
    let db = rt
        .handle()
        .block_on(rowboat_core::Database::connect(&saved.connections[0], ""))
        .unwrap();
    let original = saved.connections[0].clone();
    for reason in [
        "different target",
        "saved filter",
        "definition changed",
        "missing",
    ] {
        saved.connections[0] = original.clone();
        match reason {
            "different target" => {
                let profile = &mut saved.connections[0];
                profile.file.as_mut().unwrap().path = dir.path().join("other.sqlite");
                let other = rt
                    .handle()
                    .block_on(rowboat_core::Database::connect(profile, ""))
                    .unwrap();
                rt.handle()
                    .block_on(other.query(
                        "CREATE TABLE cards(id INTEGER PRIMARY KEY, bucket TEXT, title TEXT);
                     INSERT INTO cards VALUES(8,'saved-value','wrong')",
                        0,
                    ))
                    .unwrap();
            }
            "saved filter" => saved.saved_filters.clear(),
            "definition changed" => {
                rt.handle()
                    .block_on(db.query("ALTER TABLE cards RENAME COLUMN title TO headline", 0))
                    .unwrap();
            }
            _ => {
                rt.handle()
                    .block_on(db.query("DROP TABLE cards", 0))
                    .unwrap();
            }
        }
        let (w, _shell, workspaces) = crate::pass14_tools::workspace_with_session(
            cx,
            rt.handle(),
            saved.clone(),
            snapshot.clone(),
            Default::default(),
        );
        let s = &workspaces[0];
        click(cx, w, "resume-table");
        settle(cx, w, s);
        cx.read(|cx| {
            let s = s.read(cx);
            assert!(
                s.database.is_some()
                    && s.current_target().is_none()
                    && s.table_result.columns.is_empty(),
                "{:?}",
                s.error
            );
            assert!(
                s.table_tabs
                    .problem
                    .as_ref()
                    .is_some_and(|(msg, _)| msg.contains(reason)),
                "{reason}: {:?}",
                s.table_tabs.problem
            );
            assert_eq!(s.query_run_invocations, 0);
        });
        if reason == "definition changed" {
            click(cx, w, "resume-table");
            settle(cx, w, s);
            cx.read(|cx| {
                let s = s.read(cx);
                assert_eq!(s.table_result.columns[2].name, "headline");
                assert!(s.browse_request.sort.is_none() && s.column_layout().hidden.is_empty());
                assert_eq!(s.table_result.rows.len(), 3);
            });
        }
        cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
    }
}
