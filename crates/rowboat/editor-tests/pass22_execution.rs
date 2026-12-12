//! Actual scoped SQL execution through GPUI, disposable SQLite and retained tabs.
use crate::app::{RunAll, RunCurrent, RunQuery, RunSelection, Workbench};
use gpui_kit::{
    AnyWindowHandle, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext, px, size,
};
use rowboat_core::{Cell, ConnectionProfile, Database, Engine, SqliteFileOptions, SqliteOpenMode};
use std::time::Duration;

fn setup(
    cx: &mut TestAppContext,
    runtime: tokio::runtime::Handle,
    path: &std::path::Path,
) -> (AnyWindowHandle, Entity<Workbench>) {
    let profile = ConnectionProfile {
        id: "pass22-disposable".into(),
        engine: Engine::Sqlite,
        file: Some(SqliteFileOptions {
            path: path.into(),
            mode: SqliteOpenMode::CreateIfMissing,
        }),
        ..Default::default()
    };
    let db = runtime.block_on(Database::connect(&profile, "")).unwrap();
    let context = runtime.block_on(db.namespace_catalog(None)).unwrap();
    let (w, _, tabs) = crate::pass14_tools::workspace(cx, runtime, vec![profile.clone()]);
    let s = tabs[0].clone();
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.database = Some(db);
            s.profile = Some(profile);
            s.accept_namespace(context, None, cx);
            s.loaded = true;
        })
    });
    (w, s)
}
fn draw(cx: &mut TestAppContext, w: AnyWindowHandle) {
    cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
}
fn set_sql(
    cx: &mut TestAppContext,
    w: AnyWindowHandle,
    s: &Entity<Workbench>,
    sql: &str,
    selection: std::ops::Range<usize>,
) {
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.tabs[s.active_tab].editor.update(cx, |e, cx| {
                e.set_value(sql, w, cx);
                e.set_selected_range(selection, cx);
                e.focus(w, cx);
            });
            cx.notify();
        })
    })
    .unwrap();
    draw(cx, w);
}
fn dispatch(cx: &mut TestAppContext, w: AnyWindowHandle, action: impl gpui_kit::Action) {
    cx.update_window(w, |_, w, cx| w.dispatch_action(Box::new(action), cx))
        .unwrap();
    cx.run_until_parked();
}
fn settle(cx: &mut TestAppContext, w: AnyWindowHandle, s: &Entity<Workbench>) {
    for _ in 0..1600 {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(20));
        if cx
            .update_window(w, |_, w, cx| {
                s.update(cx, |s, cx| {
                    s.poll(w, cx);
                    !s.busy
                })
            })
            .unwrap()
        {
            draw(cx, w);
            return;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    panic!("Pass22 SQL did not finish");
}
fn click(cx: &mut TestAppContext, w: AnyWindowHandle, id: &'static str) {
    draw(cx, w);
    let mut visual = VisualTestContext::from_window(w, cx);
    let bounds = visual
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("Missing {id}"));
    visual.simulate_click(bounds.center(), Modifiers::default());
}

#[gpui_kit::test]
fn pass22_actual_current_selection_all_and_primary_scope(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("scopes.sqlite"));
    let sql = "SELECT 11 AS a;\nSELECT 'é;🙂' AS b;\nSELECT 33 AS c;";
    let second = sql.find("SELECT 'é").unwrap();
    let end = sql.find("\nSELECT 33").unwrap();
    set_sql(cx, w, &s, sql, second..second);
    cx.simulate_window_resize(w, size(px(960.), px(640.)));
    draw(cx, w);
    assert!(
        VisualTestContext::from_window(w, cx)
            .debug_bounds("execution-scope")
            .is_some()
    );
    click(cx, w, "run-current");
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        let t = &s.tabs[s.active_tab];
        assert_eq!(t.results.len(), 1);
        assert_eq!(t.results[0].rows[0][0], Cell::Text("é;🙂".into()));
        let source = s.execution_source(t.id).unwrap();
        assert_eq!(source.source_range, second..end);
        assert_eq!(source.submitted_sql, &sql[second..end]);
        assert_eq!(s.results.query_origins[&t.id].source, source.submitted_sql);
    });
    set_sql(cx, w, &s, sql, 0..0);
    dispatch(cx, w, RunSelection);
    settle(cx, w, &s);
    cx.read(|cx| {
        assert!(s.read(cx).error.as_ref().unwrap().contains("Select SQL"));
        assert_eq!(s.read(cx).tabs[0].results.len(), 1);
    });
    set_sql(cx, w, &s, sql, second..end);
    dispatch(cx, w, RunAll);
    settle(cx, w, &s);
    cx.read(|cx| assert_eq!(s.read(cx).tabs[0].results.len(), 3));
    set_sql(cx, w, &s, sql, second..end);
    dispatch(cx, w, RunQuery);
    settle(cx, w, &s);
    cx.read(|cx| assert_eq!(s.read(cx).tabs[0].results.len(), 1));
    set_sql(cx, w, &s, sql, 0..0);
    dispatch(cx, w, RunQuery);
    settle(cx, w, &s);
    cx.read(|cx| {
        let tab = &s.read(cx).tabs[0];
        assert_eq!(tab.results.len(), 1);
        assert_eq!(tab.results[0].rows[0][0].display(), "11");
    });
}

