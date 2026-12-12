//! Real SQLite results through GPUI; fixture files never contain user data.
#[path = "startup_execution.rs"]
mod startup_execution;
#[path = "workspace_restore.rs"]
mod workspace_restore;
use gpui_kit::{
    AnyWindowHandle, AppContext, ClipboardItem, Entity, Modifiers, TestAppContext,
    VisualTestContext,
};
use rowboat_core::{
    Cell, ConnectionProfile, Engine, SqliteFileOptions, SqliteOpenMode, TableRef,
    grid::{self, ClipboardDialect, GridLimits},
};
use std::time::Duration;

fn directory() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("pass13_results_")
        .tempdir_in(env!("CARGO_MANIFEST_DIR"))
        .unwrap()
}
fn settle(cx: &mut TestAppContext, w: AnyWindowHandle, s: &Entity<crate::app::Workbench>) {
    for _ in 0..1600 {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
        if cx
            .update_window(w, |_, w, cx| {
                s.update(cx, |s, cx| {
                    s.poll(w, cx);
                    !s.busy
                })
            })
            .unwrap()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("SQLite result operation timed out");
}
fn run(cx: &mut TestAppContext, w: AnyWindowHandle, s: &Entity<crate::app::Workbench>, sql: &str) {
    run_with_intent(cx, w, s, sql, false);
}
fn run_for_editing(
    cx: &mut TestAppContext,
    w: AnyWindowHandle,
    s: &Entity<crate::app::Workbench>,
    sql: &str,
) {
    run_with_intent(cx, w, s, sql, true);
}
fn run_with_intent(
    cx: &mut TestAppContext,
    w: AnyWindowHandle,
    s: &Entity<crate::app::Workbench>,
    sql: &str,
    for_editing: bool,
) {
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.page = crate::app::Page::Query;
            s.tabs[0].editor.update(cx, |e, cx| {
                e.set_value(sql.to_owned(), w, cx);
                e.focus(w, cx);
            });
            if for_editing {
                s.run_query_for_editing(cx);
            } else {
                s.run_query_scope(rowboat_core::execution::RunScope::All, false, cx);
            }
        })
    })
    .unwrap();
    settle(cx, w, s);
}
fn connect(
    cx: &mut TestAppContext,
    w: AnyWindowHandle,
    s: &Entity<crate::app::Workbench>,
    path: &std::path::Path,
) {
    let profile = ConnectionProfile {
        name: "Pass13 result regression".into(),
        engine: Engine::Sqlite,
        file: Some(SqliteFileOptions {
            path: path.to_owned(),
            mode: SqliteOpenMode::CreateIfMissing,
        }),
        ..Default::default()
    };
    cx.update_window(w, |_, _, cx| {
        s.update(cx, |s, cx| {
            s.owner = Some(profile.id.clone());
            s.tabs[0].connection_id = Some(profile.id.clone());
            s.session_ready = true;
            s.connect_profile(profile, String::new(), cx);
        })
    })
    .unwrap();
    settle(cx, w, s);
    cx.read(|cx| assert!(s.read(cx).error.is_none(), "{:?}", s.read(cx).error));
}
fn click(cx: &mut TestAppContext, w: AnyWindowHandle, selector: &'static str) {
    cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    let mut visual = VisualTestContext::from_window(w, cx);
    let bounds = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing {selector}"));
    visual.simulate_click(bounds.center(), Modifiers::default());
}
fn first_column(s: &crate::app::Workbench) -> Vec<String> {
    s.current_result()
        .unwrap()
        .rows
        .iter()
        .map(|r| r[0].display())
        .collect()
}

#[gpui_kit::test]
fn deep_drag_selects_visible_columns_and_scrolls_at_the_edge(cx: &mut TestAppContext) {
    use gpui_kit::{MouseButton, point, px};
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 472, rt.handle());
    connect(cx, w, &s, &dir.path().join("drag.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE t(id INTEGER PRIMARY KEY, hidden TEXT, label TEXT); WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<150) INSERT INTO t SELECT x, 'hidden','value' FROM n",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.open_table(
                TableRef {
                    schema: "main".into(),
                    name: "t".into(),
                },
                cx,
            )
        })
    });
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        w.activate_window();
        s.update(cx, |s, cx| {
            s.column_layout_mut().hidden.insert(1);
            cx.notify();
        });
        w.draw(cx).clear(cx);
    })
    .unwrap();
    cx.run_until_parked();
    let (a, b, edge) = cx.read(|cx| {
        let s = s.read(cx);
        let left = s.grid_x_scroll.bounds().left() + px(s.grid_gutter());
        let view = s.grid_scroll.0.borrow().base_handle.bounds();
        let h = px(s.live_row_height());
        let second = left + px(s.widths[0] + 16.);
        (
            point(left + px(20.), view.top() + h * 0.5),
            point(second, view.top() + h * 2.5),
            point(second, view.bottom() - px(3.)),
        )
    });
    {
        let mut v = VisualTestContext::from_window(w, cx);
        v.simulate_mouse_down(a, MouseButton::Left, Modifiers::default());
        v.simulate_mouse_move(b, MouseButton::Left, Modifiers::default());
    }
    cx.read(|cx| {
        let s = s.read(cx);
        let range = s.grid_range(cx).unwrap();
        assert_eq!(
            range.rows(),
            3,
            "drag {:?}, range {range:?}, {a:?} → {b:?}",
            s.grid.dragging
        );
        assert_eq!(s.projected_columns(range, false), [0, 2]);
    });
    VisualTestContext::from_window(w, cx).simulate_mouse_move(
        edge,
        MouseButton::Left,
        Modifiers::default(),
    );
    for _ in 0..8 {
        cx.update_window(w, |_, w, cx| s.update(cx, |s, cx| s.poll(w, cx)))
            .unwrap();
    }
    VisualTestContext::from_window(w, cx).simulate_mouse_up(
        edge,
        MouseButton::Left,
        Modifiers::default(),
    );
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.grid.dragging.is_none());
        let scroll = s.grid_scroll.0.borrow();
        assert!(scroll.base_handle.offset().y < px(0.));
        assert!(
            s.grid_range(cx).unwrap().rows() as f32 * s.live_row_height()
                > f32::from(scroll.base_handle.bounds().size.height)
        );
    });
}

