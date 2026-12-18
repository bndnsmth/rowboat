use crate::app::*;
use crate::connection_ui::Remedy;
use crate::theme_controller::interface_size;
use crate::ui::{self, ActiveTheme, ButtonVariant};
use gpui_kit::{prelude::*, *};
use rowboat_core::{Cell, Database, Engine};
#[path = "change_panel.rs"]
mod change_panel;
#[path = "documents_ui.rs"]
mod documents_ui;
#[path = "workbench_bars.rs"]
mod workbench_bars;
pub(crate) use workbench_bars::key_hint;

pub(crate) fn action(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
    cx: &mut Context<Workbench>,
    handler: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> ui::Button {
    let t = cx.omarchy().clone();
    let label: SharedString = label.into();
    let accessible = label.clone();
    let mut text = label.to_string();
    let mut glyph = None;
    for (prefix, name) in [
        ("☑", ui::IconName::SquareCheck),
        ("☐", ui::IconName::Square),
        ("←", ui::IconName::ChevronLeft),
        ("▴", ui::IconName::ChevronUp),
        ("▾", ui::IconName::ChevronDown),
        ("✕", ui::IconName::Close),
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            glyph = Some(name);
            text = rest.trim_start().to_string();
            break;
        }
    }
    for (suffix, name) in [
        (" ▾", ui::IconName::ChevronDown),
        (" ▴", ui::IconName::ChevronUp),
        (" →", ui::IconName::ChevronRight),
    ] {
        if let Some(rest) = text.strip_suffix(suffix) {
            glyph = Some(name);
            text = rest.to_string();
            break;
        }
    }
    let destructive = label.starts_with("Drop")
        || label.starts_with("Delete")
        || label.starts_with("Discard")
        || label == "Remove";
    ui::button(
        id,
        "",
        if primary {
            ButtonVariant::Primary
        } else if destructive {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Secondary
        },
        cx,
    )
    .accessibility_label(accessible)
    .when_some(glyph, |b, glyph| b.child(icon(glyph).size(px(14.))))
    .when(!text.is_empty(), |b| b.child(text))
    .text_size(interface_size(cx))
    .font_weight(FontWeight::MEDIUM)
    .min_h(px(28.))
    .rounded(px(6.))
    .when(!primary && !destructive, |b| b.text_color(t.secondary))
    .when(primary, |b| {
        b.bg(t.foreground)
            .border_color(t.foreground)
            .text_color(t.background)
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|s| s.bg(t.foreground.opacity(0.9)))
            .active(|s| s.bg(t.foreground.opacity(0.8)))
            .focus_visible(|s| s.border_2().border_color(t.accent))
    })
    .disabled(!enabled)
    .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
}
/// Destructive actions on locally saved items require a deliberate choice.
/// Re-check the original item and writer in the callback before mutating.
pub(crate) fn remove_saved(
    id: impl Into<ElementId>,
    confirmation: impl Into<SharedString>,
    enabled: bool,
    cx: &mut Context<Workbench>,
    remove: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> AnyElement {
    let id = id.into();
    let trigger = ui::button((id.clone(), "delete"), "Delete", ButtonVariant::Danger, cx)
        .disabled(!enabled)
        .min_h(px(28.))
        .text_size(interface_size(cx));
    if !enabled {
        return trigger.into_any_element();
    }
    let owner = cx.weak_entity();
    ui::menu(
        id,
        trigger,
        vec![ui::MenuItem::new("Cancel"), ui::MenuItem::new(confirmation)],
        move |i, w, cx| {
            if i == 1 {
                let _ = owner.update(cx, |s, cx| remove(s, w, cx));
            }
        },
    )
    .into_any_element()
}

pub(crate) fn row() -> Div {
    div().flex().items_center().gap_2()
}
pub(crate) fn outlined_action(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    enabled: bool,
    cx: &mut Context<Workbench>,
    handler: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> ui::Button {
    let theme = cx.omarchy().clone();
    action(id, title, false, enabled, cx, handler)
        .border_1()
        .border_color(theme.control_border())
        .bg(theme.inset)
        .min_h(px(32.))
        .px_3()
        .self_start()
        .flex_shrink_0()
}
pub(crate) fn ai_action(
    id: impl Into<ElementId>,
    title: &'static str,
    primary: bool,
    enabled: bool,
    cx: &mut Context<Workbench>,
    handler: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> ui::Button {
    let theme = cx.omarchy().clone();
    action(id, "", primary, enabled, cx, handler)
        .accessibility_label(title)
        .min_h(px(34.))
        .px_3()
        .gap_2()
        .self_start()
        .flex_shrink_0()
        .when(!primary, |button| {
            button
                .border_1()
                .border_color(theme.accent.opacity(0.5))
                .bg(theme.accent.opacity(0.1))
                .text_color(theme.accent)
        })
        .child(icon(ui::IconName::Sparkles))
        .child(title)
}
pub(crate) fn column() -> Div {
    div().flex().flex_col().min_w_0().min_h_0()
}
pub(crate) fn label(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(px(11.))
        .text_color(cx.omarchy().secondary)
        .child(text.into())
}

pub(crate) fn icon(name: ui::IconName) -> ui::Icon {
    ui::icon(name).size(px(16.))
}

pub(crate) fn icon_action(
    id: impl Into<ElementId>,
    name: ui::IconName,
    title: &'static str,
    enabled: bool,
    cx: &mut Context<Workbench>,
    handler: impl Fn(&mut Workbench, &mut Window, &mut Context<Workbench>) + 'static,
) -> AnyElement {
    ui::with_tooltip(
        action(id, "", false, enabled, cx, handler)
            .accessibility_label(title)
            .size(px(28.))
            .p_1()
            .child(icon(name)),
        title,
    )
    .into_any_element()
}
pub(crate) fn section(text: impl Into<SharedString>, cx: &App) -> Div {
    label(text, cx)
        .font_weight(FontWeight::SEMIBOLD)
        .mt_4()
        .mb_2()
}

impl Workbench {
    fn destination(
        &self,
        id: &'static str,
        title: &'static str,
        glyph: ui::IconName,
        command: crate::chrome_ui::Command,
        active: bool,
        cx: &mut Context<Self>,
    ) -> ui::Button {
        let t = cx.omarchy().clone();
        action(
            id,
            "",
            false,
            self.menu_enabled(command, cx),
            cx,
            move |s, w, cx| {
                s.choose_menu(command, w, cx);
            },
        )
        .accessibility_label(title)
        .debug_selector(move || id.into())
        .w_full()
        .flex_shrink_0()
        .min_w_0()
        .h(px(32.))
        .px_1()
        .text_size(interface_size(cx))
        .justify_start()
        .bg(if active {
            t.selection.opacity(1.)
        } else {
            transparent_black()
        })
        .border_l_2()
        .border_color(if active {
            t.accent
        } else {
            transparent_black()
        })
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .child(icon(glyph).text_color(if active { t.accent } else { t.secondary }))
        .child(ui::with_tooltip(
            div().id((id, 1usize)).min_w_0().truncate().child(title),
            title,
        ))
    }

    fn render_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::namespace_ui::{EXPLORER_PAGE_SIZE, ExplorerItem};
        self.ensure_sidebar_objects();
        let t = cx.omarchy().clone();
        use crate::namespace_ui::Discovery;
        if self.database.is_some() && self.namespace.discovery != Discovery::Ready {
            let panel = if self.namespace.discovery != Discovery::Failed {
                crate::loading_ui::header("Loading Explorer…", window, cx)
            } else {
                let retired = self.database.as_ref().is_some_and(Database::is_retired)
                    || !self.transaction_known;
                column()
                    .p_3()
                    .gap_2()
                    .child(label(
                        if retired {
                            "Session unavailable. Check the connection."
                        } else if !self.namespace.known {
                            "Database context unverified."
                        } else {
                            "Explorer unavailable. Check catalog access and size."
                        },
                        cx,
                    ))
                    .child(
                        action(
                            "retry-explorer",
                            if retired {
                                "Reconnect…"
                            } else if !self.namespace.known {
                                "Verify context"
                            } else {
                                "Retry Explorer"
                            },
                            false,
                            if retired {
                                self.reconnect_available()
                            } else {
                                !self.busy
                                    && self.transaction_known
                                    && !self.transaction
                                    && self.changes.is_empty()
                                    && !self.has_row_draft()
                            },
                            cx,
                            |s, w, cx| {
                                if s.database.as_ref().is_some_and(Database::is_retired)
                                    || !s.transaction_known
                                {
                                    s.reconnect(w, cx);
                                } else if !s.namespace.known {
                                    s.refresh_catalog(cx);
                                } else {
                                    s.discover_explorer(cx);
                                }
                            },
                        )
                        .debug_selector(|| "retry-explorer".into())
                        .self_start(),
                    )
                    .into_any_element()
            };
            return self.explorer_rail(None, vec![panel], window, cx);
        }
        // GPUI scrolls to direct children. Resolve the keyboard target against
        // the actual rows, including headers and loading/error messages.
        let reveal = std::mem::take(&mut self.explorer_reveal).then_some(self.explorer_cursor);
        let mut rows = Vec::new();
        let visible = self.explorer_items(cx);
        let page = self
            .explorer_page
            .min(visible.len().saturating_sub(1) / EXPLORER_PAGE_SIZE);
        let start = page * EXPLORER_PAGE_SIZE;
        let end = (start + EXPLORER_PAGE_SIZE).min(visible.len());
        let pager = (visible.len() > EXPLORER_PAGE_SIZE).then(|| {
            row()
                .px_3()
                .gap_0()
                .flex_shrink_0()
                .child(
                    label(format!("{}–{end} of {}", start + 1, visible.len()), cx)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(icon_action(
                    "tables-prev",
                    ui::IconName::ChevronLeft,
                    "Previous explorer page",
                    page > 0,
                    cx,
                    move |s, _, cx| {
                        s.select_explorer_page(page.saturating_sub(1));
                        cx.notify();
                    },
                ))
                .child(icon_action(
                    "tables-next",
                    ui::IconName::ChevronRight,
                    "Next explorer page",
                    end < visible.len(),
                    cx,
                    move |s, _, cx| {
                        s.select_explorer_page(page + 1);
                        cx.notify();
                    },
                ))
        });
        // Both section controls remain reachable on every page, including when
        // collapsed. Only their children participate in the shared 200-row page.
        for (index, title) in ["Tables", "Views"].iter().enumerate() {
            let count = self
                .catalog
                .iter()
                .filter(|i| usize::from(crate::namespace_ui::is_view(i)) == index)
                .count();
            rows.push(
                action(
                    ("explorer-group", index),
                    "",
                    false,
                    true,
                    cx,
                    move |s, _, cx| {
                        s.namespace.collapsed[index] = !s.namespace.collapsed[index];
                        s.explorer_page = 0;
                        s.explorer_cursor = 0;
                        cx.notify();
                    },
                )
                .accessibility_label(format!("{title} ({count})"))
                .child(
                    icon(if self.namespace.collapsed[index] {
                        ui::IconName::ChevronRight
                    } else {
                        ui::IconName::ChevronDown
                    })
                    .size(px(12.)),
                )
                .text_color(t.secondary.opacity(0.85))
                .px(px(7.))
                .child(div().text_size(px(12.)).child(*title))
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::NORMAL)
                        .child(count.to_string()),
                )
                .w_full()
                .debug_selector(move || format!("explorer-group-{index}"))
                .flex_shrink_0()
                .justify_start()
                .mt(px(if index == 0 { 1. } else { 16. }))
                .into_any_element(),
            );
            for (i, info) in visible
                .iter()
                .enumerate()
                .skip(start)
                .take(EXPLORER_PAGE_SIZE)
                .filter_map(|(i, item)| match item {
                    ExplorerItem::Relation(info)
                        if usize::from(crate::namespace_ui::is_view(info)) == index =>
                    {
                        Some((i, *info))
                    }
                    _ => None,
                })
            {
                let selected = self.page == Page::Table && self.table.as_ref() == Some(&info.table)
                    || self.explorer_cursor == i
                        && self
                            .explorer_filter
                            .read(cx)
                            .focus_handle(cx)
                            .is_focused(window);
                let table = info.table.clone();
                let symbol = if crate::namespace_ui::is_view(info) {
                    ui::IconName::Eye
                } else {
                    ui::IconName::Table
                };
                if reveal == Some(i) {
                    self.explorer_scroll.scroll_to_item(rows.len());
                }
                rows.push(
                    ui::button(("table", i), "", ButtonVariant::Secondary, cx)
                        .accessibility_label(format!(
                            "{} · {}.{}",
                            if index == 0 { "Table" } else { "View" },
                            table.schema,
                            table.name
                        ))
                        .debug_selector(move || format!("explorer-item-{i}"))
                        .w_full()
                        .flex_shrink_0()
                        .justify_start()
                        .pl(px(31.))
                        .gap(px(10.))
                        .h(px(31.))
                        .rounded(px(6.))
                        .text_size(interface_size(cx))
                        .when(selected, |b| b.font_weight(FontWeight::MEDIUM))
                        .bg(if selected {
                            t.hover_fill()
                        } else {
                            transparent_black()
                        })
                        .text_color(if selected { t.foreground } else { t.secondary })
                        .child(icon(symbol).text_color(if selected {
                            t.foreground
                        } else {
                            t.secondary.opacity(0.85)
                        }))
                        .child(ui::with_tooltip(
                            div()
                                .id(("table-name", i))
                                .min_w_0()
                                .truncate()
                                .child(info.table.name.clone()),
                            format!(
                                "{}.{} · Alt-click to preview",
                                info.table.schema, info.table.name
                            ),
                        ))
                        .when(
                            self.table.as_ref() == Some(&info.table)
                                && !self.table_overlays().is_empty(),
                            |b| {
                                b.child(div().flex_1())
                                    .child(div().size(px(6.)).bg(t.warning).rounded_full())
                            },
                        )
                        .on_click(cx.listener(move |s, event: &ClickEvent, w, cx| {
                            let preview = event.modifiers().alt;
                            if s.table.as_ref() == Some(&table) {
                                if !preview {
                                    s.keep_table();
                                }
                                s.open_table_document(w, cx)
                            } else {
                                s.open_table_as(table.clone(), preview, cx)
                            }
                        }))
                        .into_any_element(),
                );
            }
        }
        for (group_index, group) in self.sidebar_groups() {
            let (ordinal, (_, title)) = crate::objects_ui::SIDEBAR_OBJECT_KINDS
                .iter()
                .enumerate()
                .find(|(_, (kind, _))| *kind == group.kind)
                .unwrap();
            let expanded = group.sidebar_expanded;
            let count = group
                .result
                .as_ref()
                .and_then(|r| r.as_ref().ok())
                .map(|items| items.len().to_string())
                .unwrap_or_else(|| "—".into());
            let selector = format!("explorer-group-{}", title.to_ascii_lowercase());
            rows.push(
                row()
                    .gap_0()
                    .flex_shrink_0()
                    .mt_2()
                    .child(
                        action(
                            ("sidebar-object-group", group_index),
                            "",
                            false,
                            !self.busy && !self.modal_open(),
                            cx,
                            move |s, _, cx| s.toggle_sidebar_object_group(group_index, cx),
                        )
                        .accessibility_label(format!("{title} ({count})"))
                        .child(
                            icon(if expanded {
                                ui::IconName::ChevronDown
                            } else {
                                ui::IconName::ChevronRight
                            })
                            .size(px(12.)),
                        )
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(*title))
                        .child(label(count, cx))
                        .flex_1()
                        .justify_start()
                        .debug_selector(move || selector.clone()),
                    )
                    .when(group.result.is_some(), |r| {
                        r.child(icon_action(
                            SharedString::from(format!("refresh-sidebar-group-{group_index}")),
                            ui::IconName::RefreshCw,
                            "Reload object group",
                            !self.busy && !self.modal_open(),
                            cx,
                            move |s, _, cx| s.refresh_sidebar_object_group(group_index, cx),
                        ))
                    })
                    .into_any_element(),
            );
            if !expanded {
                continue;
            }
            let message = match &group.result {
                None => Some("Loading objects…".to_string()),
                Some(Err(error)) => Some(format!("Could not load: {error}")),
                Some(Ok(items)) if items.is_empty() => Some("No objects returned".into()),
                _ => None,
            };
            if let Some(message) = message {
                rows.push(
                    label(message, cx)
                        .flex_shrink_0()
                        .pl_5()
                        .py_1()
                        .into_any_element(),
                );
            }
            for (i, item) in visible
                .iter()
                .enumerate()
                .skip(start)
                .take(EXPLORER_PAGE_SIZE)
                .filter(|(_, item)| item.group() == ordinal + 2)
            {
                let ExplorerItem::Object(identity) = item else {
                    continue;
                };
                let selected = self.selected_sidebar_object(identity)
                    || self.explorer_cursor == i
                        && self
                            .explorer_filter
                            .read(cx)
                            .focus_handle(cx)
                            .is_focused(window);
                let title = crate::objects_ui::identity_label(identity);
                let target = (*identity).clone();
                if reveal == Some(i) {
                    self.explorer_scroll.scroll_to_item(rows.len());
                }
                rows.push(
                    ui::button(("explorer-object", i), "", ButtonVariant::Secondary, cx)
                        .accessibility_label(title.clone())
                        .debug_selector(move || format!("explorer-item-{i}"))
                        .w_full()
                        .flex_shrink_0()
                        .justify_start()
                        .pl_5()
                        .h(px(28.))
                        .text_size(interface_size(cx))
                        .bg(if selected {
                            t.selection.opacity(1.)
                        } else {
                            transparent_black()
                        })
                        .border_l_2()
                        .border_color(if selected {
                            t.accent
                        } else {
                            transparent_black()
                        })
                        .child(icon(ui::IconName::FileCode).text_color(if selected {
                            t.accent
                        } else {
                            t.secondary
                        }))
                        .child(ui::with_tooltip(
                            div()
                                .id(("explorer-object-name", i))
                                .min_w_0()
                                .truncate()
                                .child(title.clone()),
                            format!("{}.{}", identity.schema, title),
                        ))
                        .on_click(
                            cx.listener(move |s, _, w, cx| s.inspect_object(target.clone(), w, cx)),
                        )
                        .into_any_element(),
                );
            }
        }
        if self.database.is_some() && visible.is_empty() {
            rows.push(
                label("No matching loaded objects", cx)
                    .flex_shrink_0()
                    .p_3()
                    .into_any_element(),
            );
        }
        self.explorer_rail(pager, rows, window, cx)
    }

    fn render_query(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.omarchy().clone();
        let controls = self.editor_bar(cx);
        let editor_panes = self.render_editor_panes(window, cx);
        let editor_area = column()
            .id("query-editor-region")
            .debug_selector(|| "query-editor-region".into())
            .relative()
            .size_full()
            .bg(t.background.opacity(1.))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .pt(if self.viewport.height < px(700.) {
                        px(1.)
                    } else {
                        px(12.)
                    })
                    .child(editor_panes),
            )
            .child(controls)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .w(px(80.))
                            .h(px(4.))
                            .rounded_full()
                            .bg(t.secondary.opacity(0.28)),
                    ),
            );
        let results = column()
            .id("query-results-region")
            .debug_selector(|| "query-results-region".into())
            .size_full()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_results(window, cx)),
            );
        let height = (f32::from(window.viewport_size().height) - 90.).max(320.);
        let editor_height = self
            .view_memory
            .panes
            .editor
            .map(f32::from)
            .unwrap_or_else(|| (height * 0.282).clamp(168., 400.))
            .clamp(120., height - 132.);
        let split = ui::resizable("query-split", Axis::Vertical, cx)
            .with_state(&self.editor_split)
            .child(
                ui::resizable_panel()
                    .size(px(editor_height))
                    .size_range(px(120.)..px(4000.))
                    .child(editor_area),
            )
            .child(
                ui::resizable_panel()
                    .size(px(height - editor_height))
                    .size_range(px(132.)..px(4000.))
                    .child(results),
            );
        self.with_review(split.into_any_element(), self.query_edit.review, cx)
    }

    fn render_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.table_tabs.pending.is_some() {
            return self.render_saved_table(cx);
        }
        let reviewing = self.table_page == TablePage::Changes;
        let tabs = self.table_bar(window, cx);
        let body = if self.table_page == TablePage::Structure {
            self.render_structure(window, cx)
        } else {
            self.render_results(window, cx)
        };
        let work = column()
            .size_full()
            .child(tabs)
            .child(div().flex_1().min_h_0().child(body));
        self.with_review(work.into_any_element(), reviewing, cx)
    }

    fn render_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tools = (!self.review_visible()
            && (!self.results.pins.is_empty()
                || self.results_read_only()
                || self.results.error.is_some()))
        .then(|| self.render_results_tools(window, cx));
        let grid = self
            .render_results_comparison(window, cx)
            .unwrap_or_else(|| self.render_live_results(window, cx));
        let body = if self.record_panel_open() && !self.review_visible() {
            let panel = self.render_record_panel(window, cx);
            let grid = div()
                .size_full()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .child(grid);
            match self.record_panel_dock(window) {
                crate::grid_ui::record_inspector::RecordDock::Right => row()
                    .gap_0()
                    .size_full()
                    .min_h_0()
                    .child(grid)
                    .child(panel)
                    .into_any_element(),
                crate::grid_ui::record_inspector::RecordDock::Bottom => column()
                    .size_full()
                    .min_h_0()
                    .child(grid)
                    .child(panel)
                    .into_any_element(),
            }
        } else {
            grid
        };
        column()
            .size_full()
            .min_h_0()
            .children(tools)
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .into_any_element()
    }

    fn render_live_results(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.omarchy().clone();
        let table = self.page == Page::Table;
        let mut content = column()
            .size_full()
            .bg(t.background)
            .when(!table, |d| d.child(self.result_bar(window, cx)))
            .child(self.render_grid_tools(window, cx));
        if table {
            content = content.child(self.render_filter_toolbar(cx));
        }
        let tab = &self.tabs[self.active_tab];
        if !table {
            if let Some(progress) = &tab.query_progress {
                if let Some(error) = &tab.error {
                    let title = progress.failure_summary();
                    let color = if progress.cancelled() {
                        t.warning
                    } else {
                        t.danger
                    };
                    content = content.child(
                        column()
                            .id("query-feedback")
                            .debug_selector(|| "query-feedback".into())
                            .flex_shrink_0()
                            .bg(color.opacity(0.065))
                            .text_size(px(12.))
                            .px_3()
                            .py_2()
                            .gap_1()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(color)
                                    .child(title),
                            )
                            .when(error != progress.failure_title(), |d| {
                                d.child(
                                    div()
                                        .id("query-diagnostic")
                                        .max_h(px(64.))
                                        .overflow_y_scroll()
                                        .child(error.clone()),
                                )
                            }),
                    );
                }
                if progress.unverified && !self.sql_session_ready() {
                    content = content.child(label("Session check failed after this run. Verify the transaction and database before continuing.", cx)
                        .debug_selector(|| "query-session-unverified".into())
                        .text_color(t.warning).px_3().py_1());
                }
            }
            if self.namespace.verifying_tab == Some(tab.id) {
                content = content.child(crate::loading_ui::rail(window, cx));
            }
        }
        let query_loading = (!table && self.query_running_for(tab.id)).then(|| {
            self.query_wait_label()
                .or_else(|| {
                    tab.query_progress
                        .as_ref()
                        .map(|p| p.loading_label(&tab.results))
                })
                .unwrap_or("Waiting for results…")
        });
        if let Some(phase) = query_loading {
            if self.current_result().is_none_or(|result| {
                result.rows.is_empty()
                    && tab
                        .query_progress
                        .as_ref()
                        .is_none_or(|p| p.result_pending(tab.result_index))
            }) {
                return content
                    .child(crate::loading_ui::rail(window, cx))
                    .child(crate::loading_ui::waiting(phase, window, cx))
                    .into_any_element();
            }
            content = content.child(crate::loading_ui::header(phase, window, cx));
        }
        let Some(result) = self.current_result() else {
            if !table && (tab.error.is_some() || tab.query_progress.is_some()) {
                if tab.error.is_none() {
                    content = content.child(label("No result sets were returned.", cx).p_4());
                }
                return content.into_any_element();
            }
            return content.child(self.empty_results(cx)).into_any_element();
        };
        if result.columns.is_empty() {
            if table {
                return content
                    .child(
                        column()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .gap_3()
                            .child(if self.busy {
                                "Loading table…"
                            } else {
                                "Table content is unavailable. Refresh to retry."
                            }),
                    )
                    .into_any_element();
            }
            return content
                .child(self.render_statement_result(result, cx))
                .into_any_element();
        }
        let visible_rows = self.visible_grid_rows(cx);
        let rows = visible_rows.len();
        let empty_query = !table
            && rows == 0
            && !result.truncated
            && tab
                .query_progress
                .as_ref()
                .is_none_or(|p| p.complete(tab.result_index));
        let filtered_empty = !result.rows.is_empty();
        let columns = result.columns.clone();
        let grid_font_size = self.state.preferences.grid_font_size;
        let grid_detail_size = (grid_font_size - 1.).max(10.);
        let gutter_width = self.grid_gutter();
        let header_height = 33_f32.max(grid_font_size * 1.6 + 8.);
        let row_height = self.live_row_height();
        let numeric: Vec<_> = columns
            .iter()
            .map(|c| rowboat_core::sorting::numeric_type(&c.data_type))
            .collect();
        let references: Vec<_> = columns
            .iter()
            .map(|c| {
                table
                    && self
                        .structure
                        .foreign_keys
                        .iter()
                        .any(|f| f.columns == c.name)
            })
            .collect();
        let json: Vec<_> = columns.iter().enumerate().map(|(i, col)| {
            col.data_type.to_ascii_uppercase().starts_with("JSON")
                || matches!(result.rows.first().and_then(|r| r.get(i)), Some(Cell::Text(s))
                    if s.starts_with('{') && s.ends_with('}') || s.starts_with('[') && s.ends_with(']'))
        }).collect();
        if self.widths.len() != columns.len() {
            self.widths = columns
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let sample = result
                        .rows
                        .iter()
                        .take(32)
                        .filter_map(|r| r.get(i))
                        .map(|v| match v {
                            Cell::Null => 4,
                            Cell::Binary(v) => v.len().saturating_mul(2).saturating_add(2),
                            Cell::Text(v) => v.chars().take(48).count(),
                        })
                        .max()
                        .unwrap_or(0);
                    let heading = grid_font_size
                        * (if table { 0.55 } else { 0.57 })
                        * c.name.chars().count() as f32
                        + if table { 51. } else { 67. };
                    let content = (sample as f32 * grid_font_size * 0.61)
                        + if table {
                            26.
                        } else if numeric[i] {
                            56.
                        } else {
                            74.
                        };
                    let minimum = if numeric[i] {
                        if table { 64. } else { 81. }
                    } else if table {
                        104.
                    } else {
                        134.
                    };
                    heading.max(content).clamp(minimum, 340.)
                })
                .collect();
            self.grid.auto_last_width = self.widths.last().copied();
            self.resizing = None;
        }
        self.fit_review_column();
        let (order, frozen) = self.column_order();
        let width = order.iter().map(|&i| self.widths[i]).sum::<f32>() + gutter_width;
        let scroll_x = self.grid_x_scroll.offset().x;
        let mut frozen_width = 0.;
        let mut cells = Vec::with_capacity(order.len());
        // Paint frozen keys last, over the scrolling cells. Both header and
        // virtual rows use the same offsets, physical ordinals and hit targets.
        cells.extend(order[frozen..].iter().map(|&i| (i, None)));
        for &i in &order[..frozen] {
            cells.push((i, Some(px(gutter_width).max(-scroll_x) + px(frozen_width))));
            frozen_width += self.widths[i];
        }
        let mut header = row()
            .id("grid-header")
            .debug_selector(|| "grid-header".into())
            .on_scroll_wheel(cx.listener(|s, e: &ScrollWheelEvent, w, cx| {
                let delta = e.delta.pixel_delta(w.line_height());
                if delta.x == px(0.) && delta.y != px(0.) {
                    let handle = &s.grid_scroll.0.borrow().base_handle;
                    let mut offset = handle.offset();
                    offset.y += delta.y;
                    handle.set_offset(offset);
                    cx.notify();
                }
            }))
            .gap_0()
            .h(px(header_height))
            .w(px(width))
            .bg(t.surface.opacity(1.))
            .border_b_1()
            .border_color(t.border)
            .flex_shrink_0()
            .child(
                div()
                    .w(px(gutter_width))
                    .flex_shrink_0()
                    .text_center()
                    .px_3()
                    .font_family(t.mono_font.clone())
                    .text_size(px(grid_detail_size))
                    .text_color(t.secondary.opacity(0.85))
                    .child("#"),
            );
        if frozen > 0 {
            header = header.child(div().w(px(frozen_width)).flex_shrink_0());
        }
        for &(i, pinned) in &cells {
            let col = &columns[i];
            let name = col.name.clone();
            let sort = self.grid_sort_arrow(i, &name);
            header = header.child(
                div()
                    .id(("column-head", i))
                    .debug_selector(move || format!("column-head-{i}"))
                    .relative()
                    .when_some(pinned, |d, left| {
                        d.absolute()
                            .left(left)
                            .top_0()
                            .bg(t.surface.opacity(1.))
                            .occlude()
                    })
                    .h_full()
                    .w(px(self.widths[i]))
                    .flex_shrink_0()
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .border_r_1()
                    .border_color(t.foreground.opacity(0.07))
                    .cursor_pointer()
                    .child(ui::with_tooltip(
                        row()
                            .id(("column-type", i))
                            .min_w_0()
                            .gap_2()
                            .text_color(t.secondary.opacity(0.85))
                            .when(col.primary_key, |d| {
                                d.child(
                                    icon(ui::IconName::KeyRound)
                                        .size(px(12.))
                                        .text_color(t.secondary.opacity(0.85)),
                                )
                            })
                            .when(!col.primary_key && references[i], |d| {
                                d.child(icon(ui::IconName::ArrowUpRight).size(px(13.)))
                            })
                            .when(!col.primary_key && !references[i], |d| {
                                d.child(
                                    div()
                                        .w(px(10.))
                                        .whitespace_nowrap()
                                        .font_family(t.mono_font.clone())
                                        .text_size(px(11.))
                                        .child(if numeric[i] {
                                            "#"
                                        } else if json[i] {
                                            "{}"
                                        } else {
                                            "T"
                                        }),
                                )
                            })
                            .child(
                                div()
                                    .truncate()
                                    .text_color(t.secondary)
                                    .text_size(px((grid_font_size - 0.5).max(10.)))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!("{name}{sort}")),
                            ),
                        format!(
                            "{} · {} · {} order · Shift adds · Ctrl clears",
                            name,
                            col.data_type,
                            if table { "Server" } else { "Local" }
                        ),
                    ))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|s, _, w, cx| {
                            // The grid's mouse-down focus must not take the
                            // first keystroke away from the new search field.
                            w.prevent_default();
                            cx.stop_propagation();
                            s.show_grid_columns(w, cx);
                            if s.quick_open {
                                s.pending_focus = Some(s.quick_filter.read(cx).focus_handle(cx));
                            }
                        }),
                    )
                    .on_click(cx.listener(move |s, e: &ClickEvent, _, cx| {
                        let mods = e.modifiers();
                        if mods.control || mods.shift {
                            s.change_order((!mods.control).then_some(i), mods.shift, cx);
                        } else {
                            s.sort_grid_column(i, cx);
                        }
                    }))
                    .child(
                        div()
                            .id(("resize-column", i))
                            .absolute()
                            .right_0()
                            .top_0()
                            .h_full()
                            .w(px(6.))
                            .cursor_col_resize()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    s.resizing = Some((i, f32::from(e.position.x), s.widths[i]));
                                    cx.notify();
                                }),
                            ),
                    ),
            );
        }
        let grid = div()
            .id("grid-horizontal")
            .track_focus(&self.grid_focus)
            .track_scroll(&self.grid_x_scroll)
            .debug_selector(||"data-grid".into())
            .on_key_down(cx.listener(|s,e:&KeyDownEvent,w,cx|{if s.grid_key(e,w,cx){cx.stop_propagation();}}))
            .on_action(cx.listener(|s,_:&Dismiss,w,cx|{if s.grid_focus.is_focused(w){s.selected=None;cx.notify();}else{cx.propagate();}}))
            .flex_1()
            .min_h_0()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .child(
                column().w(px(width)).h_full().child(header).child(
                    uniform_list(
                        "result-rows",
                        rows,
                        cx.processor(move |s, range: std::ops::Range<usize>, window, cx| {
                            let t = cx.omarchy().clone();
                            let mut rendered = Vec::new();
                            let selected_range = s.grid_range(cx);
                            let mut selected_columns=vec![false;columns.len()];
                            if let Some(range)=selected_range{
                                for i in s.projected_columns(range,false){selected_columns[i]=true;}
                            }
                            let overlays=s.table_overlays();
                            for position in range {
                                let r = visible_rows[position];
                                let Some(values) = s.current_result().and_then(|result| result.rows.get(r))
                                else {
                                    continue;
                                };
                                let edited = table && !overlays.is_empty() && values.iter().enumerate().any(|(i, v)| {
                                    crate::grid_ui::effective_cell(&s.table_result, overlays, r, i) != v
                                });
                                let mut line = row()
                                    .id(("grid-row", r))
                                    .gap_0()
                                    .h(px(row_height))
                                    .w(px(width))
                                    .border_b_1()
                                    .border_color(t.foreground.opacity(0.07))
                                    .bg(t.background.opacity(1.))
                                    .when(edited,|d|d.bg(t.warning.opacity(0.055)))
                                    .child(
                                        div()
                                            .id(("row-header",r)).debug_selector(move||format!("row-header-{r}"))
                                            .h_full().flex().justify_end().items_center().cursor_pointer()
                                            .border_r_1().border_color(t.foreground.opacity(0.07))
                                            .when(edited, |d|d.border_l_2().border_color(t.warning))
                                            .font_family(t.mono_font.clone())
                                            .bg(if s.grid.row_selection&&selected_range.is_some_and(|range|position>=range.start().row&&position<=range.end().row){t.accent.opacity(0.18)}else{t.background.opacity(0.)})
                                            .on_click(cx.listener(move|s,e:&ClickEvent,w,cx|{s.select_grid_rows(r,e.modifiers().shift,cx);if !s.has_row_draft(){w.focus(&s.grid_focus,cx);}cx.notify();}))
                                            .w(px(gutter_width))
                                            .flex_shrink_0()
                                            .px_3()
                                            .text_size(px(grid_detail_size))
                                            .text_color(t.secondary.opacity(0.85))
                                            .child(
                                                (r + 1
                                                    + if s.page == Page::Table {
                                                        s.browse_request.offset as usize
                                                    } else {
                                                        0
                                                    })
                                                .to_string(),
                                            ),
                                    );
                                if frozen>0{line=line.child(div().w(px(frozen_width)).flex_shrink_0());}
                                for &(c,pinned) in &cells {
                                    let Some(cell)=values.get(c)else{continue};
                                    let selected = selected_range.is_some_and(|range| {
                                        position >= range.start().row
                                            && position <= range.end().row
                                            && selected_columns[c]
                                    });
                                    let effective = if table {
                                        crate::grid_ui::effective_cell(
                                            &s.table_result,
                                            overlays,
                                            r,
                                            c,
                                        )
                                    } else {
                                        s.query_effective_cell(r,c).unwrap_or(cell)
                                    };
                                    let staged = effective != cell;
                                    let text = match effective {
                                        Cell::Text(v) if v.is_empty() => "\"\"".to_string(),
                                        Cell::Text(v) if v=="\"\"" || v=="NULL" => format!("{v:?}"),
                                        Cell::Text(v) => {
                                            let mut text:String=v.chars().take(500).collect();
                                            if text.len()<v.len(){text.push('…');}
                                            text.replace('\n', " ↵ ").replace('\r', "")
                                        }
                                        Cell::Binary(v) if v.len()>240=>format!("Binary · {} bytes",v.len()),
                                        _=>effective.display(),
                                    };
                                    line = line.child(
                                        div()
                                            .id(("grid-cell", r * columns.len() + c))
                                            .when_some(pinned,|d,left|d.absolute().left(left).top_0().occlude())
                                            .h_full()
                                            .w(px(s.widths.get(c).copied().unwrap_or(170.)))
                                            .flex_shrink_0()
                                            .px_3()
                                            .flex()
                                            .items_center()
                                            .border_r_1().border_color(t.foreground.opacity(0.07))
                                            .when(staged||selected,|d|d.border_1().border_color(if staged{t.warning}else{t.accent}))
                                            .when(numeric[c],|d|d.justify_end())
                                            .bg(if pinned.is_some(){
                                                if staged{t.background.blend(t.warning.opacity(0.115))}
                                                else if selected{t.background.blend(t.selection)}
                                                else{t.background.opacity(1.)}
                                            }else if staged {t.warning.opacity(0.115)} else if selected {
                                                t.selection
                                            } else {
                                                gpui_kit::transparent_black()
                                            })
                                            .text_color(if staged {
                                                t.warning
                                            } else if matches!(effective, Cell::Null) || matches!(effective,Cell::Text(v) if v.is_empty()) {
                                                t.secondary.opacity(0.85)
                                            } else if json[c] {
                                                t.secondary
                                            } else {
                                                t.foreground
                                            })
                                            .font_family(t.mono_font.clone())
                                            .text_size(px(grid_font_size))
                                            .when(matches!(effective,Cell::Null), |d|d.font_family(t.font.clone()).font_weight(FontWeight::MEDIUM).text_size(px((grid_font_size - 2.).max(10.))))
                                            .cursor_pointer()
                                            .when(references[c]&&!staged,|d|d.child(ui::with_tooltip(
                                                div().id(("fk-cell",r*columns.len()+c)).child(icon(ui::IconName::ArrowUpRight).size(px(13.)).text_color(t.secondary))
                                                .on_click(cx.listener(move|s,_,w,cx|{
                                                    cx.stop_propagation();
                                                    if !s.has_row_draft() {
                                                        s.select_grid_cell(r,c,false,cx);
                                                        s.show_relationships(w,cx);
                                                    }
                                                })),"Related rows…")).child(div().flex_1()))
                                            .child(
                                                if let Some(draft) =
                                                    s.grid.draft.as_ref().filter(|d| {
                                                        d.range.start()
                                                            == rowboat_core::grid::GridPosition {
                                                                row: position,
                                                                column: c,
                                                            }
                                                            && s.editing_target()
                                                                == Some(d.target.clone())
                                                            && s.query_draft_current()
                                                    })
                                                {
                                                    div()
                                                        .key_context("RowboatGridDraft")
                                                        // Native input actions and the later-installed
                                                        // application shortcut layer can win key dispatch.
                                                        // Handle both at the draft boundary, before Input
                                                        // consumes secondary Enter or RunQuery bubbles out.
                                                        .capture_action(cx.listener(|_,a:&gpui_kit::base::input::Enter,w,cx|{
                                                            if a.secondary && !a.shift {
                                                                cx.stop_propagation();
                                                                cx.defer_in(w,|s,w,cx|{s.cell_edit_command("enter",true,false,w,cx);});
                                                            }
                                                        }))
                                                        .capture_action(cx.listener(|s,_:&RunQuery,w,cx|{
                                                            cx.stop_propagation();
                                                            if s.shortcut_label("run_query")=="ctrl-enter" {
                                                                cx.defer_in(w,|s,w,cx|{s.cell_edit_command("enter",true,false,w,cx);});
                                                            }
                                                        }))
                                                        .w_full()
                                                        .child(
                                                            ui::textarea(
                                                                "inline-cell-value",
                                                                &draft.value,
                                                                window,
                                                                cx,
                                                            )
                                                            .text_size(px(grid_font_size))
                                                            .font_family(t.mono_font.clone())
                                                            .py(px(0.))
                                                            .h_full(),
                                                        )
                                                        .into_any_element()
                                                } else {
                                                    div()
                                                        .truncate()
                                                        .child(text)
                                                        .into_any_element()
                                                },
                                            )
                                            .when(staged,|d|d.child(div().flex_1()).child(icon(ui::IconName::Pencil).size(px(12.))))
                                            .on_mouse_down(MouseButton::Right,cx.listener(move|s,e:&MouseDownEvent,w,cx|{
                                                if s.has_row_draft() || s.busy {return;}
                                                let in_selection=s.grid_range(cx).is_some_and(|range|
                                                    (range.start().row..=range.end().row).contains(&position)
                                                    && s.projected_columns(range,false).contains(&c));
                                                if !in_selection {s.select_grid_cell(r,c,false,cx);}
                                                s.open_grid_context(e.position-s.grid_x_scroll.bounds().origin,w,cx);
                                                cx.stop_propagation();
                                            }))
                                            .on_mouse_down(MouseButton::Left,cx.listener(move |s,e:&MouseDownEvent,w,cx|{
                                                if s.has_row_draft() || s.busy || s.modal_open() {return;}
                                                s.select_grid_cell(r,c,e.modifiers.shift,cx);
                                                s.grid.dragging = Some(e.position);
                                                w.focus(&s.grid_focus,cx);
                                                cx.notify();
                                            }))
                                            .on_click(cx.listener(
                                                move |s, e: &ClickEvent, w, cx| {
                                                    if matches!(e, ClickEvent::Keyboard(_)) {
                                                        s.select_grid_cell(r,c,e.modifiers().shift,cx);
                                                    }
                                                    if s.grid.draft.is_none(){w.focus(&s.grid_focus,cx);}
                                                    if e.click_count() == 2 {
                                                        if s.grid_writable() {
                                                            s.begin_cell_edit(w, cx);
                                                        } else {
                                                            s.inspect_cell(w, cx);
                                                        }
                                                    }
                                                    cx.notify();
                                                },
                                            )),
                                    );
                                }
                                rendered.push(line);
                            }
                            rendered
                        }),
                    )
                    .track_scroll(&self.grid_scroll)
                    .map(|mut list|{list.style().restrict_scroll_to_axis=Some(true);list})
                    .flex_1()
                    .min_h_0()
                    .w(px(width)),
                ),
            );
        // Scrolling alone does not paint scrollbars in GPUI. Keep both overlays
        // outside the horizontally scrolled content so the vertical track stays
        // at the visible right edge, even when the grid is thousands of pixels wide.
        let grid = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(div().absolute().inset_0().flex().flex_col().child(grid))
            .when(empty_query, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(header_height + 12.))
                        .left(px(16.))
                        .debug_selector(|| "empty-query-rows".into())
                        .child(label(
                            if filtered_empty {
                                "No loaded rows match Find."
                            } else {
                                "This result returned no rows."
                            },
                            cx,
                        )),
                )
            })
            .when(self.column_layout().freeze, |d| {
                let owner = cx.weak_entity();
                let handle = self.grid_x_scroll.clone();
                let viewport = handle.bounds().size.width;
                d.on_children_prepainted(move |_, _, cx| {
                    if handle.offset().x != scroll_x || handle.bounds().size.width != viewport {
                        let owner = owner.clone();
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |_, cx| cx.notify());
                        });
                    }
                })
            })
            .when(self.review_visible() || self.record_panel_open(), |d| {
                let owner = cx.weak_entity();
                let scroll = self.grid_x_scroll.clone();
                let size = scroll.bounds().size;
                d.on_children_prepainted(move |_, _, cx| {
                    if size != scroll.bounds().size {
                        let owner = owner.clone();
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |s, cx| {
                                if s.review_visible() {
                                    s.fit_review_column();
                                } else if s.record_panel_open() {
                                    s.reveal_inspected_cell(cx);
                                } else {
                                    return;
                                }
                                s.reveal_selected_cell();
                                cx.notify();
                            });
                        });
                    }
                })
            })
            .children(self.grid_context(cx))
            .child(
                div()
                    .absolute()
                    .top(px(header_height))
                    .bottom(px(12.))
                    .right_0()
                    .w(px(12.))
                    .debug_selector(|| "results-scrollbar-y".into())
                    .child(
                        ui::scrollbar(
                            "results-scroll-y",
                            gpui_kit::base::ScrollbarAxis::Vertical,
                            &self.grid_scroll,
                            window,
                            cx,
                        )
                        .mode(gpui_kit::base::ScrollbarMode::Hover)
                        .viewport_from_layout(),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right(px(12.))
                    .bottom_0()
                    .h(px(12.))
                    .debug_selector(|| "results-scrollbar-x".into())
                    .child(
                        ui::scrollbar(
                            "results-scroll-x",
                            gpui_kit::base::ScrollbarAxis::Horizontal,
                            &self.grid_x_scroll,
                            window,
                            cx,
                        )
                        .mode(gpui_kit::base::ScrollbarMode::Hover)
                        .viewport_from_layout(),
                    ),
            );
        content.child(grid).into_any_element()
    }

    fn empty_results(&self, cx: &App) -> AnyElement {
        let t = cx.omarchy();
        let (title, hint) = if self.database.is_some() {
            (
                "Run a query to see results",
                "Open a table in the explorer, or run a SQL query above.",
            )
        } else if self.owner.is_some() {
            if self.busy {
                (
                    "Connecting…",
                    "You can keep editing while Rowboat connects.",
                )
            } else {
                (
                    "Workspace offline",
                    "You can edit SQL offline. Connect to run it.",
                )
            }
        } else {
            (
                "Connect to get started",
                "Add a PostgreSQL, MySQL or SQLite connection.",
            )
        };
        column()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .p_8()
            .child(icon(ui::IconName::Table).size(px(32.)).text_color(t.accent))
            .child(
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.bright)
                    .child(title),
            )
            .child(
                div()
                    .text_size(interface_size(cx))
                    .text_color(t.secondary)
                    .child(hint),
            )
            .into_any_element()
    }

    fn render_structure(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::advanced::definition_ui::matches;
        use crate::management::Operation;
        let needle = self
            .advanced
            .structure_filter
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let sqlite = self
            .profile
            .as_ref()
            .is_some_and(|p| p.engine == Engine::Sqlite);
        let t = cx.omarchy().clone();
        let mut content = column()
            .p_4()
            .gap_1()
            .child(
                row()
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Table structure"),
                    )
                    .child(div().flex_1())
                    .child(action(
                        "copy-ddl",
                        "Copy DDL",
                        false,
                        !self.structure.definition.is_empty(),
                        cx,
                        |s, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                s.structure.definition.clone(),
                            ));
                            s.status = "Definition copied".into();
                            cx.notify();
                        },
                    )),
            )
            .child(
                row()
                    .flex_wrap()
                    .child(action(
                        "manage-structure",
                        if sqlite {
                            "Columns & indexes…"
                        } else {
                            "Alter columns, indexes & keys…"
                        },
                        true,
                        self.structure_action_enabled(Operation::AddColumn),
                        cx,
                        |s, w, cx| {
                            s.show_management(crate::management::Operation::AddColumn, None, w, cx)
                        },
                    ))
                    .child(action(
                        "rename-table",
                        "Rename table…",
                        false,
                        self.structure_action_enabled(Operation::RenameTable),
                        cx,
                        |s, w, cx| {
                            s.show_management(
                                crate::management::Operation::RenameTable,
                                None,
                                w,
                                cx,
                            )
                        },
                    ))
                    .child(action(
                        "drop-table",
                        "Drop table…",
                        false,
                        self.structure_action_enabled(Operation::DropTable),
                        cx,
                        |s, w, cx| {
                            s.show_management(crate::management::Operation::DropTable, None, w, cx)
                        },
                    ))
                    .child(action(
                        "inspect-schema",
                        "Inspect schema / indexes / FKs…",
                        false,
                        self.structure_action_enabled(Operation::InspectConstraints),
                        cx,
                        |s, w, cx| s.show_management(Operation::InspectConstraints, None, w, cx),
                    )),
            )
            .child(section("COLUMNS", cx));
        if sqlite {
            content = content.child(label("SQLite native schema. Type/default/nullability and constraint alterations require an unsupported table rebuild; index rename is unavailable. Mutations support ordinary tables only, excluding views, virtual/shadow/internal objects.", cx));
        }
        for col in self.structure.columns.iter().filter(|col| {
            matches(
                &needle,
                &[
                    &col.name,
                    &col.data_type,
                    if col.primary_key { "primary key" } else { "" },
                ],
            )
        }) {
            let name = col.name.clone();
            content = content.child(
                row()
                    .py_2()
                    .flex_wrap()
                    .border_b_1()
                    .border_color(t.divider())
                    .child(
                        row()
                            .gap_1()
                            .w(px(220.))
                            .font_family(t.mono_font.clone())
                            .when(col.primary_key, |d| {
                                d.child(
                                    icon(ui::IconName::KeyRound)
                                        .size(px(14.))
                                        .text_color(t.accent),
                                )
                            })
                            .child(div().truncate().child(col.name.clone())),
                    )
                    .child(
                        div()
                            .w(px(180.))
                            .text_color(t.accent)
                            .child(col.data_type.clone()),
                    )
                    .child(
                        div()
                            .w(px(100.))
                            .child(if col.nullable { "NULL" } else { "NOT NULL" }),
                    )
                    .child(ui::with_tooltip(
                        div()
                            .id(format!("column-default-{}", col.name))
                            .max_w(px(260.))
                            .truncate()
                            .text_color(t.secondary)
                            .child(col.default_value.clone().unwrap_or_default()),
                        col.default_value.clone().unwrap_or_default(),
                    ))
                    .child(div().flex_1())
                    .child(action(
                        format!("alter-column-{name}"),
                        if sqlite {
                            "Rename column…"
                        } else {
                            "Alter / generated…"
                        },
                        false,
                        self.structure_action_enabled(if sqlite {
                            Operation::RenameColumn
                        } else {
                            Operation::AlterColumn
                        }),
                        cx,
                        move |s, w, cx| {
                            if s.profile
                                .as_ref()
                                .is_some_and(|p| p.engine == Engine::MySql)
                            {
                                s.show_advanced_column(name.clone(), w, cx);
                                return;
                            }
                            s.show_management(
                                if sqlite {
                                    Operation::RenameColumn
                                } else {
                                    Operation::AlterColumn
                                },
                                Some(name.clone()),
                                w,
                                cx,
                            )
                        },
                    )),
            );
        }
        content = content.child(section("INDEXES", cx));
        if self.structure.indexes.is_empty() {
            content = content.child(label("No indexes reported", cx));
        }
        for index in self.structure.indexes.iter().filter(|i| {
            matches(
                &needle,
                &[
                    &i.name,
                    &i.columns,
                    &i.definition,
                    if i.unique { "unique index" } else { "index" },
                ],
            )
        }) {
            let rename = index.name.clone();
            let drop_name = index.name.clone();
            content = content.child(
                column()
                    .gap_1()
                    .py_2()
                    .child(
                        row()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(index.name.clone()),
                            )
                            .child(label(if index.unique { "UNIQUE" } else { "INDEX" }, cx))
                            .child(div().flex_1())
                            .child(action(
                                format!("rename-index-{rename}"),
                                "Rename…",
                                false,
                                self.structure_action_enabled(Operation::RenameIndex),
                                cx,
                                move |s, w, cx| {
                                    s.show_management(
                                        crate::management::Operation::RenameIndex,
                                        Some(rename.clone()),
                                        w,
                                        cx,
                                    )
                                },
                            ))
                            .child(action(
                                format!("drop-index-{drop_name}"),
                                "Drop…",
                                false,
                                self.structure_action_enabled(Operation::DropIndex)
                                    && (!sqlite
                                        || !index.name.to_ascii_lowercase().starts_with("sqlite_")),
                                cx,
                                move |s, w, cx| {
                                    s.show_management(
                                        crate::management::Operation::DropIndex,
                                        Some(drop_name.clone()),
                                        w,
                                        cx,
                                    )
                                },
                            )),
                    )
                    .child(label(index.columns.clone(), cx))
                    .child(
                        div()
                            .font_family(t.mono_font.clone())
                            .text_size(px(11.))
                            .child(index.definition.clone()),
                    ),
            );
        }
        content = content.child(section("FOREIGN KEYS", cx));
        if self.structure.foreign_keys.is_empty() {
            content = content.child(label("No foreign keys reported", cx));
        }
        for key in self.structure.foreign_keys.iter().filter(|k| {
            matches(
                &needle,
                &[
                    "foreign key",
                    &k.name,
                    &k.columns,
                    &k.referenced_table,
                    &k.referenced_columns,
                ],
            )
        }) {
            let name = key.name.clone();
            content = content.child(
                column()
                    .gap_1()
                    .py_2()
                    .child(
                        row()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(key.name.clone()),
                            )
                            .child(div().flex_1())
                            .child(action(
                                format!("drop-fk-{name}"),
                                "Drop foreign key…",
                                false,
                                self.structure_action_enabled(Operation::DropForeignKey),
                                cx,
                                move |s, w, cx| {
                                    s.show_management(
                                        crate::management::Operation::DropForeignKey,
                                        Some(name.clone()),
                                        w,
                                        cx,
                                    )
                                },
                            )),
                    )
                    .child(format!(
                        "{} → {} ({})",
                        key.columns, key.referenced_table, key.referenced_columns
                    ))
                    .child(label(
                        format!("ON UPDATE {} · ON DELETE {}", key.on_update, key.on_delete),
                        cx,
                    )),
            );
        }
        if needle.is_empty() {
            content = content.child(section(self.definition_heading(), cx)).child(
                div()
                    .p_4()
                    .bg(t.inset.opacity(1.))
                    .font_family(t.mono_font.clone())
                    .text_size(px(12.))
                    .child(if self.structure.definition.is_empty() {
                        "No definition reported · metadata may be incomplete".into()
                    } else {
                        self.structure.definition.clone()
                    }),
            );
        }
        column()
            .size_full()
            .min_h_0()
            .child(div().px_4().pt_2().flex_shrink_0().child(ui::input(
                "structure-filter",
                &self.advanced.structure_filter,
                window,
                cx,
            )))
            .child(
                div()
                    .id("structure-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(content),
            )
            .into_any_element()
    }

    fn render_connection_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.omarchy().clone();
        let form = self.form.as_ref().unwrap();
        let validation = if form.validation_attempted {
            form.validation_errors(cx)
        } else {
            Vec::new()
        };
        let feedback = form.test_feedback(cx);
        let free = !self.busy;
        let field = |key: &'static str,
                     title: &'static str,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            let error = validation
                .iter()
                .find(|(field, _)| *field == key)
                .map(|(_, message)| *message);
            let reveal = form.reveal_field == Some(key);
            let input = if key == "connection-password" {
                &form.password
            } else {
                &form.fields[key]
            };
            let owner = cx.weak_entity();
            let instance = form.instance;
            column()
                .flex_1()
                .gap_1()
                .child(label(title, cx))
                .child(
                    div()
                        .border_1()
                        .rounded(px(7.))
                        .border_color(if error.is_some() {
                            t.danger
                        } else {
                            transparent_black()
                        })
                        .child(
                            ui::input(key, input, window, cx)
                                .aria_label(title)
                                .when_some(error, |input, message| input.aria_description(message))
                                .debug_selector(move || key.into()),
                        ),
                )
                .when_some(error, |d, message| {
                    d.child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.danger)
                            .child(message)
                            .debug_selector(move || format!("connection-error-{key}")),
                    )
                })
                .when(reveal, |d| {
                    d.on_children_prepainted(move |bounds, _, cx| {
                        let (Some(first), Some(last)) = (bounds.first(), bounds.last()) else {
                            return;
                        };
                        let top = first.top();
                        let bottom = last.bottom();
                        let owner = owner.clone();
                        cx.defer(move |cx| {
                            let _ = owner.update(cx, |s, cx| {
                                let Some(f) = s.form.as_mut().filter(|f| {
                                    f.instance == instance && f.reveal_field == Some(key)
                                }) else {
                                    return;
                                };
                                let viewport = f.scroll.bounds();
                                let mut offset = f.scroll.offset();
                                if top < viewport.top() {
                                    offset.y += viewport.top() - top;
                                } else if bottom > viewport.bottom() {
                                    offset.y -= bottom - viewport.bottom();
                                }
                                offset.y = offset.y.clamp(-f.scroll.max_offset().y, px(0.));
                                f.scroll.set_offset(offset);
                                f.reveal_field = None;
                                cx.notify();
                            });
                        });
                    })
                })
        };
        let new_profile = !self
            .shared
            .borrow()
            .state
            .connections
            .iter()
            .any(|p| p.id == form.id);
        let mut engines = row().gap_3();
        for (id, engine) in [
            ("engine-postgres", Engine::Postgres),
            ("engine-mysql", Engine::MySql),
            ("engine-sqlite", Engine::Sqlite),
        ] {
            engines = engines.child(
                action(
                    id,
                    engine.descriptor().name,
                    false,
                    free,
                    cx,
                    move |s, w, cx| {
                        if let Some(f) = &mut s.form
                            && f.engine != engine
                        {
                            let name = &f.fields["name"];
                            if new_profile
                                && name.read(cx).value().as_ref()
                                    == format!("Local {}", f.engine.descriptor().name)
                            {
                                name.update(cx, |n, cx| {
                                    n.set_value(
                                        format!("Local {}", engine.descriptor().name),
                                        w,
                                        cx,
                                    )
                                });
                            }
                            f.select_engine(engine, w, cx);
                            s.connection_flow.issue = None;
                        }
                        cx.notify();
                    },
                )
                .debug_selector(move || id.into())
                .h(px(33.))
                .border_color(t.border)
                .when(form.engine == engine, |b| {
                    b.bg(t.hover_fill())
                        .border_color(t.foreground.opacity(0.32))
                        .text_color(t.foreground)
                })
                .flex_1(),
            );
        }
        let mut body = column()
            .gap_3()
            .p_5()
            .child(engines)
            .when(!form.is_file(), |d| {
                d.child(
                    column()
                        .gap_2()
                        .child(
                            row()
                                .flex_wrap()
                                .child(label("Connection URL · optional", cx))
                                .child(div().flex_1())
                                .child(
                                    action(
                                        "paste-connection-url",
                                        "Paste URL",
                                        false,
                                        free,
                                        cx,
                                        |s, w, cx| s.paste_connection_url(w, cx),
                                    )
                                    .debug_selector(|| "paste-connection-url".into()),
                                ),
                        )
                        .child(
                            row()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .capture_key_down(cx.listener(
                                            |s, e: &KeyDownEvent, w, cx| {
                                                if e.keystroke.key == "enter"
                                                    && !e.keystroke.modifiers.modified()
                                                {
                                                    s.fill_connection_from_url(w, cx);
                                                    cx.stop_propagation();
                                                }
                                            },
                                        ))
                                        .child(
                                            ui::input(
                                                "connection-url-input",
                                                &form.url,
                                                window,
                                                cx,
                                            )
                                            .border_color(if form.url_error.is_some() {
                                                t.danger
                                            } else {
                                                t.foreground.opacity(0.16)
                                            })
                                            .debug_selector(|| "connection-url-input".into()),
                                        ),
                                )
                                .child(
                                    action(
                                        "fill-connection-url",
                                        "Fill fields",
                                        false,
                                        free,
                                        cx,
                                        |s, w, cx| {
                                            s.fill_connection_from_url(w, cx);
                                        },
                                    )
                                    .debug_selector(|| "fill-connection-url".into()),
                                ),
                        )
                        .when_some(form.url_error.clone(), |d, error| {
                            d.child(div().text_color(t.danger).child(error))
                        }),
                )
            })
            .child(
                row()
                    .gap_4()
                    .child(field("name", "Connection name", window, cx))
                    .child(field("group", "Group", window, cx)),
            );
        if form.is_file() {
            use rowboat_core::SqliteOpenMode;
            let create = form.file_mode == SqliteOpenMode::CreateIfMissing;
            body = body
                .child(field("file_path", "Database file path", window, cx))
                .child(
                    row()
                        .child(
                            action(
                                "sqlite-open-existing",
                                "Open existing",
                                false,
                                free,
                                cx,
                                |s, _, cx| {
                                    if let Some(f) = &mut s.form {
                                        f.file_mode = SqliteOpenMode::OpenExisting;
                                        f.file_request = None;
                                        f.draft_changed();
                                    }
                                    cx.notify();
                                },
                            )
                            .debug_selector(|| "sqlite-open-existing".into())
                            .selected(!create),
                        )
                        .child(
                            action(
                                "sqlite-create",
                                "Create if missing",
                                false,
                                free && !form.read_only,
                                cx,
                                |s, _, cx| {
                                    if let Some(f) = &mut s.form {
                                        f.file_mode = SqliteOpenMode::CreateIfMissing;
                                        f.file_request = None;
                                        f.draft_changed();
                                    }
                                    cx.notify();
                                },
                            )
                            .debug_selector(|| "sqlite-create".into())
                            .selected(create),
                        )
                        .child(
                            action(
                                "sqlite-choose-file",
                                "Choose file…",
                                false,
                                free && form.file_request.is_none(),
                                cx,
                                |s, w, cx| s.choose_database_file(w, cx),
                            )
                            .debug_selector(|| "sqlite-choose-file".into()),
                        ),
                )
                .child(label(
                    if create {
                        "Creates a missing database on Connect. Existing files are preserved."
                    } else {
                        "Opens an existing database. A missing file is an error."
                    },
                    cx,
                ))
                .child(
                    action(
                        "toggle-read-only",
                        if form.read_only {
                            "☑  Read-only file"
                        } else {
                            "☐  Read-only file"
                        },
                        false,
                        free,
                        cx,
                        |s, _, cx| {
                            if let Some(f) = &mut s.form {
                                f.read_only = !f.read_only;
                                if f.read_only {
                                    f.file_mode = SqliteOpenMode::OpenExisting;
                                }
                                f.file_request = None;
                                f.draft_changed();
                            }
                            cx.notify();
                        },
                    )
                    .self_start(),
                );
        } else {
            body = body.child(row().gap_4().child(field("host","Host",window,cx)).child(div().w(px(125.)).child(field("port","Port",window,cx))))
            .child(row().gap_4().child(field("database","Database",window,cx)).child(field("username","Username",window,cx)))
            .child(column().gap_2().child(field("connection-password", "Password", window, cx).flex_none()).child(label(if self.connection_flow.reconnecting {
                "For this session only. Saved credentials won’t change."
            } else {
                "For this session only, unless you choose to save it in your system keyring."
            },cx)))
            .child(row().child(action("toggle-read-only",if form.read_only{"☑  Read-only session"}else{"☐  Read-only session"},false,free,cx,|s,_,cx|{if let Some(f)=&mut s.form{f.read_only = !f.read_only;f.draft_changed();}cx.notify();})).child(div().flex_1())
                .child(action("toggle-advanced",if form.advanced{"▴  TLS & SSH"}else{"▾  TLS & SSH"},false,true,cx,|s,_,cx|{if let Some(f)=&mut s.form{f.advanced = !f.advanced;}cx.notify();})));
        }
        if form.has_exact_password() {
            body = body.child(label("The imported password is retained exactly in memory, including characters this single-line field cannot display. Changing the password replaces the imported value.", cx));
        }
        if !form.is_file() && form.advanced {
            body = body
                .child(section("TLS / SSL", cx))
                .child(field(
                    "ssl_mode",
                    "Mode · disable / prefer / require / verify-ca / verify-full",
                    window,
                    cx,
                ))
                .child(field("ssl_ca", "CA certificate path", window, cx))
                .child(
                    row()
                        .gap_4()
                        .child(field("ssl_cert", "Client certificate path", window, cx))
                        .child(field("ssl_key", "Client key path", window, cx)),
                )
                .child(action(
                    "toggle-ssh",
                    if form.ssh {
                        "☑  Connect through SSH tunnel"
                    } else {
                        "☐  Connect through SSH tunnel"
                    },
                    false,
                    free,
                    cx,
                    |s, _, cx| {
                        if let Some(f) = &mut s.form {
                            f.ssh = !f.ssh;
                            f.draft_changed();
                        }
                        cx.notify();
                    },
                ));
            if form.ssh {
                body=body.child(row().gap_4().child(field("ssh_host","SSH host",window,cx)).child(div().w(px(125.)).child(field("ssh_port","SSH port",window,cx))))
                .child(row().gap_4().child(field("ssh_username","SSH username",window,cx)).child(field("ssh_identity","Identity file · optional",window,cx))).child(label("Uses your SSH agent or identity file and existing trusted known_hosts entries.",cx));
            }
        }
        if !form.is_file() && !self.connection_flow.reconnecting {
            body = body.child(
                row()
                    .child(action(
                        "remember-password",
                        if form.remember {
                            "☑ Remember password in system keyring"
                        } else {
                            "☐ Remember password in system keyring"
                        },
                        false,
                        free && !form.keyring_loading,
                        cx,
                        |s, _, cx| {
                            if let Some(f) = &mut s.form {
                                f.remember = !f.remember;
                                f.remember_touched = true;
                                f.draft_changed();
                            }
                            cx.notify();
                        },
                    ))
                    .child(label(
                        if form.keyring_loading {
                            "Checking keyring…"
                        } else if form.credential_exists && !form.remember {
                            "Save to remove the stored keyring password."
                        } else {
                            ""
                        },
                        cx,
                    )),
            );
            body = body.child(
                action(
                    "copy-connection-url",
                    "Copy password-free URL",
                    false,
                    free,
                    cx,
                    |s, _, cx| s.copy_connection_url(cx),
                )
                .self_start(),
            );
        }
        let footer = row()
            .p_4()
            .flex_shrink_0()
            .flex_wrap()
            .border_t_1()
            .border_color(t.divider())
            .child(label(
                if !self.transaction_known && (!self.loaded || !self.shared.borrow().writable) {
                    "Recovery storage unavailable; restore it before replacing the session."
                } else if self.connection_flow.reconnecting {
                    "Reconnect does not save profile or keyring changes."
                } else if self.loaded {
                    "Connection profiles are stored locally."
                } else {
                    "Local state unavailable; profiles cannot be saved."
                },
                cx,
            ))
            .child(div().flex_1())
            .child(
                action(
                    "test-connection",
                    if form.test_request.is_some() {
                        "Testing…"
                    } else {
                        "Test connection"
                    },
                    false,
                    free && !form.keyring_loading
                        && form.file_request.is_none()
                        && form.test_request.is_none(),
                    cx,
                    |s, w, cx| {
                        if s.prepare_connection_action(w, cx) {
                            s.test_connection(cx);
                        }
                    },
                )
                .debug_selector(|| "test-connection".into()),
            )
            .when(!self.connection_flow.reconnecting, |d| {
                d.child(
                    action(
                        "save-connection",
                        "Save",
                        false,
                        free && self.loaded && !form.keyring_loading && form.file_request.is_none(),
                        cx,
                        |s, w, cx| {
                            if s.prepare_connection_action(w, cx) {
                                s.save_connection(false, cx);
                            }
                        },
                    )
                    .debug_selector(|| "save-connection".into()),
                )
            })
            .child(
                action(
                    "connect",
                    if self.connection_flow.reconnecting
                        && self.recovery_action() == Some(Remedy::Retry)
                        && self.transaction_known
                    {
                        "Retry"
                    } else if self.connection_flow.reconnecting && self.transaction_known {
                        "Reconnect"
                    } else if self.connection_flow.reconnecting {
                        "Replace session & reconnect"
                    } else if self.transaction_known {
                        "Save & Connect"
                    } else {
                        "Save & Replace session"
                    },
                    true,
                    free && (self.loaded
                        || self.connection_flow.reconnecting && self.transaction_known)
                        && !form.keyring_loading
                        && form.file_request.is_none()
                        && (self.transaction_known
                            || form.confirm_replace && self.shared.borrow().writable),
                    cx,
                    |s, w, cx| {
                        if !s.prepare_connection_action(w, cx) {
                            return;
                        }
                        if s.transaction_known {
                            s.save_connection(true, cx);
                        } else {
                            s.replace_unknown_session(cx);
                        }
                    },
                )
                .debug_selector(|| "connect".into()),
            );
        // The replacement acknowledgement belongs next to its action, even
        // when the form has scrolled to a validation error.
        let mut footer = column().flex_shrink_0().when_some(self.error.clone(), |d, error| {
            d.child(row().px_4().py_2()
                .child(div().id("connection-error").flex_1().min_w_0().max_h(px(80.)).overflow_y_scroll()
                    .text_color(t.danger).child(error))
                .when_some(self.recovery_action().filter(|r| *r != Remedy::Retry), |d, remedy| {
                    d.child(action("fix-connection", remedy.label(), false, free && form.file_request.is_none(), cx,
                        Self::recover_connection).debug_selector(|| "fix-connection".into()))
                }))
        }).when(!self.transaction_known, |footer| {
            let message = "Replacing this session cannot confirm whether earlier writes committed. SQL and parameters stay open; staged edits are detached. Nothing is replayed.";
            let acknowledgement = if form.confirm_replace {
                "☑ I understand the previous outcome is unconfirmed"
            } else {
                "☐ I understand the previous outcome is unconfirmed"
            };
            footer.child(column().px_4().py_2().gap_1()
                .border_t_1().border_color(t.border)
                .bg(t.warning.opacity(0.06))
                .child(label(message, cx))
                .child(action("confirm-session-replacement", acknowledgement, false, free, cx,
                    |s,_,cx| {
                        if let Some(form) = &mut s.form { form.confirm_replace = !form.confirm_replace; }
                        cx.notify();
                    }).self_start().debug_selector(||"confirm-session-replacement".into())))
        }).child(footer);
        if let Some(success) = feedback
            && let Some((_, message)) = &form.test_result
        {
            footer = footer.child(
                column()
                    .id("connection-test-result")
                    .debug_selector(|| "connection-test-result".into())
                    .max_h(px(130.))
                    .overflow_y_scroll()
                    .p_3()
                    .gap_1()
                    .border_t_1()
                    .border_color(if success { t.success } else { t.danger })
                    .bg(if success {
                        t.success.opacity(0.10)
                    } else {
                        t.danger.opacity(0.10)
                    })
                    .child(
                        row()
                            .child(icon(if success {
                                ui::IconName::Check
                            } else {
                                ui::IconName::Info
                            }))
                            .text_color(if success { t.success } else { t.danger })
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(if success {
                                "Connection verified"
                            } else {
                                "Connection test failed"
                            }))
                            .debug_selector(move || {
                                if success {
                                    "connection-test-success".into()
                                } else {
                                    "connection-test-failure".into()
                                }
                            }),
                    )
                    .child(label(message.clone(), cx)),
            );
        } else if form.test_request.is_some() {
            footer = footer.child(crate::loading_ui::header(
                "Testing a temporary connection · nothing saved",
                window,
                cx,
            ));
        } else if form.test_stale || form.test_result.is_some() {
            footer = footer.child(
                label(
                    "Connection settings changed · test again to verify this target.",
                    cx,
                )
                .px_3()
                .pb_3(),
            );
        }
        self.modal(
            "connection",
            if self.connection_flow.reconnecting {
                "Reconnect"
            } else if !new_profile {
                "Connection settings"
            } else {
                "New connection"
            },
            column()
                .id("connection-form-frame")
                .debug_selector(|| "connection-form-frame".into())
                .w(px(664.))
                .h(if form.is_file() && self.transaction_known {
                    px(416.)
                } else {
                    px(684.)
                })
                .child(ui::scroll_view(
                    "connection-scroll",
                    &form.scroll,
                    body,
                    window,
                    cx,
                ))
                .child(footer),
            cx,
        )
    }

    fn render_row_editor(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.omarchy().clone();
        let editor = self.row_editor.as_ref().unwrap();
        let insert = editor.original.is_none();
        let mut body = column().p_5().gap_3().child(label(
            if insert {
                "Typing includes a column. Uncheck it to use the database default. Check an empty field to send empty text."
            } else {
                "Changes are staged first. SQL NULL is distinct from empty text."
            },
            cx,
        ));
        for (i, field) in editor.fields.iter().enumerate() {
            body = body.child(
                row()
                    .gap_3()
                    .child(
                        column()
                            .w(px(170.))
                            .gap_1()
                            .child(div().truncate().child(field.name.clone()))
                            .child(label(field.data_type.clone(), cx)),
                    )
                    .child(
                        action(
                            ("row-include", i),
                            if field.include { "☑" } else { "☐" },
                            false,
                            true,
                            cx,
                            move |s, _, cx| {
                                if let Some(e) = &mut s.row_editor {
                                    e.fields[i].include = !e.fields[i].include;
                                }
                                cx.notify();
                            },
                        )
                        .accessibility_label(format!("Include {}", field.name))
                        .debug_selector(move || format!("row-include-{i}")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .opacity(if field.include && !field.null {
                                1.
                            } else {
                                0.4
                            })
                            .child(
                                ui::textarea(("row-value", i), &field.value, window, cx)
                                    .min_h(px(36.))
                                    .h(px(56.))
                                    .debug_selector(move || format!("row-value-{i}")),
                            ),
                    )
                    .child(
                        action(("row-null", i), "NULL", false, true, cx, move |s, _, cx| {
                            if let Some(e) = &mut s.row_editor {
                                e.fields[i].null = !e.fields[i].null;
                                e.fields[i].include = true;
                            }
                            cx.notify();
                        })
                        .accessibility_label(format!("Set {} to NULL", field.name))
                        .selected(field.include && field.null),
                    ),
            );
        }
        body = body.child(label(
            "Text preserves line breaks. Enter binary values as hex (0x00ff). Empty is distinct from NULL.",
            cx,
        ));
        let footer = row()
            .flex_shrink_0()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(t.border)
            .child(label(
                format!(
                    "{} of {} columns included",
                    editor.fields.iter().filter(|f| f.include).count(),
                    editor.fields.len()
                ),
                cx,
            ))
            .child(div().flex_1())
            .child(
                action("stage-row", "Stage change", true, true, cx, |s, _, cx| {
                    s.stage_editor(cx)
                })
                .debug_selector(|| "stage-row".into()),
            );
        let title = if insert { "Insert row" } else { "Edit row" };
        self.modal(
            "row-editor",
            format!(
                "{title} · {}.{}",
                editor.target.table.schema, editor.target.table.name
            ),
            column()
                .w(px(752.))
                .h(px(178. + 68. * editor.fields.len().min(8) as f32))
                .child(ui::scroll_panel("row-edit-scroll", body, window, cx).flex_1())
                .child(footer),
            cx,
        )
    }

    /// Title and resize controls are outside the content viewport. The palette
    /// and plan viewer supply a custom header containing their primary tools.
    pub(crate) fn modal(
        &self,
        kind: &'static str,
        title: impl Into<SharedString>,
        content: impl Styled + IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = title.into();
        let t = cx.omarchy().clone();
        let viewport = size(self.viewport.width, self.viewport.height - px(40.));
        let custom = title.is_empty();
        let explicit = self.dialogs.size(kind, viewport);
        let bounds = explicit.unwrap_or(viewport - size(px(32.), px(32.)));
        let height = (bounds.height - if custom { px(2.) } else { px(50.) }).max(px(88.));
        let width = bounds.width - px(2.);
        let close_id = match kind {
            "relationships-diagram" => "diagram-close",
            "schema-change" => "management-close",
            "backup-restore" => "close-transfer",
            _ => "modal-dismiss",
        };
        let surface = column()
            .max_w(width)
            .max_h(bounds.height - px(2.))
            .text_size(interface_size(cx))
            .when(!custom, |surface| {
                surface.child(
                    row()
                        .h(px(48.))
                        .flex_shrink_0()
                        .pl_5()
                        .pr_3()
                        .gap_1()
                        .border_b_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(16.))
                                .child(title.clone()),
                        )
                        .child(self.dialogs.maximize_button(kind, cx))
                        .child(ui::with_tooltip(
                            ui::icon_button(
                                close_id,
                                ui::IconName::Close,
                                "Close dialog",
                                ui::ButtonVariant::Secondary,
                                cx,
                            )
                            .size(px(28.))
                            .text_color(t.secondary)
                            .disabled(self.busy && kind != "relationships-diagram")
                            .debug_selector(move || close_id.into())
                            .on_click(cx.listener(|s, _, w, cx| {
                                if s.profile_editor {
                                    s.form = None;
                                    cx.notify();
                                } else {
                                    w.dispatch_action(Box::new(Dismiss), cx);
                                }
                            })),
                            "Close · Esc",
                        )),
                )
            })
            .child(
                div()
                    .id("modal-viewport-scroll")
                    .min_h_0()
                    .min_w_0()
                    .flex_1()
                    .overflow_scroll()
                    .child(
                        content
                            .when(explicit.is_some(), |s| s.w_full().h_full())
                            .max_w(width)
                            .max_h(height),
                    ),
            );
        let label = if custom {
            if kind == "performance" {
                "Query plan".into()
            } else {
                kind.replace('-', " ").into()
            }
        } else {
            title
        };
        self.dialogs
            .overlay(kind, label, viewport, &self.modal_focus, surface, cx)
    }
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.viewport = window.viewport_size();
        if self.page != Page::History || self.saved_queries_view {
            self.cancel_history_delete();
        }
        if !self.grid_is_rendered()
            || self.selected_cell().is_none()
            || self.modal_open()
            || self.busy
        {
            self.grid.context = None;
        }
        self.sync_assistant_scope();
        if !self.modal_open() {
            self.dialogs.stop_drag();
        }
        if self.profile_editor {
            return column()
                .relative()
                .size_full()
                .track_focus(&self.focus)
                .when(self.form.is_some(), |d| {
                    d.child(self.render_connection_form(window, cx))
                })
                .into_any_element();
        }
        if self.close_requested {
            self.pending_focus = None;
            if self.backup_control().is_some() {
                return column()
                    .size_full()
                    .occlude()
                    .track_focus(&self.focus)
                    .key_context("RowboatModal")
                    .on_action(cx.listener(|s, _: &ModalNext, w, cx| {
                        crate::keyboard_ui::modal_focus(false, &s.focus, w, cx)
                    }))
                    .on_action(cx.listener(|s, _: &ModalPrevious, w, cx| {
                        crate::keyboard_ui::modal_focus(true, &s.focus, w, cx)
                    }))
                    .bg(cx.omarchy().background)
                    .text_color(cx.omarchy().foreground)
                    .items_center()
                    .justify_center()
                    .child(self.backup_progress(window, cx))
                    .into_any_element();
            }
            return div()
                .size_full()
                .track_focus(&self.focus)
                .occlude()
                .p_6()
                .bg(cx.omarchy().background)
                .text_color(cx.omarchy().foreground)
                .child("Workspace actions are paused while the main window finishes its operation.")
                .into_any_element();
        }
        if let Some(focus) = self.pending_focus.take() {
            window.focus(&focus, cx);
        }
        self.repair_keyboard_focus(window, cx);
        if self.modal_open() && (self.focus.is_focused(window) || window.focused(cx).is_none()) {
            window.focus(&self.modal_focus, cx);
        } else if !self.modal_open()
            && (self.modal_focus.is_focused(window) || window.focused(cx).is_none())
        {
            window.focus(&self.focus, cx);
        }
        let t = cx.omarchy().clone();
        let header = (!self.in_shell).then(|| self.standalone_header(cx));
        let sidebar = self.render_sidebar(window, cx);
        let sidebar_width =
            px(f32::from(self.view_memory.panes.sidebar.unwrap_or(224)).clamp(184., 450.))
                .min((window.viewport_size().width - px(416.)).max(px(184.)));
        let body = match self.page {
            Page::Query => self.render_query(window, cx),
            Page::Table => self.render_table(window, cx),
            Page::History => self.render_library(window, cx),
            Page::Tools => self.render_tools(window, cx),
            Page::Objects => self.render_objects_page(window, cx),
            Page::Dashboard => self.render_dashboard(cx),
        };
        let assistant_overlay = self.assistant.open && self.viewport.width < px(1120.);
        let mut assistant_panel = self
            .assistant
            .open
            .then(|| self.render_assistant(window, cx));
        let body = if self.assistant.open && !assistant_overlay {
            row()
                .gap_0()
                .w_full()
                .h_full()
                .min_w_0()
                .overflow_hidden()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(body),
                )
                .children(assistant_panel.take())
                .into_any_element()
        } else {
            body
        };
        let status = self.status_bar(window, cx);
        let body = column()
            .size_full()
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .child(status);
        let mut root = column()
            .id("rowboat-workbench")
            .relative()
            .key_context("Rowboat")
            .track_focus(&self.focus)
            .size_full()
            .bg(t.inset)
            .text_color(t.foreground)
            .font_family(t.font.clone())
            .text_size(interface_size(cx))
            .capture_action(cx.listener(|s, _: &Dismiss, window, cx| {
                if s.dismiss_diagram(window, cx) {
                    cx.stop_propagation();
                } else if s.preferences_picker_open(cx) {
                    window.dispatch_action(Box::new(gpui_kit::base::actions::Cancel), cx);
                    cx.stop_propagation();
                } else {
                    cx.propagate();
                }
            }))
            .capture_action(
                cx.listener(|s, _: &gpui_kit::base::actions::Cancel, window, cx| {
                    if s.preferences_form.is_some() && !s.preferences_picker_open(cx) {
                        s.dismiss_preferences(window, cx);
                        cx.stop_propagation();
                    } else {
                        cx.propagate();
                    }
                }),
            )
            .capture_key_down(cx.listener(|s, event: &KeyDownEvent, window, cx| {
                if s.preferences_picker_open(cx) {
                    if event.keystroke.key == "escape" {
                        window.dispatch_action(Box::new(gpui_kit::base::actions::Cancel), cx);
                        cx.stop_propagation();
                    }
                    // The choice popup owns navigation and Tab until it closes.
                    return;
                }
                if !s.modal_open()
                    && s.explorer_filter
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(window)
                    && matches!(
                        event.keystroke.key.as_str(),
                        "up" | "down" | "home" | "end" | "enter"
                    )
                {
                    s.explorer_key(&event.keystroke.key, window, cx);
                    cx.stop_propagation();
                    return;
                }
                let mods = event.keystroke.modifiers;
                if mods.alt
                    && !mods.control
                    && !mods.platform
                    && !mods.shift
                    && matches!(event.keystroke.key.as_str(), "left" | "right")
                    && s.page == Page::Table
                    && (s.focus.is_focused(window) || s.grid_focus.is_focused(window))
                    && !s.modal_open()
                    && !s.busy
                    && !s.close_requested
                    && !s.has_row_draft()
                    && !s.shared.borrow().shell_modal_open
                {
                    s.navigate_table_history(event.keystroke.key == "right", cx);
                    cx.stop_propagation();
                    return;
                }
                if s.cell_edit_key(event, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                // A menu inside a dialog owns its first Escape.
                if event.keystroke.key == "escape" && ui::menu_open(window) {
                    return;
                }
                if s.modal_open() && event.keystroke.key == "escape" {
                    window.dispatch_action(Box::new(Dismiss), cx);
                    cx.stop_propagation();
                    return;
                }
                if s.modal_open()
                    && event.keystroke.key == "tab"
                    && !event.keystroke.modifiers.control
                {
                    let before = window.focused(cx);
                    for _ in 0..256 {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                        if s.modal_focus.contains_focused(window, cx)
                            || window.focused(cx) == before
                        {
                            break;
                        }
                    }
                    cx.stop_propagation();
                    return;
                }
                if event.keystroke.key == "escape" && s.dismiss_access(window, cx) {
                    cx.stop_propagation();
                    return;
                }
                let key = event.keystroke.key.as_str();
                let modifiers = event.keystroke.modifiers;
                if modifiers.control
                    && rowboat_services::environment_os("ROWBOAT_TRACE_KEYS").is_some()
                {
                    eprintln!(
                        "rowboat-key capture key={key:?} ctrl={} shift={} alt={} platform={}",
                        modifiers.control, modifiers.shift, modifiers.alt, modifiers.platform
                    );
                }
            }))
            // Only the focused SQL pane handles run actions. Never route a
            // shortcut from a grid, explorer or form to the last active editor.
            .on_action(cx.listener(|s, _: &NamespaceUp, w, cx| s.namespace_key("up", w, cx)))
            .on_action(cx.listener(|s, _: &NamespaceDown, w, cx| s.namespace_key("down", w, cx)))
            .on_action(cx.listener(|s, _: &NamespaceFirst, w, cx| s.namespace_key("home", w, cx)))
            .on_action(cx.listener(|s, _: &NamespaceLast, w, cx| s.namespace_key("end", w, cx)))
            .on_action(cx.listener(|s, _: &NamespaceChoose, w, cx| s.namespace_key("enter", w, cx)))
            .on_action(cx.listener(|s, _: &FocusGrid, w, cx| s.focus_grid(w, cx)))
            .on_action(cx.listener(|s, _: &StageCell, w, cx| {
                s.cell_edit_command("enter", true, false, w, cx);
            }))
            .on_action(cx.listener(|s, _: &NextCell, w, cx| {
                s.cell_edit_command("tab", false, false, w, cx);
            }))
            .on_action(cx.listener(|s, _: &PreviousCell, w, cx| {
                s.cell_edit_command("tab", false, true, w, cx);
            }))
            .on_action(cx.listener(|s, _: &CancelCell, w, cx| {
                s.cell_edit_command("escape", false, false, w, cx);
            }))
            .on_action(cx.listener(|s, _: &ModalNext, w, cx| {
                if s.preferences_picker_open(cx) {
                    w.dispatch_action(Box::new(gpui_kit::base::input::IndentInline), cx);
                } else {
                    crate::keyboard_ui::modal_focus(false, &s.modal_focus, w, cx)
                }
            }))
            .on_action(cx.listener(|s, _: &ModalPrevious, w, cx| {
                if s.preferences_picker_open(cx) {
                    w.dispatch_action(Box::new(gpui_kit::base::input::OutdentInline), cx);
                } else {
                    crate::keyboard_ui::modal_focus(true, &s.modal_focus, w, cx)
                }
            }))
            .on_action(cx.listener(|s, _: &ExplorerUp, w, cx| s.explorer_key("up", w, cx)))
            .on_action(cx.listener(|s, _: &ExplorerDown, w, cx| s.explorer_key("down", w, cx)))
            .on_action(cx.listener(|s, _: &ExplorerFirst, w, cx| s.explorer_key("home", w, cx)))
            .on_action(cx.listener(|s, _: &ExplorerLast, w, cx| s.explorer_key("end", w, cx)))
            .on_action(cx.listener(|s, _: &ExplorerOpen, w, cx| s.explorer_key("enter", w, cx)))
            .on_action(cx.listener(|s, _: &NextSnippet, w, cx| {
                if !s.advance_snippet(w, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|s, _: &PreviousSnippet, w, cx| {
                if !s.previous_snippet(w, cx) {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|s, _: &ExpandSnippet, w, cx| s.expand_snippet_trigger(w, cx)))
            .on_action(cx.listener(|s, _: &PreviousResult, _, cx| s.navigate_result(false, cx)))
            .on_action(cx.listener(|s, _: &NextResult, _, cx| s.navigate_result(true, cx)))
            .on_action(cx.listener(|s, _: &NewQuery, w, cx| s.new_query(None, w, cx)))
            .on_action(cx.listener(|s, _: &FormatQuery, w, cx| s.format_query(w, cx)))
            .on_action(cx.listener(|s, _: &NewConnection, w, cx| s.show_connection(None, w, cx)))
            .on_action(cx.listener(|s, _: &CopyCell, _, cx| s.copy_cell(cx)))
            .on_action(cx.listener(|s, _: &CompleteSql, w, cx| s.complete_sql(w, cx)))
            .on_action(cx.listener(|s, _: &CloseQuery, w, cx| s.close_document(w, cx)))
            .on_action(cx.listener(|s, _: &ReopenTab, w, cx| s.reopen_tab(w, cx)))
            .on_action(cx.listener(|s, _: &QuickOpen, w, cx| {
                s.show_palette(w, cx);
            }))
            .on_action(cx.listener(|s, _: &CommandPalette, w, cx| s.show_commands(w, cx)))
            .on_action(cx.listener(|s, _: &ShowPreferences, w, cx| s.show_preferences(w, cx)))
            .on_action(cx.listener(|s, _: &Dismiss, w, cx| {
                if s.dismiss_diagram(w, cx) {
                    return;
                }
                if s.dismiss_palette(w, cx) {
                    return;
                }
                if s.busy || s.close_requested {
                    return;
                }
                if s.dismiss_definition(w, cx) || s.dismiss_library(w, cx) {
                    return;
                }
                if s.tabs[s.active_tab].show_parameters {
                    s.dismiss_parameters(w, cx);
                    return;
                }
                if s.namespace.picker.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.custom_metrics.editor.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.snippet_active(s.tabs[s.active_tab].id)
                    && s.tabs[s.active_tab]
                        .editor
                        .read(cx)
                        .focus_handle(cx)
                        .is_focused(w)
                {
                    s.snippet_session = None;
                    cx.notify();
                    return;
                }
                if s.dashboards.editor.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.grid.paste.take().is_some() {
                    w.focus(&s.grid_focus, cx);
                    cx.notify();
                    return;
                }
                if s.data_transfer.is_some() {
                    s.dismiss_data_transfer();
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.explain.as_ref().is_some_and(|e| e.open) {
                    s.dismiss_explain();
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.objects.dialog.is_some() {
                    if !s.busy {
                        s.objects.dialog = None;
                        w.focus(&s.focus, cx);
                    }
                    cx.notify();
                    return;
                }
                if s.relationships.is_some() {
                    s.dismiss_relationships();
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.filters.editor.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.column_form.is_some() && !s.busy {
                    s.column_form = None;
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.dismiss_access(w, cx) {
                    return;
                }
                if s.snippet_form.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.recovery.open && !s.busy {
                    s.close_recovery();
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.dismiss_preferences(w, cx) {
                    return;
                }
                if s.dismiss_grid_inspector(w, cx) {
                    return;
                }
                if s.grid.draft.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.url_input.is_some() {
                    s.url_input = None;
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.transfer.take().is_some() {
                    w.focus(&s.focus, cx);
                    cx.notify();
                    return;
                }
                if s.management.is_some() {
                    if !s.busy {
                        s.management = None;
                        w.focus(&s.focus, cx);
                        cx.notify();
                    }
                    return;
                }
                if s.advanced.designer.is_some() {
                    if !s.busy {
                        s.advanced.designer = None;
                        w.focus(&s.focus, cx);
                        cx.notify();
                    }
                    return;
                }
                if !s.busy {
                    s.form = None;
                    s.connection_flow.reconnecting = false;
                    s.row_editor = None;
                }
                s.quick_open = false;
                s.dismiss_completions(cx);
                s.close_tab_requested = None;
                s.error = None;
                w.focus(&s.focus, cx);
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                if let Some((dock, start, initial)) = s.view_memory.resizing {
                    if e.dragging() {
                        let panes = &mut s.view_memory.panes;
                        if dock == crate::grid_ui::record_inspector::RecordDock::Right {
                            panes.inspector_width =
                                Some(f32::from(initial + start - e.position.x).clamp(300., 720.)
                                    as u16);
                        } else {
                            panes.inspector_height =
                                Some(f32::from(initial + start - e.position.y).clamp(124., 600.)
                                    as u16);
                        }
                        cx.notify();
                    } else {
                        s.view_memory.resizing = None;
                    }
                }
                if s.grid.dragging.is_some() {
                    if e.dragging() {
                        s.drag_grid_selection(w, cx);
                    } else {
                        s.grid.dragging = None;
                    }
                }
                if let Some((start, width)) = s.assistant.resize {
                    if e.dragging() {
                        s.assistant.width =
                            (width + f32::from(start - e.position.x)).clamp(320., 720.);
                        cx.notify();
                    } else {
                        s.assistant.resize = None;
                    }
                }
                if let Some((i, start, width)) = s.resizing {
                    if e.dragging() && i < s.widths.len() {
                        if i + 1 == s.widths.len() {
                            s.grid.auto_last_width = None;
                        }
                        s.widths[i] = (width + f32::from(e.position.x) - start).clamp(75., 800.);
                        cx.notify();
                    } else {
                        s.resizing = None;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, _| {
                    s.grid.dragging = None;
                    s.resizing = None;
                    s.assistant.resize = None;
                    s.view_memory.resizing = None;
                }),
            )
            .children(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mx(px(7.))
                    .mb(px(7.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(t.border)
                    .overflow_hidden()
                    .bg(t.background)
                    .child(
                        ui::resizable("workspace-split", Axis::Horizontal, cx)
                            .with_state(&self.sidebar_split)
                            .child(
                                ui::resizable_panel()
                                    .size(sidebar_width)
                                    .size_range(px(184.)..px(450.))
                                    .child(sidebar),
                            )
                            .child(
                                ui::resizable_panel()
                                    .size(
                                        (window.viewport_size().width - sidebar_width - px(16.))
                                            .max(px(400.)),
                                    )
                                    .size_range(px(400.)..px(4000.))
                                    .child(body),
                            ),
                    ),
            );
        if assistant_overlay {
            root = root.child(
                div()
                    .absolute()
                    .top(px(48.))
                    .bottom(px(33.))
                    .right_0()
                    .children(assistant_panel),
            );
        }
        if !self.recovery.detached.is_empty() || self.recovery.error.is_some() {
            root = root.child(
                row()
                    .px_4()
                    .py_2()
                    .child(label(
                        self.recovery.error.clone().unwrap_or_else(|| {
                            format!(
                                "{} detached staged-edit recovery batches · no mutations restored",
                                self.recovery.detached.len()
                            )
                        }),
                        cx,
                    ))
                    .child(action(
                        "open-recovered-edits",
                        "Recovery…",
                        false,
                        !self.busy,
                        cx,
                        |s, w, cx| s.show_recovery(w, cx),
                    )),
            );
        }
        if self.form.is_some() {
            root = root.child(self.render_connection_form(window, cx));
        }
        if self.namespace.picker.is_some() {
            root = root.child(self.render_namespaces(window, cx));
        }
        if self.preferences_form.is_some() {
            root = root.child(self.render_preferences(window, cx));
        }
        if self.library.form.is_some() {
            root = root.child(self.render_library_form(window, cx));
        }
        if self.diagram.open {
            root = root.child(self.render_diagram(window, cx));
        }
        if self.recovery.open {
            root = root.child(self.render_recovery(window, cx));
        }
        if self.snippet_form.is_some() {
            root = root.child(self.render_snippets(window, cx));
        }
        if self.access_matrix.is_some() {
            root = root.child(self.render_access_matrix(window, cx));
        }
        if self.custom_metrics.editor.is_some() {
            root = root.child(self.render_custom_editor(window, cx));
        }
        if self.column_form.is_some() {
            root = root.child(self.render_advanced_column(window, cx));
        }
        if self.filters.editor.is_some() {
            root = root.child(self.render_filters(window, cx));
        }
        if self.relationships.is_some() {
            root = root.child(self.render_relationships(window, cx));
        }
        if self.dashboards.editor.is_some() {
            root = root.child(self.render_dashboard_editor(window, cx));
        }
        if self.data_transfer.is_some() {
            root = root.child(self.render_data_transfer(window, cx));
        }
        if self.advanced.definition.is_some() {
            root = root.child(self.render_definition(window, cx));
        } else if self.explain.as_ref().is_some_and(|e| e.open) {
            root = root.child(self.render_explain(window, cx));
        }
        if self.objects.dialog.is_some() {
            root = root.child(self.render_object_definition(window, cx));
        }
        if self.url_input.is_some() {
            root = root.child(self.render_connection_url(window, cx));
        }
        if self.row_editor.is_some() {
            root = root.child(self.render_row_editor(window, cx));
        }
        if self.grid.inspector.is_some() {
            root = root.child(self.render_cell_inspector(window, cx));
        }
        if self.grid.paste.is_some() {
            root = root.child(self.render_paste(window, cx));
        }
        if self.transfer.is_some() {
            root = root.child(self.render_transfer(window, cx));
        }
        if self.quick_open {
            root = root.child(self.render_palette(window, cx));
        }
        if self.advanced.designer.is_some() {
            root = root.child(self.render_designer(window, cx));
        }
        if self.management.is_some() {
            root = root.child(self.render_management(window, cx));
        }
        if self.tabs[self.active_tab].show_parameters {
            root = root.child(self.render_parameters(window, cx));
        }
        if self.close_tab_requested.is_some() {
            root = root.child(self.render_close_guard(window, cx));
        }
        if let Some(error) = self
            .error
            .clone()
            .filter(|_| self.preferences_form.is_none() && self.form.is_none())
            .filter(|_| {
                self.transfer.is_none()
                    && !self.tabs[self.active_tab].show_parameters
                    && self.advanced.definition.is_none()
            })
            .filter(|_| self.execution.inline_error.is_none())
        {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(45.))
                    .right(px(18.))
                    .w(px(568.).min(self.viewport.width - px(36.)))
                    .rounded(px(10.))
                    .max_h(px(240.))
                    .border_1()
                    .border_color(t.danger)
                    .bg(t.background.opacity(1.))
                    .shadow_lg()
                    .child(
                        row()
                            .px_4()
                            .py_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.danger)
                                    .child(if self.recovery_action().is_some() {
                                        "Connection failed"
                                    } else {
                                        "Unable to complete operation"
                                    }),
                            )
                            .child(div().flex_1())
                            .when_some(self.recovery_action(), |d, remedy| {
                                d.child(
                                    action(
                                        "fix-connection",
                                        remedy.label(),
                                        true,
                                        self.reconnect_available(),
                                        cx,
                                        Self::recover_connection,
                                    )
                                    .debug_selector(|| "fix-connection".into()),
                                )
                            })
                            .when(
                                self.owner.is_some()
                                    && self.recovery_action().is_none_or(|r| r == Remedy::Retry),
                                |d| {
                                    d.child(
                                        action(
                                            "reconnect-error",
                                            "Reconnect…",
                                            false,
                                            self.reconnect_available(),
                                            cx,
                                            |s, w, cx| s.reconnect(w, cx),
                                        )
                                        .debug_selector(|| "reconnect-error".into()),
                                    )
                                },
                            )
                            .child(action(
                                "dismiss-error",
                                "✕",
                                false,
                                true,
                                cx,
                                |s, _, cx| {
                                    s.error = None;
                                    s.connection_flow.issue = None;
                                    cx.notify();
                                },
                            )),
                    )
                    .child(
                        div()
                            .id("error-scroll")
                            .max_h(px(170.))
                            .overflow_y_scroll()
                            .px_4()
                            .pb_4()
                            .text_size(px(12.))
                            .child(error),
                    ),
            );
        }
        root.into_any_element()
    }
}