#[gpui_kit::test]
fn pass22_find_is_local_to_one_result_and_escape_clears_it(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("find.sqlite"));
    set_sql(
        cx,
        w,
        &s,
        "SELECT 'open' UNION ALL SELECT 'paid'; SELECT 42;",
        0..0,
    );
    dispatch(cx, w, RunAll);
    settle(cx, w, &s);
    click(cx, w, "find-result");
    draw(cx, w);
    cx.run_until_parked();
    cx.simulate_input(w, "open");
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert_eq!(s.visible_grid_rows(cx), [0]);
            s.navigate_result(true, cx);
            assert_eq!(s.current_result().unwrap().rows[0][0].display(), "42");
            assert_eq!(s.visible_grid_rows(cx), [0]);
            assert!(s.loaded_find(cx).is_empty());
            s.navigate_result(false, cx);
            assert_eq!(s.loaded_find(cx), "open");
        })
    });
    draw(cx, w);
    cx.simulate_keystrokes(w, "escape");
    cx.run_until_parked();
    cx.read(|cx| {
        let state = s.read(cx);
        assert!(state.find_origin.is_none());
        assert_eq!(state.visible_grid_rows(cx), [0, 1]);
        assert_eq!(state.query_run_invocations, 1);
    });
}

#[gpui_kit::test]
fn pass22_result_commands_never_retarget_to_new_parameters_or_another_statement(
    cx: &mut TestAppContext,
) {
    use crate::chrome_ui::Command::{RunResultForEditing, StreamCsv};
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("source.sqlite"));
    set_sql(
        cx,
        w,
        &s,
        "CREATE TABLE items(id INTEGER PRIMARY KEY); INSERT INTO items VALUES(1),(2);",
        0..0,
    );
    dispatch(cx, w, RunAll);
    settle(cx, w, &s);
    let sql = "SELECT id FROM items WHERE id=:id;\nSELECT id FROM items WHERE id=2;";
    set_sql(cx, w, &s, sql, 0..0);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.tabs[0]
                .parameters
                .update(cx, |e, cx| e.set_value(r#"{"id":"1"}"#, w, cx));
        })
    })
    .unwrap();
    dispatch(cx, w, RunQuery);
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(s.current_result().unwrap().rows[0][0].display(), "1");
            assert!(s.menu_enabled(RunResultForEditing, cx));
            s.choose_menu(StreamCsv, w, cx);
            assert!(s.data_transfer.is_some());
            let source = s.stream_result_source(cx).unwrap();
            assert!(!source.submitted_sql.contains("id=2"));
            s.dismiss_data_transfer();
            let before = s.query_run_invocations;
            s.namespace.known = false;
            assert!(!s.menu_enabled(RunResultForEditing, cx));
            assert!(!s.menu_enabled(StreamCsv, cx));
            s.namespace.known = true;
            for (id, caret) in [("2", 0), ("1", sql.len())] {
                s.tabs[0].parameters.update(cx, |e, cx| {
                    e.set_value(format!(r#"{{"id":"{id}"}}"#), w, cx)
                });
                s.tabs[0]
                    .editor
                    .update(cx, |e, cx| e.set_selected_range(caret..caret, cx));
                s.choose_menu(StreamCsv, w, cx);
                s.choose_menu(RunResultForEditing, w, cx);
                assert!(s.data_transfer.is_none());
                assert_eq!(s.query_run_invocations, before);
            }
        })
    })
    .unwrap();
}