#[gpui_kit::test]
fn deep_paste_copy_and_export_four_scopes(cx: &mut TestAppContext) {
    use crate::chrome_ui::Command::*;
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 470, rt.handle());
    connect(cx, w, &s, &dir.path().join("scopes.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE notes(id INTEGER PRIMARY KEY, label TEXT, bucket TEXT); INSERT INTO notes VALUES(1,'one','a'),(2,'two','b'),(3,'three','a'),(4,'four','a')",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.state.preferences.page_size = 2;
            s.open_table(
                TableRef {
                    schema: "main".into(),
                    name: "notes".into(),
                },
                cx,
            )
        })
    });
    settle(cx, w, &s);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.browse_request.filters.push(rowboat_core::Filter {
                column: "bucket".into(),
                op: rowboat_core::FilterOp::Eq,
                value: Cell::Text("a".into()),
            });
            s.browse_request.sort = Some(("id".into(), false));
            s.refresh_table(cx);
        })
    });
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(first_column(s), ["4", "3"]);
            s.select_grid_cell(0, 1, false, cx);
            s.select_grid_cell(1, 1, true, cx);
            s.grid.lossless = true;
            cx.write_to_clipboard(ClipboardItem::new_string(
                "label\n\"draft|one\nline\"\n\\N".into(),
            ));
            s.choose_menu(Paste, w, cx);
            assert!(s.grid.paste.is_some(), "{:?}", s.error);
            assert!(s.changes.is_empty());
        })
    })
    .unwrap();
    click(cx, w, "confirm-paste");
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(s.changes.len(), 2, "{:?}", s.error);
            for (command, expected) in [
                (CopyHeaders, "label\n\"draft|one\nline\"\n\\N"),
                (CopyCsv, "label\n\"draft|one\nline\"\n\\N\n"),
                (
                    CopyMarkdown,
                    "| label |\n| --- |\n| draft\\|one<br>line |\n| *NULL* |",
                ),
            ] {
                s.choose_menu(command, w, cx);
                assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), expected);
            }
            s.choose_menu(CopyJson, w, cx);
            let json: serde_json::Value =
                serde_json::from_str(&cx.read_from_clipboard().unwrap().text().unwrap()).unwrap();
            assert_eq!(
                json,
                serde_json::json!([{"label":"draft|one\nline"},{"label":null}])
            );
        })
    })
    .unwrap();
    for (cmd, filename, expected) in [
        (
            ExportSelection,
            "selection.csv",
            "label\n\"draft|one\nline\"\n\\N\n",
        ),
        (Csv, "loaded.csv", "id,label,bucket\n4,four,a\n3,three,a\n"),
        (
            ExportMatching,
            "matching.csv",
            "id,label,bucket\n4,four,a\n3,three,a\n1,one,a\n",
        ),
        (
            StreamCsv,
            "entire.csv",
            "id,label,bucket\n1,one,a\n2,two,b\n3,three,a\n4,four,a\n",
        ),
    ] {
        let path = dir.path().join(filename);
        cx.update_window(w, |_, w, cx| {
            s.update(cx, |s, cx| {
                if cmd == ExportMatching {
                    s.changes.clear();
                    s.change_target = None;
                }
                s.choose_menu(cmd, w, cx);
                assert!(s.data_transfer.is_some(), "{cmd:?}: {:?}", s.error);
            })
        })
        .unwrap();
        click(cx, w, "choose-stream-file");
        assert!(cx.did_prompt_for_new_path());
        cx.simulate_new_path_selection(|_| Some(path.clone()));
        settle(cx, w, &s);
        click(cx, w, "start-stream-transfer");
        settle(cx, w, &s);
        assert_eq!(
            std::fs::read_to_string(path).unwrap(),
            expected,
            "{filename}"
        );
        cx.update(|cx| s.update(cx, |s, _| s.dismiss_data_transfer()));
    }
}

