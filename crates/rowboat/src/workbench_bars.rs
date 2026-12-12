//! One action row per surface. Keep execution, local filtering and session status separate.
use super::*;
use crate::chrome_ui::{Command, Menu};
use gpui_omarchy::IconName as I;
use rowboat_services::query_library::SqlDocument;

pub(crate) fn key_hint(key: &str) -> String {
    key.split('-')
        .map(|s| match s {
            "ctrl" => "Ctrl".into(),
            "shift" => "Shift".into(),
            "alt" => "Alt".into(),
            "space" => "Space".into(),
            "enter" => "↵".into(),
            other => other.to_uppercase(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl Workbench {
    pub(super) fn explorer_rail(
        &self,
        pager: Option<Div>,
        rows: Vec<AnyElement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.omarchy().clone();
        let title = action("explorer-home", "", false, true, cx, |s, w, cx| {
            s.choose_menu(Command::Database, w, cx)
        })
        .accessibility_label("Explorer")
        .justify_start()
        .flex_1()
        .px(px(7.))
        .gap(px(11.))
        .when(self.table_document().is_none(), |b| {
            b.debug_selector(|| "database-page".into())
        })
        .child(icon(I::PanelLeft))
        .child(
            div()
                .text_color(t.foreground)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(interface_size(cx) + px(1.))
                .child("Explorer"),
        );
        let filter = row()
            .id("explorer-find")
            .key_context("RowboatExplorer")
            .h(px(31.))
            .mx_3()
            .px_2()
            .gap_2()
            .rounded(px(6.))
            .flex_shrink_0()
            .bg(t.foreground.opacity(0.055))
            .child(icon(I::Search).size(px(14.)).text_color(t.secondary))
            .child(
                div().min_w_0().flex_1().child(
                    ui::input("explorer-search", &self.explorer_filter, window, cx)
                        .text_size(interface_size(cx) - px(0.5))
                        .p_0()
                        .h(px(27.))
                        .border_0()
                        .bg(transparent_black()),
                ),
            )
            .when(self.explorer_filter.read(cx).value().is_empty(), |d| {
                d.child(label(key_hint(&self.shortcut_label("quick_open")), cx))
            });
        let connected = self.database.is_some();
        column()
            .size_full()
            .bg(t.surface)
            .child(
                row()
                    .px_2()
                    .gap_0()
                    .h(px(49.))
                    .flex_shrink_0()
                    .child(title)
                    .child(icon_action(
                        "refresh-catalog",
                        I::RefreshCw,
                        "Refresh database objects",
                        connected && !self.busy,
                        cx,
                        |s, _, cx| s.refresh_catalog(cx),
                    ))
                    .child(icon_action(
                        "create-table",
                        I::Plus,
                        "Create table",
                        connected && !self.busy,
                        cx,
                        |s, w, cx| s.show_designer(w, cx),
                    )),
            )
            .child(filter)
            .when(connected, |d| {
                d.child(self.render_namespace_selector(cx)).children(pager)
            })
            .child(
                column()
                    .relative()
                    .flex_1()
                    .mb_2()
                    .overflow_hidden()
                    .when(connected, |d| {
                        d.child(
                            column()
                                .id("explorer-scroll")
                                .size_full()
                                .px_3()
                                .track_scroll(&self.explorer_scroll)
                                .overflow_y_scroll()
                                .children(rows),
                        )
                        .child(
                            ui::scrollbar(
                                "explorer-scrollbar",
                                gpui_kit::base::ScrollbarAxis::Vertical,
                                &self.explorer_scroll,
                                window,
                                cx,
                            )
                            .styles(|style| {
                                style
                                    .track(|t| t.width(px(12.)).bg(transparent_black()))
                                    .thumb(|t| t.inset(px(3.)).radius(px(3.)))
                            }),
                        )
                    }),
            )
            .child(
                column()
                    .px_3()
                    .pb(px(14.))
                    .gap(px(1.))
                    .flex_shrink_0()
                    .child(self.destination(
                        "saved-queries-page",
                        "Saved queries",
                        I::Bookmark,
                        Command::SavedQueries,
                        self.page == Page::History && self.saved_queries_view,
                        cx,
                    ))
                    .child(self.destination(
                        "history-page",
                        "History",
                        I::Clock,
                        Command::History,
                        self.page == Page::History && !self.saved_queries_view,
                        cx,
                    ))
                    .child(
                        row()
                            .gap_0()
                            .child(div().min_w_0().flex_1().child(self.destination(
                                "tools-page",
                                "Tools",
                                I::Wrench,
                                Command::Tools,
                                self.page == Page::Tools,
                                cx,
                            )))
                            .child(self.action_menu(
                                "tools-menu",
                                "More destinations",
                                Menu::Navigate,
                                cx,
                            )),
                    )
                    .child(div().mx_1().my_3().h(px(1.)).bg(t.border))
                    .child(self.destination(
                        "preferences-page",
                        "Preferences",
                        I::SlidersHorizontal,
                        Command::Preferences,
                        false,
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn compact_actions(&self) -> bool {
        self.viewport.width < px(1100.)
            || self.assistant.open
            || self.query_edit.review
            || self.page == Page::Table && self.table_page == TablePage::Changes
    }

    pub(super) fn editor_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let tab = &self.tabs[self.active_tab];
        let editor = tab.editor.read(cx);
        let selection = !editor.selected_range().is_empty();
        let text = editor.value();
        let t = cx.omarchy().clone();
        let disconnected = self.database.is_none()
            || tab.connection_id.as_ref() != self.profile.as_ref().map(|p| &p.id);
        let compact = self.compact_actions();
        let source = self.execution_source(tab.id);
        let error = source.filter(|s| s.error_offset.is_some());
        let ready = self.menu_enabled(
            if selection {
                Command::RunSelection
            } else {
                Command::RunCurrent
            },
            cx,
        ) && !text.trim().is_empty();
        let mut bar = row()
            .id("execution-scope")
            .debug_selector(|| "execution-scope".into())
            .gap_1()
            .px_4()
            .pb_2()
            .h(px(50.))
            .flex_shrink_0();
        if let Some(label) = self.query_wait_label() {
            bar = bar.child(
                div()
                    .id("query-wait")
                    .debug_selector(|| "query-wait".into())
                    .text_color(t.secondary)
                    .text_size(px(13.))
                    .child(label),
            );
        } else if self.busy && disconnected {
            bar = bar.child(label("Connecting…", cx));
        } else if self.busy {
            bar = bar.child(
                action(
                    "cancel-query",
                    "Cancel",
                    false,
                    self.database.is_some() && !self.transfer_running,
                    cx,
                    |s, _, cx| s.cancel(cx),
                )
                .debug_selector(|| "cancel-query".into())
                .child(icon(I::Square).size(px(12.))),
            );
        } else if disconnected {
            bar = bar.child(
                action(
                    "connect-workspace",
                    if tab.connection_id.is_none() && self.database.is_some() {
                        "Use active connection"
                    } else {
                        "Connect workspace"
                    },
                    true,
                    true,
                    cx,
                    |s, w, cx| s.connect_workspace(w, cx),
                )
                .debug_selector(|| "connect-workspace".into()),
            );
        } else {
            let name = if selection {
                "Run selection"
            } else {
                "Run current"
            };
            let scope = if selection {
                Ok(editor.selected_range())
            } else {
                self.current_execution_range(cx)
            };
            let hint = match scope {
                Ok(range) => format!(
                    "{name} · {}",
                    crate::execution_ui::range_label(&text, &range)
                ),
                Err(e) => format!("{} · select SQL or use Run all", e.message),
            };
            bar = bar.child(
                row()
                    .gap_0()
                    .flex_shrink_0()
                    .child(ui::with_tooltip(
                        action("run-query", "", true, ready, cx, |s, _, cx| s.run_query(cx))
                            .accessibility_label(name)
                            .debug_selector(|| "run-current".into())
                            .rounded_r_none()
                            .h(px(30.))
                            .px_3()
                            .gap_2()
                            .child(
                                svg()
                                    .path(crate::brand::RUN_PATH)
                                    .size(px(14.))
                                    .text_color(t.background),
                            )
                            .child(name),
                        hint,
                    ))
                    .child(div().w(px(1.)).h(px(30.)).bg(t.secondary))
                    .child(self.action_menu("run-menu", "Execution scope", Menu::Run, cx)),
            );
            if !compact && error.is_none() {
                bar = bar.child(
                    label(key_hint(&self.shortcut_label("run_query")), cx)
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .ml_2()
                        .mr_4(),
                );
            }
        }
        if let Some(source) = error {
            bar = bar.child(
                action(
                    "goto-query-error",
                    "Go to error",
                    false,
                    source.editor_snapshot == text
                        && source.session_generation == self.session_generation,
                    cx,
                    |s, w, cx| s.reveal_execution_error(w, cx),
                )
                .debug_selector(|| "goto-query-error".into())
                .text_color(t.danger),
            );
        } else if self.error.is_some()
            && !text.is_empty()
            && self.current_execution_range(cx).is_err()
        {
            bar = bar.child(
                action(
                    "reveal-current-sql",
                    "Locate issue",
                    false,
                    true,
                    cx,
                    |s, w, cx| s.reveal_current_execution(w, cx),
                )
                .debug_selector(|| "reveal-current-sql".into())
                .text_color(t.danger),
            );
        } else if !compact
            || self.viewport.width >= px(960.) && !self.query_edit.review && !self.assistant.open
        {
            for (id, title, command) in [
                ("explain", "Explain", Command::Explain),
                ("format", "Format", Command::Format),
            ] {
                bar = bar.child(action(
                    id,
                    title,
                    false,
                    self.menu_enabled(command, cx),
                    cx,
                    move |s, w, cx| s.choose_menu(command, w, cx),
                ));
            }
        }
        let file = matches!(
            self.library.documents.get(&tab.id),
            Some(SqlDocument::File { .. })
        );
        bar.child(div().flex_1())
            .child(
                row()
                    .gap_0()
                    .child(
                        action(
                            "library-save-query",
                            "",
                            false,
                            self.menu_enabled(Command::Favorite, cx),
                            cx,
                            move |s, w, cx| {
                                if file {
                                    s.save_library_file(false, cx)
                                } else {
                                    s.save_library_query(w, cx)
                                }
                            },
                        )
                        .accessibility_label(if file { "Save file" } else { "Save query" })
                        .px_1()
                        .child(icon(I::Save).size(px(14.)))
                        .when(!compact, |b| b.child("Save")),
                    )
                    .child(self.action_menu("save-menu", "Save options", Menu::Save, cx)),
            )
            .when(!compact, |bar| bar.child(div().w(px(14.))))
            .child(self.action_menu("query-menu", "Query actions", Menu::Query, cx))
            .into_any_element()
    }

    pub(super) fn table_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.omarchy().clone();
        let free = !self.busy && !self.has_row_draft();
        let reviewing = self.table_page == TablePage::Changes;
        let narrow = self.viewport.width < px(1100.) || self.assistant.open;
        let mut bar = row().gap_1().h(px(46.)).flex_shrink_0().pl_4().pr_3();
        for (id, title, page) in [
            ("table-content", "Data", TablePage::Content),
            ("table-structure", "Structure", TablePage::Structure),
        ] {
            let active = self.table_page == page || reviewing && page == TablePage::Content;
            bar = bar.child(
                action(id, title, false, free, cx, move |s, w, cx| {
                    s.table_page = page;
                    if page == TablePage::Content {
                        if s.table_result.columns.is_empty() && s.changes.is_empty() {
                            s.refresh_table(cx);
                        }
                        w.focus(&s.grid_focus, cx);
                    }
                    cx.notify();
                })
                .when(active, |b| {
                    b.bg(t.hover_fill())
                        .text_color(t.foreground)
                        .font_weight(FontWeight::SEMIBOLD)
                }),
            );
        }
        if !(narrow && reviewing) {
            bar = bar.child(
                action(
                    "table-diagram",
                    "Diagram",
                    false,
                    free && self.database.is_some() && self.changes.is_empty(),
                    cx,
                    |s, w, cx| s.show_diagram(w, cx),
                )
                .debug_selector(|| "table-diagram".into()),
            );
        }
        bar = bar.child(div().flex_1());
        if !reviewing && !self.changes.is_empty() {
            bar = bar.child(
                action(
                    "review-pending",
                    format!("Review {}", self.changes.len()),
                    true,
                    free,
                    cx,
                    |s, _, cx| s.review_pending(cx),
                )
                .debug_selector(|| "review-pending".into()),
            );
        }
        if self.table_page == TablePage::Structure {
            return bar.into_any_element();
        }
        if !reviewing || !narrow {
            bar = bar
                .child(icon_action(
                    "refresh-table",
                    I::RefreshCw,
                    "Refresh table",
                    free && self.changes.is_empty(),
                    cx,
                    |s, _, cx| s.refresh_table(cx),
                ))
                .child(
                    action(
                        "insert-row",
                        "",
                        false,
                        free && self.grid_writable(),
                        cx,
                        |s, w, cx| s.edit_row(true, w, cx),
                    )
                    .accessibility_label("Add row")
                    .child(icon(I::Plus))
                    .when(!narrow, |b| b.child("Row")),
                )
                .when(!reviewing || free, |d| {
                    d.child(self.render_record_toolbar(window, cx))
                })
                .child(self.action_menu("transfer-menu", "Export and import", Menu::Transfer, cx));
        }
        bar.child(self.action_menu("selection-menu", "Selection actions", Menu::Selection, cx))
            .into_any_element()
    }

    pub(crate) fn find_in_result(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_origin != self.current_origin() {
            self.result_filter
                .update(cx, |e, cx| e.set_value("", window, cx));
        }
        self.find_origin = self.current_origin();
        self.pending_focus = Some(self.result_filter.read(cx).focus_handle(cx));
        cx.notify();
    }

    pub(super) fn close_result_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_origin = None;
        self.result_filter
            .update(cx, |e, cx| e.set_value("", window, cx));
        self.selected = None;
        window.focus(&self.grid_focus, cx);
        cx.notify();
    }

    pub(super) fn result_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.omarchy().clone();
        let tab = &self.tabs[self.active_tab];
        let Some(result) = self.current_result() else {
            return div().into_any_element();
        };
        let progress = tab.query_progress.as_ref();
        let mut count =
            crate::query_stream_ui::result_row_count(progress, tab.result_index, result);
        let (timing, notice) = crate::query_stream_ui::result_presentation(
            progress,
            tab.result_index,
            result,
            self.query_running_for(tab.id),
        );
        let previous = progress.is_some_and(|p| p.previous);
        let source = self.execution_source(tab.id).filter(|_| !previous);
        let changed = source.is_some_and(|s| s.editor_snapshot != tab.editor.read(cx).value());
        let context = self
            .namespace
            .result_context
            .get(&tab.id)
            .cloned()
            .unwrap_or_default();
        let mut detail = progress
            .and_then(|p| p.timing.as_ref())
            .map(|v| v.detail())
            .unwrap_or_else(|| timing.clone());
        if let Some(src) = source {
            detail.push_str(&format!(
                "\n{context}\n{:?} · {} · {}",
                src.scope,
                crate::execution_ui::range_label(&src.editor_snapshot, &src.source_range),
                src.started_at.format("%H:%M:%S")
            ));
        }
        let find = self.find_origin.is_some() && self.find_origin == self.current_origin();
        if find && !self.loaded_find(cx).is_empty() {
            count = format!(
                "{} of {}",
                self.visible_grid_rows(cx).len(),
                result.rows.len()
            );
        }
        let hidden = self.column_layout().hidden.len();
        if hidden > 0 {
            count.push_str(&format!(" · {hidden} hidden"));
        }
        let compact = self.compact_actions() || find || self.record_panel_open();
        let multiple = tab.results.len() > 1;
        let title = source
            .and_then(|s| s.table_label.as_deref())
            .filter(|name| !name.is_empty())
            .map(|name| {
                let mut label = name.to_string();
                if let Some(first) = label.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                label
            })
            .unwrap_or_else(|| "Results".into());
        let mut bar = row()
            .h(px(44.))
            .px_3()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(t.border)
            .child(icon(I::Table).size(px(15.)).mx_1());
        if multiple {
            let owner = cx.weak_entity();
            let route = self.tx.route;
            let id = tab.id;
            let run = progress.map(|p| p.run);
            let choices = tab
                .results
                .iter()
                .enumerate()
                .map(|(i, result)| {
                    let name = progress.map_or_else(
                        || {
                            format!(
                                "{} · {}",
                                i + 1,
                                crate::query_stream_ui::result_row_count(None, i, result)
                            )
                        },
                        |p| p.result_label(i, result, tab.metadata_incomplete.contains(&i)),
                    );
                    ui::MenuItem::new(name).checked(i == tab.result_index)
                })
                .collect();
            bar = bar.child(ui::menu(
                "result-destinations",
                action(
                    "select-result",
                    "",
                    false,
                    !self.has_row_draft(),
                    cx,
                    |_, _, _| {},
                )
                .debug_selector(|| "select-result".into())
                .accessibility_label("Choose query result")
                .px_1()
                .gap_1()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{} / {}", tab.result_index + 1, tab.results.len()))
                .child(icon(I::ChevronDown).size(px(12.))),
                choices,
                move |index, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        let tab = &s.tabs[s.active_tab];
                        if route == s.tx.route
                            && tab.id == id
                            && run == tab.query_progress.as_ref().map(|p| p.run)
                        {
                            s.select_result(index, cx);
                        }
                    });
                },
            ));
            for (id, forward, glyph, title) in [
                ("previous-result", false, I::ChevronLeft, "Previous result"),
                ("next-result", true, I::ChevronRight, "Next result"),
            ] {
                bar = bar.child(icon_action(
                    id,
                    glyph,
                    title,
                    !self.has_row_draft(),
                    cx,
                    move |s, _, cx| s.navigate_result(forward, cx),
                ));
            }
        } else {
            bar = bar.child(
                div()
                    .text_size(interface_size(cx))
                    .font_weight(FontWeight::SEMIBOLD)
                    .max_w(px(150.))
                    .truncate()
                    .child(title),
            );
        }
        bar = bar.child(ui::with_tooltip(
            label(
                format!("{count}   ·   {}", timing.trim_end_matches(" SQL/fetch")),
                cx,
            )
            .id("query-timing-detail")
            .debug_selector(|| "query-timing-detail".into())
            .truncate()
            .text_size(px(12.5))
            .ml(px(if compact { 8. } else { 14. }))
            .mr(px(if compact { 8. } else { 23. })),
            detail,
        ));
        if changed {
            bar = bar.child(label("SQL changed", cx).text_color(t.warning));
        }
        if let Some(entry) = self.query_entry().filter(|e| e.stale) {
            bar = bar.child(ui::with_tooltip(
                label("Stale result", cx)
                    .id("stale-result")
                    .text_color(t.warning),
                entry.reason.clone(),
            ));
        }
        if !compact && !result.columns.is_empty() && !multiple {
            let writable = self.grid_writable();
            let notice = if !writable && self.menu_enabled(Command::RunResultForEditing, cx) {
                self.action_menu(
                    "run-for-editing",
                    "Grid: view only · editing options",
                    Menu::EditResult,
                    cx,
                )
            } else {
                let reason = if !writable
                    && self.run_for_editing_enabled()
                    && self.matching_result_scope(cx).is_none()
                {
                    "Rerun requires the same single-table SELECT, parameters and session. Use Query → Run for editing for new SQL.".into()
                } else {
                    self.query_edit_notice()
                };
                ui::with_tooltip(
                    row()
                        .id("query-edit-notice")
                        .debug_selector(|| "query-edit-notice".into())
                        .text_color(t.secondary)
                        .when(!writable, |d| d.child(icon(I::Lock).size(px(13.))))
                        .child(label(
                            if writable {
                                "Grid: editable"
                            } else {
                                "Grid: view only"
                            },
                            cx,
                        )),
                    reason,
                )
                .into_any_element()
            };
            bar = bar.child(notice);
        }
        bar = bar.child(div().flex_1());
        if !self.changes.is_empty() && !self.query_edit.review {
            bar = bar.child(
                action(
                    "review-query-pending",
                    format!("Review {}", self.changes.len()),
                    true,
                    !self.busy && !self.has_row_draft(),
                    cx,
                    |s, _, cx| s.review_pending(cx),
                )
                .debug_selector(|| "review-query-pending".into()),
            );
        }
        if find {
            bar = bar
                .child(
                    div()
                        .id("result-find")
                        .w(px(164.))
                        .capture_action(cx.listener(|s, _: &Dismiss, w, cx| {
                            cx.stop_propagation();
                            s.close_result_find(w, cx);
                        }))
                        .capture_action(cx.listener(
                            |s, _: &gpui_kit::base::input::Escape, w, cx| {
                                cx.stop_propagation();
                                s.close_result_find(w, cx);
                            },
                        ))
                        .child(ui::input("result-filter", &self.result_filter, window, cx)),
                )
                .child(icon_action(
                    "close-find",
                    I::Close,
                    "Clear find",
                    true,
                    cx,
                    |s, w, cx| s.close_result_find(w, cx),
                ));
        } else {
            bar = bar.child(
                div()
                    .debug_selector(|| "find-result".into())
                    .child(icon_action(
                        "find-result",
                        I::Search,
                        "Find in loaded rows",
                        !self.has_row_draft(),
                        cx,
                        Self::find_in_result,
                    )),
            );
        }
        if self.results.pins.is_empty() && !self.review_visible() {
            bar = bar.child(ui::with_tooltip(
                action(
                    "results-pin",
                    "",
                    false,
                    !self.busy && !self.close_requested,
                    cx,
                    |s, _, cx| s.pin_current_result(cx),
                )
                .accessibility_label("Pin database result")
                .debug_selector(|| "results-pin".into())
                .size(px(28.))
                .p_1()
                .child(icon(I::Pin).size(px(15.))),
                "Pin database result",
            ));
        }
        let bar = bar
            .when(!self.review_visible(), |d| {
                d.child(self.render_record_toolbar(window, cx))
            })
            .child(self.action_menu("transfer-menu", "Export and import", Menu::Transfer, cx))
            .child(self.action_menu("selection-menu", "Selection actions", Menu::Selection, cx));
        column()
            .flex_shrink_0()
            .child(bar)
            .when(
                !notice.is_empty() && !result.columns.is_empty() && tab.show_result_notice(result),
                |d| d.child(label(notice, cx).text_color(t.warning).px_3().py_1()),
            )
            .into_any_element()
    }

    pub(super) fn status_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.omarchy().clone();
        let retired = self.database.as_ref().is_some_and(|d| d.is_retired());
        let connected = self.database.is_some() && !retired;
        let read_only = self.profile.as_ref().is_some_and(|p| p.read_only);
        let engine = self
            .profile
            .as_ref()
            .map_or("SQL", |p| p.engine.descriptor().name);
        let free = !self.busy && !self.has_row_draft() && self.changes.is_empty();
        let mut bar = row()
            .h(px(38.))
            .px_3()
            .border_t_1()
            .border_color(t.border)
            .text_size(px(12.))
            .text_color(t.secondary)
            .flex_shrink_0()
            .child(ui::with_tooltip(
                action(
                    "reconnect-workspace",
                    "",
                    false,
                    self.reconnect_available(),
                    cx,
                    |s, w, cx| s.reconnect(w, cx),
                )
                .accessibility_label("Reconnect…")
                .debug_selector(|| "reconnect-workspace".into())
                .gap_2()
                .px_1()
                .text_size(px(12.))
                .child(icon(I::Database).size(px(14.)))
                .child(engine),
                "Reconnect…",
            ))
            .child("·")
            .child(
                div()
                    .when(read_only, |d| {
                        d.debug_selector(|| "connection-read-only".into())
                            .text_color(t.accent)
                    })
                    .child(if retired {
                        "Reconnect required"
                    } else if !connected {
                        "Offline"
                    } else if read_only {
                        "Read only"
                    } else {
                        "Read & write"
                    }),
            );
        if connected && !self.namespace.known && self.namespace.verifying_tab.is_none() {
            bar = bar.child(label("Context unverified", cx).text_color(t.warning));
        }
        if let Some(schema) = self
            .namespace
            .snapshot
            .as_ref()
            .and_then(|s| s.current_schema.as_ref())
            .filter(|s| Some(s.as_str()) != self.namespace_scope())
        {
            bar = bar.child(label(format!("SQL: {schema}"), cx));
        }
        let table = self.page == Page::Table
            && self.table.is_some()
            && self.table_page != TablePage::Structure
            && !self.results_read_only();
        let status = self.visible_status();
        let normal = status.starts_with("Finished") && !status.contains(" results · ")
            || status.starts_with("Fetched")
            || status.starts_with("Loaded")
            || status.starts_with("Connected")
            || status.starts_with("Ready")
            || table && status.contains("row changes staged")
            || table
                && self
                    .table
                    .as_ref()
                    .is_some_and(|r| status.starts_with(&format!("{}.{} · ", r.schema, r.name)));
        if self.busy {
            bar = bar.child(crate::loading_ui::status(window, cx));
        }
        let show = self.busy || !normal;
        bar = bar.child(ui::with_tooltip(
            div()
                .id("session-status")
                .flex_1()
                .min_w_0()
                .truncate()
                .when(show, |d| d.child(status.clone())),
            status,
        ));
        if table {
            let offset = self.browse_request.offset;
            let limit = self.browse_request.limit as u64;
            let n = self.table_result.rows.len() as u64;
            let more = self.table_result.truncated;
            let enabled = free && self.changes.is_empty();
            bar = bar
                .child(div().text_color(t.foreground).child(if n == 0 {
                    "0 rows".into()
                } else {
                    format!("Rows {}–{}", offset + 1, offset + n)
                }))
                .when(more, |d| {
                    d.child(if n < limit {
                        label("Partial · retention limit", cx).text_color(t.warning)
                    } else {
                        label("More available", cx)
                    })
                })
                .child(icon_action(
                    "previous-page",
                    I::ChevronLeft,
                    "Previous page",
                    enabled && offset > 0,
                    cx,
                    |s, _, cx| {
                        s.browse_request.offset = s
                            .browse_request
                            .offset
                            .saturating_sub(s.browse_request.limit as u64);
                        s.refresh_table(cx);
                    },
                ))
                .child(icon_action(
                    "next-page",
                    I::ChevronRight,
                    "Next page",
                    enabled && more && n == limit,
                    cx,
                    move |s, _, cx| {
                        s.browse_request.offset += n;
                        s.refresh_table(cx);
                    },
                ))
                .child(div().flex_1());
        } else if let Some((r, c)) = self.selected_cell()
            && let Some(col) = self.current_result().and_then(|r| r.columns.get(c))
        {
            let text = match self.grid_range(cx) {
                Some(range) if range.rows() > 1 || range.columns() > 1 => {
                    format!("{} × {} selected", range.rows(), range.columns())
                }
                _ => format!("Row {}, {}", r + 1, col.name),
            };
            bar = bar.child(label(text, cx).truncate().text_size(px(12.)).mr_4());
        }
        // The last observed transaction bit is stale until verification.
        let show_transaction =
            connected && self.query_stream.is_none() && self.namespace.verifying_tab.is_none();
        if show_transaction && self.transaction_known && !self.transaction {
            let weak = cx.weak_entity();
            bar = bar.child(ui::menu(
                "transaction-options",
                action(
                    "transaction-trigger",
                    "",
                    false,
                    free && self.sql_session_ready(),
                    cx,
                    |_, _, _| {},
                )
                .accessibility_label("Transaction options")
                .text_size(px(12.))
                .px_1()
                .child(icon(I::ArrowRightLeft).size(px(14.)))
                .child("Autocommit")
                .child(icon(I::ChevronDown).size(px(12.))),
                vec![
                    ui::MenuItem::new("Begin transaction")
                        .disabled(!free || !self.sql_session_ready()),
                ],
                move |_, _, cx| {
                    let _ = weak.update(cx, |s, cx| {
                        if !s.transaction && s.transaction_known && !s.busy {
                            s.transaction("BEGIN", cx)
                        }
                    });
                },
            ));
        } else if show_transaction {
            bar = bar
                .child(
                    div()
                        .text_color(t.warning)
                        .child(if self.transaction_known {
                            "Transaction open"
                        } else {
                            "Transaction unknown"
                        }),
                )
                .child(action(
                    "commit",
                    "Commit",
                    false,
                    free && self.sql_session_ready(),
                    cx,
                    |s, _, cx| s.transaction("COMMIT", cx),
                ))
                .child(action(
                    "rollback",
                    "Rollback",
                    false,
                    free,
                    cx,
                    |s, _, cx| s.transaction("ROLLBACK", cx),
                ));
        }
        bar.into_any_element()
    }
}