#[gpui_kit::test]
fn pass22_grid_and_empty_search_never_submit_editor_sql(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("routing.sqlite"));
    set_sql(cx, w, &s, "SELECT 1 AS answer", 0..0);
    dispatch(cx, w, RunQuery);
    settle(cx, w, &s);
    let before = cx.read(|cx| s.read(cx).query_run_invocations);
    set_sql(cx, w, &s, "SELECT 734 AS hidden_draft", 0..10);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.select_grid_cell(0, 0, false, cx);
            w.focus(&s.grid_focus, cx);
            assert!(s.matching_result_scope(cx).is_none());
        })
    })
    .unwrap();
    draw(cx, w);
    cx.simulate_keystrokes(w, "ctrl-enter");
    dispatch(cx, w, RunQuery);
    dispatch(cx, w, RunAll);
    dispatch(cx, w, RunSelection);
    dispatch(cx, w, RunCurrent);
    cx.read(|cx| {
        let state = s.read(cx);
        assert_eq!(state.query_run_invocations, before);
        assert_eq!(state.tabs[0].results[0].rows[0][0].display(), "1");
    });
    cx.update_window(w, |_, w, cx| s.update(cx, |s, cx| s.show_palette(w, cx)))
        .unwrap();
    draw(cx, w);
    cx.read(|cx| {
        use crate::palette::{Command, Target};
        let state = s.read(cx);
        assert!(state.quick_open);
        assert!(state.palette_items(cx).iter().all(|i| !matches!(
            i.target,
            Target::Command(Command::Run | Command::RunForEditing)
        )));
    });
    cx.simulate_keystrokes(w, "enter");
    cx.read(|cx| {
        let state = s.read(cx);
        assert_eq!(state.query_run_invocations, before);
        assert_eq!(state.shared.borrow().state.history.len(), 1);
    });
}

#[gpui_kit::test]
fn pass22_server_error_maps_selection_unicode_and_refuses_changed_or_parameterized_source(
    cx: &mut TestAppContext,
) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("error.sqlite"));
    let sql = "SELECT 0;\n-- prefix é\nSELECT 'é🙂'; SELECT 2 + FROM nowhere;";
    let start = sql.find("-- prefix").unwrap();
    let position = sql.find("FROM").unwrap();
    set_sql(cx, w, &s, sql, start..sql.len());
    dispatch(cx, w, RunSelection);
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        let tab = &s.tabs[0];
        assert!(tab.error.as_ref().unwrap().contains("syntax"));
        assert_eq!(tab.results.len(), 1);
        assert_eq!(
            s.execution_source(tab.id).unwrap().error_offset,
            Some(position)
        );
    });
    click(cx, w, "goto-query-error");
    draw(cx, w);
    cx.read(|cx| {
        assert_eq!(
            s.read(cx).tabs[0].editor.read(cx).selected_range(),
            position..position
        )
    });
    set_sql(cx, w, &s, "SELECT 'changed'", 0..0);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| s.reveal_execution_error(w, cx))
    })
    .unwrap();
    cx.read(|cx| assert_eq!(s.read(cx).tabs[0].editor.read(cx).selected_range(), 0..0));
    let sql = "SELECT :value; SELECT 2 + FROM nowhere;";
    set_sql(cx, w, &s, sql, 0..0);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.tabs[0]
                .parameters
                .update(cx, |e, cx| e.set_value(r#"{"value":"é🙂"}"#, w, cx))
        })
    })
    .unwrap();
    dispatch(cx, w, RunAll);
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        let source = s.execution_source(s.tabs[0].id).unwrap();
        assert!(!source.position_maps_directly && source.error_offset.is_none());
    });
}

#[gpui_kit::test]
fn pass22_split_action_routes_to_focused_editor_and_local_boundary_feedback(
    cx: &mut TestAppContext,
) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("split.sqlite"));
    set_sql(cx, w, &s, "SELECT 11; SELECT 12;", 0..0);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| s.toggle_editor_split(w, cx))
    })
    .unwrap();
    let right = cx.read(|cx| s.read(cx).panes.tabs[1].unwrap());
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            let tab = s.tabs.iter().find(|t| t.id == right).unwrap();
            tab.editor.update(cx, |e, cx| {
                e.set_value("SELECT 21; SELECT 22;", w, cx);
                e.set_selected_range(12..12, cx);
                e.focus(w, cx);
            });
        })
    })
    .unwrap();
    draw(cx, w);
    dispatch(cx, w, RunCurrent);
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        let tab = &s.tabs[s.active_tab];
        assert_eq!(tab.id, right);
        assert_eq!(tab.results[0].rows[0][0], Cell::Text("22".into()));
        assert!(
            s.tabs
                .iter()
                .find(|t| t.id != right)
                .unwrap()
                .results
                .is_empty()
        );
    });
    set_sql(cx, w, &s, "SELECT 'unterminated", 0..0);
    dispatch(cx, w, RunCurrent);
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.error.as_ref().unwrap().contains("Unterminated"));
        assert_eq!(s.tabs[s.active_tab].results.len(), 1);
    });
    click(cx, w, "reveal-current-sql");
    draw(cx, w);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.tabs[s.active_tab].editor.read(cx).cursor(), 7);
    });
}