#[gpui_kit::test]
fn deep_rollback_review_never_replays_the_old_value(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 471, rt.handle());
    connect(cx, w, &s, &dir.path().join("conflict.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE notes(tenant TEXT NOT NULL, id INTEGER NOT NULL, label TEXT, PRIMARY KEY(tenant,id)); INSERT INTO notes VALUES('a',1,'one'),('b',1,'two')",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.open_table(
                TableRef {
                    schema: "main".into(),
                    name: "notes".into(),
                },
                cx,
            )
        })
    });
    settle(cx, w, &s);
    let (shell_tx, commands) = std::sync::mpsc::channel();
    let profile = cx
        .update_window(w, |_, w, cx| {
            s.update(cx, |s, cx| {
                s.shell_tx = shell_tx;
                s.select_grid_cell(0, 2, false, cx);
                cx.write_to_clipboard(ClipboardItem::new_string("must roll back".into()));
                s.paste_grid(w, cx);
                s.select_grid_cell(1, 2, false, cx);
                cx.write_to_clipboard(ClipboardItem::new_string("my edit".into()));
                s.paste_grid(w, cx);
                s.review_pending(cx);
                assert_eq!(s.changes.len(), 2, "{:?}", s.error);
                s.profile.clone().unwrap()
            })
        })
        .unwrap();
    let other = rt
        .handle()
        .block_on(rowboat_core::Database::connect(&profile, ""))
        .unwrap();
    rt.handle()
        .block_on(other.query("UPDATE notes SET label='new value' WHERE tenant='b'", 1))
        .unwrap();
    cx.update(|cx| s.update(cx, |s, cx| s.apply_changes(cx)));
    commands
        .try_iter()
        .find_map(|c| match c {
            crate::workspace_shell::Command::PersistApply { ack, .. } => Some(ack),
            _ => None,
        })
        .unwrap()
        .send(Ok(()))
        .unwrap();
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.recovery.open, "{:?}", s.error);
        assert!(s.changes.is_empty());
        assert_eq!(
            s.recovery.detached[0].phase,
            crate::recovery_ui::RecoveryPhase::RolledBack
        );
    });
    click(cx, w, "conflict-fresh");
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        let editor = s.row_editor.as_ref().expect("fresh editor");
        assert_eq!(
            editor.original.as_ref().unwrap()[2].1,
            Cell::Text("new value".into())
        );
        assert_eq!(
            editor.fields[2].value.read(cx).value().as_ref(),
            "new value"
        );
        assert_eq!(s.table_result.rows.len(), 1);
        assert!(s.changes.is_empty());
        assert_eq!(s.recovery.detached.len(), 1);
    });
    let result = rt
        .handle()
        .block_on(other.query("SELECT label FROM notes ORDER BY tenant", 2))
        .unwrap();
    assert_eq!(result[0].rows[0][0].display(), "one");
    assert_eq!(result[0].rows[1][0].display(), "new value");
}
fn statement(
    s: &crate::app::Workbench,
    index: usize,
) -> crate::query_stream_ui::StatementPresentation {
    let tab = &s.tabs[0];
    crate::query_stream_ui::statement_presentation(
        tab.query_progress.as_ref(),
        index,
        &tab.results[index],
        s.query_running_for(tab.id),
        tab.metadata_incomplete.contains(&index),
    )
}

