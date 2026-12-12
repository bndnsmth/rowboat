use super::*;
use crate::chrome_ui::{Command, Menu};
use gpui_omarchy::IconName as I;
impl Workbench {
    pub(crate) fn target_title(&self) -> String {
        self.target_caption().0
    }

    /// Return the end of the profile name in bytes before appending the target.
    pub(crate) fn target_caption(&self) -> (String, usize) {
        let Some(p) = &self.profile else {
            return ("Connections".into(), "Connections".len());
        };
        let target = if p.engine == Engine::Sqlite {
            p.file
                .as_ref()
                .and_then(|f| f.path.file_name())
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            self.namespace
                .snapshot
                .as_ref()
                .map(|n| n.database.clone())
                .unwrap_or_else(|| p.database.clone())
        };
        let name = if p.group.is_empty() || p.group == "Imported" {
            p.name.clone()
        } else {
            format!("{} · {}", p.group, p.name)
        };
        let end = name.len();
        if target.is_empty() {
            (name, end)
        } else {
            (format!("{name}  /  {target}"), end)
        }
    }
    pub(super) fn standalone_header(&self, cx: &mut Context<Self>) -> AnyElement {
        row()
            .h(px(44.))
            .px_2()
            .flex_shrink_0()
            .child(
                svg()
                    .path(crate::brand::LOGO_PATH)
                    .size(px(24.))
                    .text_color(cx.omarchy().foreground),
            )
            .child(ui::with_tooltip(
                div()
                    .id("active-connection-context")
                    .debug_selector(|| "active-connection-context".into())
                    .max_w(px(185.))
                    .truncate()
                    .text_size(interface_size(cx))
                    .child(self.target_title()),
                self.connection_context_label(),
            ))
            .child(self.document_strip(cx))
            .child(self.action_menu("navigation-menu", "Navigate", Menu::Navigate, cx))
            .into_any_element()
    }
    pub(crate) fn open_sql_document(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.menu_enabled(Command::SqlEditor, cx) || !self.tabs.iter().any(|t| t.id == id) {
            return;
        }
        if self.page != Page::Query {
            self.suspend_table_grid();
            self.selected = None;
            self.widths.clear();
            self.results.view = crate::result_snapshots::ResultsView::Live;
        }
        self.focus_query_tab(id, cx);
        self.page = Page::Query;
        self.database_destination = false;
        self.query_edit.review = false;
        self.tabs[self.active_tab]
            .editor
            .update(cx, |e, cx| e.focus(w, cx));
        cx.notify();
    }
    pub(super) fn open_table_document(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.menu_enabled(Command::Database, cx) || self.table_document().is_none() {
            return;
        }
        if self.page != Page::Table {
            self.selected = None;
            self.widths.clear();
            self.results.view = crate::result_snapshots::ResultsView::Live;
            self.resume_table_grid(cx);
            self.query_tab_reveal = None;
        }
        self.page = Page::Table;
        self.resume_saved_table(cx);
        self.query_edit.review = false;
        self.database_destination = true;
        w.focus(&self.grid_focus, cx);
        cx.notify();
    }
    pub(crate) fn close_document(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Table && self.table_document().is_some() {
            self.close_table_document(w, cx);
        } else {
            self.close_query(w, cx);
        }
    }
    fn close_table_document(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Table
            || !self.menu_enabled(Command::Database, cx)
            || !self.can_leave()
        {
            cx.notify();
            return;
        }
        self.remember_closed_table();
        if self.close_active_table(cx) {
            w.focus(&self.grid_focus, cx);
            return;
        }
        self.grid = Default::default();
        self.table = None;
        self.table_page = TablePage::Content;
        self.table_result = Default::default();
        self.structure = Default::default();
        self.filters = Default::default();
        self.results.table_origin = None;
        self.query_tab_reveal = None;
        self.open_sql_document(self.tabs[self.active_tab].id, w, cx);
    }
    fn select_table_document(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if !self.menu_enabled(Command::Database, cx) || self.busy {
            return;
        }
        if index == self.table_tabs.index {
            self.open_table_document(w, cx);
        } else {
            self.switch_table_tab(index, cx);
            w.focus(&self.grid_focus, cx);
        }
    }
    fn step_document(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let id = self.tabs[self.active_tab].id;
        let ids: Vec<_> = self
            .tabs
            .iter()
            .filter(|t| t.connection_id == self.tabs[self.active_tab].connection_id)
            .map(|t| t.id)
            .collect();
        let n = self.table_documents().len();
        if self.page == Page::Table && n > 0 && (!forward || self.table_tabs.index + 1 < n) {
            let next = if forward {
                self.table_tabs.index + 1
            } else {
                self.table_tabs.index.saturating_sub(1)
            };
            self.select_table_document(next, w, cx);
        } else if self.page != Page::Query {
            self.open_sql_document(if self.page == Page::Table { ids[0] } else { id }, w, cx);
        } else if let Some(i) = ids.iter().position(|t| *t == id) {
            if !forward && i == 0 && n > 0 {
                self.select_table_document(n - 1, w, cx);
            } else if let Some(&next) = ids.get(if forward { i + 1 } else { i.saturating_sub(1) }) {
                self.open_sql_document(next, w, cx);
            }
        }
    }
    pub(crate) fn document_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut tabs = row().gap_1().h(px(30.));
        let workspace = self.tabs[self.active_tab].connection_id.clone();
        let active_id = self.tabs[self.active_tab].id;
        let tables = self.table_documents();
        let table_count = tables.len();
        let tab_count = self.tabs.len() + table_count;
        let table_index = (self.page == Page::Table).then_some(self.table_tabs.index);
        let index = table_index.unwrap_or_else(|| {
            table_count
                + self.tabs[..self.active_tab]
                    .iter()
                    .filter(|tab| tab.connection_id == workspace)
                    .count()
        });
        let previous_reveal = self.query_tab_reveal;
        let tab_scroll = self.query_tab_scroll.clone();
        let reveal_owner = cx.weak_entity();
        // GPUI 0.3.9 consumes scroll_to_item before refreshing its viewport and
        // overflow. Measure after prepaint instead, when both are current. The
        // actual strip width also catches restored/resized split-pane layouts.
        tabs = tabs.on_children_prepainted(move |_, _, cx| {
            let viewport = tab_scroll.bounds();
            let reveal = (index, tab_count, viewport.size.width);
            if previous_reveal == Some(reveal) || viewport.size.width <= px(0.) {
                return;
            }
            let Some(bounds) = tab_scroll.bounds_for_item(index) else {
                return;
            };
            let mut offset = tab_scroll.offset();
            if bounds.left() + offset.x < viewport.left() {
                offset.x = viewport.left() - bounds.left();
            } else if bounds.right() + offset.x > viewport.right() {
                offset.x = viewport.right() - bounds.right();
            }
            offset.x = offset.x.clamp(-tab_scroll.max_offset().x, px(0.));
            let owner = reveal_owner.clone();
            cx.defer(move |cx| {
                let _ = owner.update(cx, |s, cx| {
                    if (s.page == Page::Table).then_some(s.table_tabs.index) != table_index
                        || s.tabs[s.active_tab].id != active_id
                        || s.tabs.len() + s.table_documents().len() != tab_count
                        || s.query_tab_reveal == Some(reveal)
                    {
                        return;
                    }
                    s.query_tab_reveal = Some(reveal);
                    if s.query_tab_scroll.offset() != offset {
                        s.query_tab_scroll.set_offset(offset);
                        cx.notify();
                    }
                });
            });
        });
        let tab_choices = self
            .tabs
            .iter()
            .filter(|tab| tab.connection_id == workspace)
            .map(|tab| (tab.id, tab.title.clone()))
            .collect::<Vec<_>>();
        let tab_owner = cx.weak_entity();
        let tab_route = self.tx.route;
        let tab_epoch = self.host_epoch;
        let tabs_enabled = self.menu_enabled(crate::chrome_ui::Command::SqlEditor, cx);
        let table_choices = tables.clone();
        let mut choices = table_choices
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let suffix = if table_index == Some(i) {
                    " · Active"
                } else if self.table_tabs.preview == Some(i) {
                    " · Preview"
                } else {
                    ""
                };
                ui::MenuItem::new(format!("{}.{}{suffix}", t.schema, t.name)).disabled(
                    !tabs_enabled
                        || self.busy
                        || (i != self.table_tabs.index && !self.changes.is_empty()),
                )
            })
            .collect::<Vec<_>>();
        choices.extend(tab_choices.iter().map(|(id, title)| {
            ui::MenuItem::new(if self.page == Page::Query && *id == active_id {
                format!("{title} · Active")
            } else {
                title.clone()
            })
            .disabled(!tabs_enabled)
        }));
        let tab_menu = ui::menu(
            "query-tabs-overflow",
            ui::icon_button(
                "query-tabs-overflow-button",
                ui::IconName::ChevronDown,
                "All documents",
                ButtonVariant::Secondary,
                cx,
            ),
            choices,
            move |index, w, cx| {
                let _ = tab_owner.update(cx, |s, cx| {
                    if s.tx.route != tab_route
                        || s.host_epoch != tab_epoch
                        || !s.menu_enabled(crate::chrome_ui::Command::SqlEditor, cx)
                    {
                        return;
                    }
                    if index < table_count {
                        if s.table_documents() == table_choices {
                            s.select_table_document(index, w, cx);
                        }
                    } else if let Some((id, _)) = tab_choices.get(index - table_count) {
                        s.query_tab_reveal = None;
                        s.open_sql_document(*id, w, cx);
                    }
                });
            },
        );
        let t = cx.omarchy().clone();
        let selected_fill = t
            .foreground
            .opacity(if t.background.l > 0.5 { 0.075 } else { 0.125 });
        let enabled = self.menu_enabled(Command::SqlEditor, cx);
        for (i, table) in tables.iter().enumerate() {
            let current = i == self.table_tabs.index;
            let active = current && self.page == Page::Table;
            let preview = self.table_tabs.preview == Some(i);
            let mut title = if tables
                .iter()
                .any(|t| t.name == table.name && t.schema != table.schema)
            {
                format!("{}.{}", table.schema, table.name)
            } else {
                table.name.clone()
            };
            if self.table_tab_related(i) {
                title = format!("↳ {title}");
            }
            let staged = current && !self.changes.is_empty() && self.query_edit.batch.is_none();
            tabs = tabs.child(
                row()
                    .gap_0()
                    .w(px(if active && preview { 191. } else { 157. }))
                    .h_full()
                    .flex_shrink_0()
                    .rounded(px(7.))
                    .when(active, |d| d.bg(selected_fill))
                    .child(ui::with_tooltip(
                        action(
                            ("table-document", i),
                            "",
                            false,
                            enabled && !self.busy && (current || self.changes.is_empty()),
                            cx,
                            move |s, w, cx| s.select_table_document(i, w, cx),
                        )
                        .debug_selector(move || {
                            if current {
                                "database-page".into()
                            } else {
                                format!("table-tab-{i}")
                            }
                        })
                        .accessibility_label(table.name.clone())
                        .min_w_0()
                        .flex_1()
                        .h_full()
                        .justify_start()
                        .text_color(if active { t.foreground } else { t.secondary })
                        .when(!active, |b| b.font_weight(FontWeight::NORMAL))
                        .child(icon(if preview { I::Eye } else { I::Table }).size(px(15.)))
                        .child(div().flex_1().truncate().child(title))
                        .when(staged, |b| {
                            b.child(div().size(px(6.)).rounded_full().bg(t.warning))
                        }),
                        format!(
                            "{}.{}{}",
                            table.schema,
                            table.name,
                            if preview { " · Preview" } else { "" }
                        ),
                    ))
                    .when(active && preview, |d| {
                        d.child(icon_action(
                            "keep-table",
                            I::Pin,
                            "Keep table tab",
                            enabled && !self.busy,
                            cx,
                            |s, _, cx| {
                                s.keep_table();
                                cx.notify();
                            },
                        ))
                    })
                    .when(active, |d| {
                        d.child(icon_action(
                            "close-table",
                            I::Close,
                            if staged {
                                "Review pending changes before closing"
                            } else {
                                "Close table"
                            },
                            enabled && !self.busy && self.changes.is_empty(),
                            cx,
                            |s, w, cx| s.close_table_document(w, cx),
                        ))
                    }),
            );
        }
        for (i, tab) in self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, q)| q.connection_id == workspace)
        {
            let id = tab.id;
            let staged = self.owns_staged_query(id);
            let selected = i == self.active_tab && self.page == Page::Query;
            let doc = self.library.documents.get(&id);
            let dirty = doc.is_some_and(|doc| doc.dirty(&tab.editor.read(cx).value()));
            let title = match doc {
                Some(rowboat_services::query_library::SqlDocument::File { path, .. }) => {
                    path.display().to_string()
                }
                _ => tab.title.clone(),
            };
            tabs = tabs.child(
                row()
                    .gap_0()
                    .w(px(192.))
                    .flex_shrink_0()
                    .h_full()
                    .rounded(px(7.))
                    .bg(if selected {
                        selected_fill
                    } else {
                        transparent_black()
                    })
                    .when(selected, |d| d.debug_selector(|| "active-query-tab".into()))
                    .child(
                        action(
                            ("query-tab", id),
                            "",
                            false,
                            enabled,
                            cx,
                            move |s, w, cx| s.open_sql_document(id, w, cx),
                        )
                        .accessibility_label(title.clone())
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .h_full()
                        .when(i == self.active_tab, |b| {
                            b.debug_selector(|| "queries-page".into())
                        })
                        .text_color(if selected { t.foreground } else { t.secondary })
                        .when(!selected, |b| b.font_weight(FontWeight::NORMAL))
                        .child(icon(I::Code).size(px(16.)))
                        .child(ui::with_tooltip(
                            div()
                                .id(("query-tab-title", id))
                                .min_w_0()
                                .truncate()
                                .child(tab.title.clone()),
                            title,
                        ))
                        .when(dirty || staged, |b| {
                            b.child(div().size(px(6.)).rounded_full().bg(t.warning))
                        }),
                    )
                    .when(selected, |d| {
                        d.child(icon_action(
                            "close-sql",
                            I::Close,
                            if staged {
                                "Review pending changes before closing"
                            } else {
                                "Close query"
                            },
                            self.menu_enabled(Command::CloseQuery, cx),
                            cx,
                            |s, w, cx| s.close_query(w, cx),
                        ))
                    }),
            );
        }
        let count = self
            .tabs
            .iter()
            .filter(|t| t.connection_id == workspace)
            .count();
        let can_prev = enabled && (index > 0 || !matches!(self.page, Page::Table | Page::Query));
        let can_next = enabled
            && (index + 1 < count + table_count || !matches!(self.page, Page::Table | Page::Query));
        row()
            .gap_1()
            .flex_1()
            .min_w_0()
            .child(self.action_menu("connection-menu", "Connection", Menu::Connection, cx))
            .child(div().w(px(1.)).h(px(18.)).mx_1().bg(t.border))
            .child(icon_action(
                "prev-document",
                I::ChevronLeft,
                "Previous document",
                can_prev,
                cx,
                |s, w, cx| s.step_document(false, w, cx),
            ))
            .child(icon_action(
                "next-document",
                I::ChevronRight,
                "Next document",
                can_next,
                cx,
                |s, w, cx| s.step_document(true, w, cx),
            ))
            .child(
                tabs.id("query-tabs-scroll")
                    .debug_selector(|| "query-tabs-scroll".into())
                    .track_scroll(&self.query_tab_scroll)
                    .min_w_0()
                    .overflow_x_scroll(),
            )
            .child(icon_action(
                "add-query",
                I::Plus,
                "New query",
                enabled,
                cx,
                |s, w, cx| s.new_query(None, w, cx),
            ))
            .when(count > 2 || table_count > 2, |d| d.child(tab_menu))
            .child(div().flex_1())
            .when(
                !self.changes.is_empty()
                    && (!self.grid_is_rendered() || self.results_read_only())
                    && !self.review_visible()
                    && self.page != Page::Table,
                |d| {
                    d.child(action(
                        "return-edits",
                        format!("Review {}", self.changes.len()),
                        false,
                        true,
                        cx,
                        |s, _, cx| s.review_pending(cx),
                    ))
                },
            )
            .child(icon_action(
                "quick-open",
                I::Search,
                "Quick Open · type > for commands",
                !self.has_row_draft(),
                cx,
                |s, w, cx| s.show_palette(w, cx),
            ))
            .into_any_element()
    }
}