#[gpui_kit::test]
fn pass22_budget_admission_cancels_without_claiming_complete(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("budget.sqlite"));
    set_sql(cx, w, &s, "SELECT 1 AS value;", 0..0);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.state.preferences.query_result_limit_mib = 16;
            s.shared
                .borrow_mut()
                .state
                .preferences
                .query_result_limit_mib = 16;
            let options = s.query_stream_options(false).unwrap();
            assert!(options.byte_limit.unwrap() <= 8 * 1024 * 1024);
            s.run_query_scope(rowboat_core::execution::RunScope::All, false, cx);
            // Exhaust the captured admission reservation before any frame arrives;
            // core's logical-row cap cannot cover GUI schema/Vec allocation itself.
            s.results.stream_remaining = Some((s.tabs[0].id, 0));
        })
    });
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(
            s.tabs[0]
                .error
                .as_ref()
                .unwrap()
                .contains("Shared result memory budget")
        );
        assert!(s.tabs[0].results.is_empty());
        assert!(s.query_stream.is_none() && !s.busy);
    });
}

#[gpui_kit::test]
fn palette_requires_plain_enter_and_separates_selection_current_and_all(cx: &mut TestAppContext) {
    use crate::palette::{Command, Target};
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let (w, s) = setup(cx, runtime.handle(), &temp.path().join("palette.sqlite"));
    cx.update(|cx| {
        crate::preferences_ui::bind_shortcuts(&Default::default(), &Default::default(), cx)
            .unwrap();
    });
    let sql = "SELECT 10; SELECT 20;";
    set_sql(cx, w, &s, sql, 11..20);
    cx.simulate_keystrokes(w, "ctrl-shift-p");
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.quick_open);
        let items = s.palette_items(cx);
        assert!(
            items
                .iter()
                .all(|item| matches!(item.target, Target::Command(_)))
        );
        assert!(
            items
                .iter()
                .any(|item| item.target == Target::Command(Command::Run) && !item.enabled)
        );
    });
    cx.simulate_input(w, "run");
    cx.simulate_keystrokes(w, "ctrl-enter shift-enter");
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.quick_open);
        assert_eq!(s.query_run_invocations, 0);
        assert!(s.shared.borrow().state.history.is_empty());
        assert_eq!(s.palette_items(cx)[0].title, "Run selection");
    });
    cx.simulate_keystrokes(w, "enter");
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.query_run_invocations, 1);
        assert_eq!(s.tabs[0].results.len(), 1);
        assert_eq!(s.tabs[0].results[0].rows[0][0].display(), "20");
    });

    set_sql(cx, w, &s, sql, 0..0);
    cx.simulate_keystrokes(w, "ctrl-p");
    cx.simulate_input(w, ">execute");
    cx.simulate_keystrokes(w, "enter");
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.query_run_invocations, 2);
        assert_eq!(s.tabs[0].results.len(), 1);
        assert_eq!(s.tabs[0].results[0].rows[0][0].display(), "10");
    });
    cx.simulate_keystrokes(w, "ctrl-shift-p");
    cx.simulate_input(w, "run all");
    cx.simulate_keystrokes(w, "enter");
    settle(cx, w, &s);
    cx.simulate_keystrokes(w, "ctrl-shift-p");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.tabs[0].results.len(), 2);
        assert_eq!(s.query_run_invocations, 3);
        // Even the most recent command must not arm Run All on an empty search.
        let items = s.palette_items(cx);
        assert!(!items[s.palette.cursor.index].title.starts_with("Run"));
    });
    cx.simulate_input(w, "run");
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.tabs[0]
                .editor
                .update(cx, |e, cx| e.set_selected_range(11..20, cx))
        })
    });
    cx.simulate_keystrokes(w, "enter");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.query_run_invocations, 3);
        assert!(!s.quick_open);
        assert!(s.status.contains("source changed"));
    });
}