#[gpui_kit::test]
fn pass13_duplicate_headers_sort_exact_numeric_and_null_by_ordinal(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 131, runtime.handle());
    connect(cx, w, &s, &dir.path().join("sort.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE numbers(a INTEGER PRIMARY KEY,b INTEGER); INSERT INTO numbers VALUES(1,20),(2,10),(3,NULL),(4,9007199254740993),(5,9007199254740992),(6,-2)",
    );
    run(cx, w, &s, "SELECT a AS id,b AS id FROM numbers ORDER BY a");
    click(cx, w, "column-head-1");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["3", "6", "2", "1", "5", "4"]);
        assert_eq!(s.grid_sort_arrow(0, "id"), "");
        assert_eq!(s.grid_sort_arrow(1, "id"), " ↑");
    });
    click(cx, w, "column-head-1");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["4", "5", "1", "2", "6", "3"]);
        assert_eq!(s.grid_sort_arrow(1, "id"), " ↓");
    });
    click(cx, w, "column-head-0");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["1", "2", "3", "4", "5", "6"]);
        assert_eq!(s.grid_sort_arrow(0, "id"), " ↑");
        assert_eq!(s.grid_sort_arrow(1, "id"), "");
    });
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn pass13_explicit_rerun_resets_sort_before_replacement_results(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 137, runtime.handle());
    connect(cx, w, &s, &dir.path().join("rerun.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE numbers(a INTEGER PRIMARY KEY,b INTEGER); INSERT INTO numbers VALUES(1,20),(2,10),(3,30)",
    );
    run(cx, w, &s, "SELECT a,b FROM numbers ORDER BY a");
    click(cx, w, "column-head-1");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["2", "1", "3"]);
        assert_eq!(s.query_sort(), Some((1, false)));
        assert_eq!(s.grid_sort_arrow(1, "b"), " ↑");
    });
    // Replace both projection and server ordering. Reset must happen immediately
    // when Run clears the old result, before any new stream frames arrive.
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.tabs[0].editor.update(cx, |e, cx| {
                e.set_value(
                    "SELECT b AS value,a AS key FROM numbers ORDER BY a DESC",
                    w,
                    cx,
                );
                e.focus(w, cx);
            });
            s.run_query_for_editing(cx);
            assert!(s.tabs[0].results.is_empty());
            assert!(
                s.query_sort().is_none(),
                "Previous result's sort leaked into new execution"
            );
        })
    })
    .unwrap();
    settle(cx, w, &s);
    let proof = cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.error.is_none(), "{:?}", s.error);
        assert_eq!(first_column(s), ["30", "10", "20"]);
        assert!(s.query_sort().is_none());
        assert_eq!(s.grid_sort_arrow(0, "value"), "");
        assert_eq!(s.grid_sort_arrow(1, "key"), "");
        serde_json::to_value(s.query_plan().expect("fresh keyed capture").result()).unwrap()
    });
    click(cx, w, "column-head-1");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["20", "10", "30"]);
        assert_eq!(
            s.query_sort(),
            Some((1, false)),
            "First click must be ascending"
        );
        assert_eq!(s.grid_sort_arrow(1, "key"), " ↑");
        assert_eq!(
            serde_json::to_value(s.query_plan().unwrap().result()).unwrap(),
            proof
        );
        assert_eq!(
            s.shared.borrow().state.history.len(),
            3,
            "Only explicit runs execute SQL"
        );
    });
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn pass13_sorted_filtered_staged_copy_keeps_proof_and_explicit_apply(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 132, runtime.handle());
    connect(cx, w, &s, &dir.path().join("proof.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE items(id INTEGER PRIMARY KEY,label TEXT,note TEXT,payload BLOB,secret TEXT); INSERT INTO items VALUES(1,'keep-a','é',X'00ff','first'),(2,'omit','hidden',X'10','second'),(3,'keep-z',NULL,X'','third')",
    );
    run_for_editing(
        cx,
        w,
        &s,
        "SELECT id AS key_alias,label,note,payload FROM items ORDER BY id",
    );
    let (shell_tx, commands) = std::sync::mpsc::channel();
    let updated = "雪\t\"quoted\"\n\\N";
    let proof = cx.read(|cx| {
        serde_json::to_value(
            s.read(cx)
                .query_plan()
                .expect("editable keyed result")
                .result(),
        )
        .unwrap()
    });
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            s.shell_tx = shell_tx;
            s.sort_grid_column(1, cx);
            s.sort_grid_column(1, cx);
            s.find_origin = s.current_origin();
            s.result_filter
                .update(cx, |e, cx| e.set_value("keep", w, cx));
            s.tabs[0]
                .editor
                .update(cx, |e, cx| e.set_value("DELETE FROM items", w, cx));
            let visible = s.visible_grid_rows(cx);
            assert_eq!(visible.len(), 2);
            assert_eq!(
                s.current_result().unwrap().rows[visible[0]][0].display(),
                "3"
            );
            s.select_grid_cell(visible[0], 1, false, cx);
            s.begin_cell_edit(w, cx);
            s.grid
                .draft
                .as_ref()
                .unwrap()
                .value
                .update(cx, |e, cx| e.set_value(updated, w, cx));
            s.stage_cell_draft(cx);
            assert_eq!(s.changes.len(), 1, "{:?}", s.error);
            assert_eq!(
                serde_json::to_value(s.query_plan().unwrap().result()).unwrap(),
                proof
            );
            s.select_grid_cell(visible[0], 1, false, cx);
            s.select_grid_cell(visible[1], 3, true, cx);
            s.grid.lossless = true;
            s.copy_grid(false, cx);
            let text = cx.read_from_clipboard().unwrap().text().unwrap();
            let parsed =
                grid::parse_tsv(&text, ClipboardDialect::Rowboat, GridLimits::default()).unwrap();
            assert_eq!(
                parsed.rows(),
                &[
                    vec![Cell::Text(updated.into()), Cell::Null, Cell::Binary(vec![])],
                    vec![
                        Cell::Text("keep-a".into()),
                        Cell::Text("é".into()),
                        Cell::Binary(vec![0, 255])
                    ],
                ]
            );
            s.grid.lossless = false;
            s.copy_grid(false, cx);
            let plain = grid::parse_tsv(
                &cx.read_from_clipboard().unwrap().text().unwrap(),
                ClipboardDialect::Spreadsheet,
                GridLimits::default(),
            )
            .unwrap();
            assert_eq!(plain.rows()[0][0], Cell::Text(updated.into()));
            assert_eq!(plain.rows()[0][1].display(), Cell::Null.display());
            assert_eq!(
                plain.rows()[1][2].display(),
                Cell::Binary(vec![0, 255]).display()
            );
            assert_eq!(
                serde_json::to_value(s.query_plan().unwrap().result()).unwrap(),
                proof
            );
            s.review_pending(cx);
            assert!(s.query_edit.review);
            let sql = s.query_plan().unwrap().preview_changes(&s.changes).unwrap();
            assert!(sql.contains("UPDATE") && sql.contains("keep-z"));
            s.apply_changes(cx);
        })
    })
    .unwrap();
    let ack = commands
        .try_iter()
        .find_map(|c| match c {
            crate::workspace_shell::Command::PersistApply { ack, .. } => Some(ack),
            _ => None,
        })
        .expect("durable intent acknowledgment");
    let db = cx.read(|cx| s.read(cx).database.clone().unwrap());
    assert_eq!(
        runtime
            .handle()
            .block_on(db.query("SELECT label FROM items WHERE id=3", 1))
            .unwrap()[0]
            .rows[0][0]
            .display(),
        "keep-z"
    );
    ack.send(Err("recovery storage unavailable".into()))
        .unwrap();
    settle(cx, w, &s);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.error.as_deref().unwrap().contains("No edits submitted"));
            assert!(!s.changes.is_empty());
            assert!(s.query_plan().is_some());
            assert!(s.recovery.detached.is_empty());
            s.apply_changes(cx);
        })
    });
    let retry = commands
        .try_iter()
        .find_map(|c| match c {
            crate::workspace_shell::Command::PersistApply { ack, .. } => Some(ack),
            _ => None,
        })
        .expect("retry requires a fresh durable intent");
    assert_eq!(
        runtime
            .handle()
            .block_on(db.query("SELECT label FROM items WHERE id=3", 1))
            .unwrap()[0]
            .rows[0][0]
            .display(),
        "keep-z"
    );
    retry.send(Ok(())).unwrap();
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.error.is_none(), "{:?}", s.error);
        assert!(s.changes.is_empty());
        assert!(s.query_plan().is_none());
        assert!(s.query_edit_notice().contains("stale"));
        assert_eq!(
            s.shared.borrow().state.history.len(),
            2,
            "No editor SQL replay"
        );
    });
    let actual = runtime
        .handle()
        .block_on(db.query("SELECT id,label,secret FROM items ORDER BY id", 10))
        .unwrap();
    assert_eq!(
        actual[0].rows.len(),
        3,
        "The replacement editor DELETE was not executed"
    );
    assert_eq!(actual[0].rows[0][1].display(), "keep-a");
    assert_eq!(actual[0].rows[1][1].display(), "omit");
    assert_eq!(actual[0].rows[2][1].display(), updated);
    assert_eq!(actual[0].rows[2][2].display(), "third");
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn pass13_completed_statements_keep_affected_and_time_after_later_error(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 133, runtime.handle());
    connect(cx, w, &s, &dir.path().join("error.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE effects(id INTEGER PRIMARY KEY); INSERT INTO effects VALUES(1); SELECT 42 AS empty WHERE 0; SELECT * FROM missing_pass13_table",
    );
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.tabs[0].results.len(), 3);
        assert!(
            s.tabs[0]
                .error
                .as_ref()
                .unwrap()
                .contains("missing_pass13_table")
        );
        for index in [0, 1] {
            let view = statement(s, index);
            assert!(view.complete);
            assert_eq!(view.icon, "✓");
            assert!(view.message.contains(if index == 1 {
                "1 row affected"
            } else {
                "0 rows affected"
            }));
            assert_eq!(view.notice, "Result complete · query failed");
            assert_eq!(
                view.timing,
                format!("{} ms SQL/fetch", s.tabs[0].results[index].elapsed_ms)
            );
            assert!(!view.message.contains("commit") && !view.message.contains("incomplete"));
        }
        assert!(s.tabs[0].results[2].rows.is_empty());
        assert_eq!(s.tabs[0].results[2].columns[0].name, "empty");
        let timing = s.tabs[0]
            .query_progress
            .as_ref()
            .unwrap()
            .timing
            .as_ref()
            .unwrap();
        assert!(timing.total_ms.is_some() && timing.context_ms.is_some());
    });
    cx.update_window(w, |_, w, cx| w.draw(cx).clear(cx))
        .unwrap();
    assert!(
        VisualTestContext::from_window(w, cx)
            .debug_bounds("statement-result")
            .is_some()
    );
    let db = cx.read(|cx| s.read(cx).database.clone().unwrap());
    assert_eq!(
        runtime
            .handle()
            .block_on(db.query("SELECT count(*) FROM effects", 1))
            .unwrap()[0]
            .rows[0][0]
            .display(),
        "1"
    );
    // Completion does not imply COMMIT: a caller transaction can still roll back.
    run(
        cx,
        w,
        &s,
        "BEGIN; INSERT INTO effects VALUES(2); SELECT * FROM missing_pass13_table",
    );
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.transaction_known && s.transaction);
        assert!(statement(s, 1).complete);
        assert!(!statement(s, 1).message.contains("commit"));
    });
    run(cx, w, &s, "ROLLBACK");
    assert_eq!(
        runtime
            .handle()
            .block_on(db.query("SELECT count(*) FROM effects", 1))
            .unwrap()[0]
            .rows[0][0]
            .display(),
        "1"
    );
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn pass13_completed_write_survives_later_cancellation_and_reuse(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 134, runtime.handle());
    connect(cx, w, &s, &dir.path().join("cancel.sqlite"));
    run(cx, w, &s, "CREATE TABLE effects(id INTEGER PRIMARY KEY)");
    cx.update_window(w, |_, w, cx| s.update(cx, |s, cx| {
        s.tabs[0].editor.update(cx, |e, cx| e.set_value("INSERT INTO effects VALUES(1); WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT sum(x) FROM n", w, cx));
        s.run_query_scope(rowboat_core::execution::RunScope::All, false, cx);
    })).unwrap();
    let mut completed = false;
    for _ in 0..600 {
        completed = cx
            .update_window(w, |_, w, cx| {
                s.update(cx, |s, cx| {
                    s.poll(w, cx);
                    !s.tabs[0].results.is_empty() && statement(s, 0).complete
                })
            })
            .unwrap();
        if completed {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(completed, "INSERT ResultEnd must precede cancellation");
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            let view = statement(s, 0);
            assert!(view.complete && view.message.contains("1 row affected"));
            assert_eq!(view.notice, "Result complete · query still running");
            s.cancel(cx);
            assert_eq!(s.query_wait_label(), Some("Cancelling…"));
            assert!(s.busy);
            if s.tabs[0].results.len() > 1 {
                s.select_result(1, cx);
            }
        })
    });
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        let view = statement(s, 0);
        assert!(view.complete && view.message.contains("1 row affected"));
        assert_eq!(view.notice, "Result complete · query cancelled");
        assert_eq!(s.visible_status(), "Query cancelled · 1 complete result");
        assert!(s.query_wait_label().is_none());
        assert!(s.transaction_known && !s.transaction);
        if s.tabs[0].results.len() > 1 {
            assert!(!statement(s, 1).complete);
            assert!(statement(s, 1).notice.contains("Incomplete"));
        }
    });
    run(cx, w, &s, "SELECT count(*) FROM effects");
    cx.read(|cx| {
        let s = s.read(cx);
        assert!(s.error.is_none(), "{:?}", s.error);
        assert_eq!(first_column(s), ["1"]);
    });
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn pass13_copy_small_rectangle_from_large_result_and_reject_payload_limit(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 135, runtime.handle());
    connect(cx, w, &s, &dir.path().join("copy.sqlite"));
    cx.update(|cx| s.update(cx, |s, _| s.state.preferences.query_row_limit = 2048));
    run(
        cx,
        w,
        &s,
        "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1024) SELECT x, zeroblob(32768) AS payload FROM n",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.error.is_none(), "{:?}", s.error);
            assert_eq!(s.current_result().unwrap().rows.len(), 1024);
            s.select_grid_cell(1023, 0, false, cx);
            s.copy_grid(false, cx);
            assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "1024");
            s.select_grid_cell(0, 1, false, cx);
            s.select_grid_cell(1023, 1, true, cx);
            s.copy_grid(false, cx);
            assert!(s.error.as_ref().unwrap().contains("limits"));
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                "1024",
                "Failed copy preserves clipboard"
            );
        })
    });
    cx.update(|cx| s.update(cx, |s, _| s.state.preferences.query_row_limit = 10_002));
    run(
        cx,
        w,
        &s,
        "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<10001) SELECT x FROM n",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert!(s.error.is_none(), "{:?}", s.error);
            assert_eq!(s.current_result().unwrap().rows.len(), 10_001);
            s.select_grid_cell(0, 0, false, cx);
            s.select_grid_cell(10_000, 0, true, cx);
            s.copy_grid(false, cx);
            assert!(s.error.as_ref().unwrap().contains("limits"));
            assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "1024");
        })
    });
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}

#[gpui_kit::test]
fn pass13_table_copy_uses_staged_values_and_name_based_server_sort(cx: &mut TestAppContext) {
    let runtime = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 136, runtime.handle());
    connect(cx, w, &s, &dir.path().join("table.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE items(id INTEGER PRIMARY KEY,label TEXT); INSERT INTO items VALUES(1,'zulu'),(2,'alpha')",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.open_table(
                TableRef {
                    schema: "main".into(),
                    name: "items".into(),
                },
                cx,
            )
        })
    });
    settle(cx, w, &s);
    cx.update(|cx| s.update(cx, |s, cx| s.sort_grid_column(1, cx)));
    settle(cx, w, &s);
    cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["2", "1"]));
    cx.update(|cx| s.update(cx, |s, cx| s.sort_grid_column(1, cx)));
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(first_column(s), ["1", "2"]);
        assert_eq!(s.grid_sort_arrow(1, "label"), " ↓");
        assert_eq!(s.browse_request.sort, Some(("label".into(), false)));
    });
    cx.update(|cx| s.update(cx, |s, cx| s.sort_grid_column(1, cx)));
    settle(cx, w, &s);
    cx.update_window(w, |_, w, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(first_column(s), ["2", "1"]);
            assert_eq!(s.browse_request.sort, Some(("label".into(), true)));
            assert_eq!(s.grid_sort_arrow(1, "label"), " ↑");
            s.select_grid_cell(0, 1, false, cx);
            s.begin_cell_edit(w, cx);
            s.grid
                .draft
                .as_ref()
                .unwrap()
                .value
                .update(cx, |e, cx| e.set_value("edited é", w, cx));
            s.stage_cell_draft(cx);
            assert_eq!(s.changes.len(), 1);
            s.copy_grid(true, cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap(),
                "2\tedited é"
            );
            assert_eq!(
                s.table_result.rows[0][1].display(),
                "alpha",
                "Copy never rewrites raw originals"
            );
            cx.write_to_clipboard(ClipboardItem::new_string("".into()));
        })
    })
    .unwrap();
    cx.update_window(w, |_, w, _| w.remove_window()).unwrap();
}
#[gpui_kit::test]
fn investigation_table_documents_and_relationship_history_verify_the_row(cx: &mut TestAppContext) {
    use rowboat_core::RelationshipDirection::*;
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 260, rt.handle());
    connect(cx, w, &s, &dir.path().join("history.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE parent(id INTEGER PRIMARY KEY, label TEXT);
        CREATE TABLE child(id INTEGER PRIMARY KEY,p INTEGER REFERENCES parent(id), note TEXT);
        INSERT INTO parent VALUES (1,'one'),(2,'two');
        INSERT INTO child VALUES(7,2,'note'),(6,1,'other'),(9,2,'note'),(3,2,'aaa');",
    );
    let table = |name: &str| TableRef {
        schema: "main".into(),
        name: name.into(),
    };
    let open = |cx: &mut TestAppContext, name: &str| {
        cx.update(|cx| s.update(cx, |s, cx| s.open_table(table(name), cx)));
        settle(cx, w, &s);
    };
    let preview = |cx: &mut TestAppContext, name: &str| {
        cx.update(|cx| s.update(cx, |s, cx| s.open_table_as(table(name), true, cx)));
        settle(cx, w, &s);
    };
    preview(cx, "parent");
    preview(cx, "child");
    cx.read(|cx| {
        assert_eq!(s.read(cx).table_documents(), [table("child")]);
        assert_eq!(s.read(cx).table_tabs.preview, Some(0));
    });
    open(cx, "child");
    cx.read(|cx| assert_eq!(s.read(cx).table_tabs.preview, None));
    for (i, extend) in [(1, false), (2, true)] {
        cx.update(|cx| s.update(cx, |s, cx| s.change_order(Some(i), extend, cx)));
        settle(cx, w, &s);
    }
    cx.update_window(w, |_, win, cx| {
        s.update(cx, |s, cx| {
            assert_eq!(first_column(s), ["6", "3", "7", "9"]);
            s.select_grid_cell(2, 2, false, cx);
            s.widths = vec![95., 170., 234.];
            s.grid.auto_last_width = None;
            s.column_layout_mut().freeze = true;
            s.column_layout_mut().hidden.insert(1);
            s.toggle_record_inspector(win, cx);
        })
    })
    .unwrap();
    preview(cx, "parent");
    open(cx, "child");
    preview(cx, "child");
    cx.read(|cx| assert_eq!(s.read(cx).table_tabs.preview, Some(1)));
    open(cx, "parent");
    open(cx, "child");
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.table_documents(), [table("child"), table("parent")]);
        assert_eq!(s.browse_request.then_by, [("note".into(), true)]);
        assert_eq!(s.selected_cell(), Some((2, 2)));
        assert_eq!(s.widths[2], 234.);
        assert_eq!(s.column_order(), (vec![0, 2], 1));
        assert!(s.record_panel_open());
    });
    let follow = |cx: &mut TestAppContext, direction| {
        cx.update_window(w, |_, win, cx| {
            s.update(cx, |s, cx| s.show_relationships(win, cx))
        })
        .unwrap();
        settle(cx, w, &s);
        cx.update(|cx| s.update(cx, |s, cx| s.navigate_relationship(0, direction, cx)));
        settle(cx, w, &s);
    };
    follow(cx, Referenced);
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            assert_eq!(first_column(s), ["2"]);
            s.select_grid_cell(0, 1, false, cx);
        })
    });
    follow(cx, Referencing);
    let step = |cx: &mut TestAppContext, forward: bool| {
        cx.update(|cx| s.update(cx, |s, cx| s.navigate_table_history(forward, cx)));
        settle(cx, w, &s);
    };
    cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["3", "7", "9"]));
    step(cx, false);
    cx.read(|cx| assert_eq!(s.read(cx).selected_cell(), Some((0, 1))));
    step(cx, false);
    cx.read(|cx| assert_eq!(s.read(cx).selected_cell(), Some((2, 2))));
    step(cx, true);
    step(cx, true);
    cx.read(|cx| assert_eq!(first_column(s.read(cx)), ["3", "7", "9"]));
    let db = cx.read(|cx| s.read(cx).database.clone().unwrap());
    rt.handle()
        .block_on(db.query(
            "UPDATE parent SET label='changed' WHERE id=2;DELETE FROM child WHERE id=7",
            0,
        ))
        .unwrap();
    step(cx, false);
    cx.read(|cx| assert_eq!(s.read(cx).selected_cell(), None));
    step(cx, false);
    cx.read(|cx| assert_eq!(s.read(cx).selected_cell(), None));
    cx.update_window(w, |_, win, _| win.remove_window())
        .unwrap();
}

#[gpui_kit::test]
fn investigation_local_order_and_visibility_belong_to_one_result(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 261, rt.handle());
    connect(cx, w, &s, &dir.path().join("local.sqlite"));
    run(
        cx,
        w,
        &s,
        "SELECT 3 AS id,2 AS n,0 AS n UNION ALL SELECT 2,1,5 UNION ALL SELECT 1,1,4;SELECT 7 AS id,8 AS n,9 AS n",
    );
    cx.update(|cx| {
        s.update(cx, |s, cx| {
            s.change_order(Some(1), false, cx);
            s.change_order(Some(2), true, cx);
            assert_eq!(first_column(s), ["1", "2", "3"]);
            s.tabs[0].results[0].columns[2].primary_key = true;
            s.column_layout_mut().freeze = true;
            s.select_grid_cell(0, 2, false, cx);
            s.select_grid_cell(0, 0, true, cx);
            s.copy_grid(false, cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap().trim(),
                "4\t1"
            );
            s.column_layout_mut().freeze = false;
            s.column_layout_mut().hidden.insert(1);
            s.select_grid_cell(0, 0, false, cx);
            s.select_grid_cell(0, 2, true, cx);
            s.copy_grid(false, cx);
            assert_eq!(
                cx.read_from_clipboard().unwrap().text().unwrap().trim(),
                "1\t4"
            );
            s.navigate_result(true, cx);
            assert_eq!(s.query_sort(), None);
            assert_eq!(s.column_order(), (vec![0, 1, 2], 0));
            s.navigate_result(false, cx);
            assert_eq!(s.grid_sort_arrow(2, "n"), " ↑2");
            assert_eq!(s.column_order(), (vec![0, 2], 0));
            s.change_order(None, false, cx);
            assert_eq!(first_column(s), ["3", "2", "1"]);
        })
    });
    cx.update_window(w, |_, win, _| win.remove_window())
        .unwrap();
}

#[gpui_kit::test]
fn investigation_quick_open_finds_attached_names_without_changing_context(cx: &mut TestAppContext) {
    let rt = crate::app_runtime::AppRuntime::new().unwrap();
    let dir = directory();
    let (w, s) = crate::workbench_tests::workspace(cx, 262, rt.handle());
    connect(cx, w, &s, &dir.path().join("catalog.sqlite"));
    run(
        cx,
        w,
        &s,
        "CREATE TABLE invoices(id INTEGER PRIMARY KEY); ATTACH DATABASE ':memory:' AS archive; CREATE TABLE archive.invoices(id INTEGER PRIMARY KEY); INSERT INTO archive.invoices VALUES (42)",
    );
    let count = cx.read(|cx| s.read(cx).shared.borrow().state.history.len());
    cx.update_window(w, |_, win, cx| {
        s.update(cx, |s, cx| {
            assert!(s.error.is_none(), "{:?}", s.error);
            s.show_palette(win, cx);
            s.quick_filter
                .update(cx, |input, cx| input.set_value("archive.invoices", win, cx));
            s.palette_filter_changed(win, cx);
        })
    })
    .unwrap();
    // The index is asynchronous but the keystroke path is entirely local.
    for _ in 0..100 {
        settle(cx, w, &s);
        if cx.read(|cx| {
            s.read(cx)
                .palette_items(cx)
                .iter()
                .any(|i| i.title == "archive.invoices")
        }) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    cx.update_window(w, |_, win, cx| {
        s.update(cx, |s, cx| {
            assert!(s.table.is_none());
            assert_eq!(s.palette_items(cx)[0].title, "archive.invoices");
            s.accept_quick_open(win, cx);
        })
    })
    .unwrap();
    settle(cx, w, &s);
    cx.read(|cx| {
        let s = s.read(cx);
        assert_eq!(s.namespace_scope(), Some("main"));
        assert_eq!(
            first_column(s),
            ["42"],
            "table={:?}, error={:?} status={} palette={}",
            s.table,
            s.error,
            s.status,
            s.quick_open
        );
        assert_eq!(s.shared.borrow().state.history.len(), count);
    });
    cx.update_window(w, |_, win, _| win.remove_window())
        .unwrap();
}
