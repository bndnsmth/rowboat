//! Review the bound change set next to its grid, with one fixed Apply location.
use super::*;
use gpui_omarchy::IconName as I;
use rowboat_core::RowChange;

fn value(cell: &Cell) -> String {
    match cell {
        Cell::Text(v) if v.is_empty() => "\"\"".into(),
        Cell::Text(v) if v == "NULL" || v == "\"\"" => format!("{v:?}"),
        Cell::Text(v) => {
            let mut text: String = v.chars().take(200).collect();
            if text.len() < v.len() {
                text.push('…');
            }
            text.replace('\n', " ↵ ")
        }
        Cell::Binary(v) => format!("Binary · {} bytes", v.len()),
        Cell::Null => "NULL".into(),
    }
}

fn diff_line(cell: &Cell, before: bool, cx: &App) -> Div {
    let t = cx.omarchy();
    let (tone, fill) = match (t.name.as_ref(), before) {
        ("Rowboat Light", true) => (rgb(0x842f29).into(), rgb(0xfef0ef).into()),
        ("Rowboat Light", false) => (rgb(0x145a36).into(), rgb(0xe7f7ec).into()),
        (_, true) => (t.danger, t.danger.opacity(0.09)),
        (_, false) => (t.success, t.success.opacity(0.09)),
    };
    row()
        .px_3()
        .gap_3()
        .rounded(px(6.))
        .bg(fill)
        .text_color(tone)
        .h(px(34.))
        .flex_shrink_0()
        .child(if before { "−" } else { "+" })
        .child(
            div()
                .flex_1()
                .truncate()
                .font_family(t.mono_font.clone())
                .text_size(px(13.))
                .child(value(cell)),
        )
        .child(
            div()
                .text_size(px(12.))
                .child(if before { "Original" } else { "Staged" }),
        )
}

impl Workbench {
    fn jump_to_change(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.change_target != self.editing_target() || !self.review_visible() {
            return;
        }
        let Some(RowChange::Update { original, .. } | RowChange::Delete { original }) =
            self.changes.get(index)
        else {
            return;
        };
        let Some(result) = self.current_result() else {
            return;
        };
        let structure = self.editing_structure();
        let visible = self.visible_grid_rows(cx);
        let mut matches = visible.iter().enumerate().filter(|&(_, &i)| {
            let row = &result.rows[i];
            original.len() == row.len()
                && structure.columns.len() == row.len()
                && structure
                    .columns
                    .iter()
                    .zip(row)
                    .all(|(c, v)| original.iter().any(|(k, o)| *k == c.name && o == v))
        });
        if let Some((i, &row)) = matches.next()
            && matches.next().is_none()
            && let Some(&column) = self.column_order().0.first()
        {
            if !self.grid_is_rendered() {
                self.end_review(w, cx);
            }
            self.select_grid_cell(row, column, false, cx);
            self.reveal_grid_cell(i, column);
            w.focus(&self.grid_focus, cx);
        } else {
            self.fail("Original row is not uniquely visible. Check the page or local Find.".into());
        }
        cx.notify();
    }
    pub(crate) fn end_review(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Query {
            self.query_edit.review = false;
        } else {
            self.table_page = TablePage::Content;
        }
        w.focus(&self.grid_focus, cx);
        cx.notify();
    }

    pub(super) fn with_review(
        &self,
        body: AnyElement,
        reviewing: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !reviewing {
            return body;
        }
        let t = cx.omarchy().clone();
        let n = self.changes.len();
        let query = self.page == Page::Query;
        let enabled = !self.busy && !self.has_row_draft();
        let mut list = column().gap_3();
        let (profile, relation) = if let (Some(target), Some(p)) =
            (&self.change_target, &self.profile)
        {
            let offset = self.review_offset.min((n.saturating_sub(1) / 50) * 50);
            let columns = self.editing_structure().columns;
            for (i, change) in self.changes.iter().enumerate().skip(offset).take(50) {
                let (verb, original, values) = match change {
                    RowChange::Insert { values } => ("Insert row", None, Some(values)),
                    RowChange::Update { original, values } => {
                        ("Update row", Some(original), Some(values))
                    }
                    RowChange::Delete { original } => ("Delete row", Some(original), None),
                };
                let keys = original
                    .into_iter()
                    .flatten()
                    .filter(|(k, _)| columns.iter().any(|c| c.primary_key && c.name == *k))
                    .map(|(k, v)| format!("{k} = {}", value(v)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut card = column().flex_shrink_0().gap_2().child(
                    row()
                        .h(px(32.))
                        .gap_3()
                        .child(icon(I::Pencil).size(px(15.)).text_color(t.warning))
                        .child(ui::with_tooltip(
                            div()
                                .id(("action-verb", i))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(verb),
                            crate::review_ui::summary(change, &columns),
                        ))
                        .child(
                            label(keys, cx)
                                .text_size(px(12.))
                                .truncate()
                                .font_family(t.mono_font.clone())
                                .flex_1(),
                        )
                        .when(original.is_some(), |bar| {
                            bar.child(
                                action(
                                    ("jump-change", i),
                                    "Jump",
                                    false,
                                    enabled,
                                    cx,
                                    move |s, w, cx| s.jump_to_change(i, w, cx),
                                )
                                .px_1()
                                .accessibility_label("Jump to original row"),
                            )
                        })
                        .child(
                            action(
                                ("remove-change", i),
                                "",
                                false,
                                enabled,
                                cx,
                                move |s, w, cx| {
                                    if i >= s.changes.len() || s.busy {
                                        return;
                                    }
                                    s.changes.remove(i);
                                    s.review_details.clear();
                                    s.review_collapsed.clear();
                                    if s.changes.is_empty() {
                                        s.change_target = None;
                                        s.query_edit.batch = None;
                                        s.status = "Change undone".into();
                                        s.end_review(w, cx);
                                    }
                                    cx.notify();
                                },
                            )
                            .px_1()
                            .text_size(px(12.))
                            .accessibility_label("Undo change")
                            .child(icon(I::Undo2).size(px(14.)))
                            .child("Undo"),
                        ),
                );
                if let Some(values) = values {
                    if values.is_empty() {
                        card = card.child(label("Server defaults", cx));
                    }
                    for (field, after) in values.iter().take(32) {
                        let before = original.and_then(|o| o.iter().find(|(k, _)| k == field));
                        card = card
                            .child(
                                div()
                                    .mt_1()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(field.clone()),
                            )
                            .child(
                                column()
                                    .gap_1()
                                    .when_some(before, |d, (_, v)| d.child(diff_line(v, true, cx)))
                                    .child(diff_line(after, false, cx)),
                            );
                    }
                    if values.len() > 32 {
                        card = card.child(label(
                            format!(
                                "{} more fields · see SQL preview and full JSON",
                                values.len() - 32
                            ),
                            cx,
                        ));
                    }
                }
                if let Some(fields) = original {
                    let collapsed = (n > 1) != self.review_collapsed.contains(&i);
                    card = card.child(
                        action(("original", i), "", false, true, cx, move |s, _, cx| {
                            if !s.review_collapsed.remove(&i) {
                                s.review_collapsed.insert(i);
                            }
                            cx.notify();
                        })
                        .mt_2()
                        .px_0()
                        .justify_start()
                        .accessibility_label("Original row")
                        .child(
                            icon(if collapsed {
                                I::ChevronRight
                            } else {
                                I::ChevronDown
                            })
                            .size(px(13.)),
                        )
                        .child("Original row"),
                    );
                    if !collapsed {
                        let mut fields_view = column()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(t.border)
                            .bg(t.surface)
                            .px_3()
                            .py_2();
                        for (k, v) in fields.iter().take(32) {
                            fields_view = fields_view.child(
                                row()
                                    .h(px(26.))
                                    .text_size(px(12.))
                                    .flex_shrink_0()
                                    .child(
                                        div()
                                            .text_color(t.secondary)
                                            .w(px(104.))
                                            .truncate()
                                            .child(k.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .font_family(t.mono_font.clone())
                                            .child(value(v)),
                                    ),
                            );
                        }
                        if fields.len() > 32 {
                            fields_view = fields_view.child(label(
                                format!("{} more · copy full JSON below", fields.len() - 32),
                                cx,
                            ));
                        }
                        card = card.child(fields_view);
                    }
                }
                let expanded = self.review_details.contains(&i);
                let sql = if query {
                    self.query_plan()
                        .ok_or_else(|| anyhow::anyhow!("Query proof no longer available"))
                        .and_then(|plan| plan.preview_changes(std::slice::from_ref(change)))
                } else {
                    rowboat_core::sql::preview_changes(
                        p.engine,
                        &target.table,
                        std::slice::from_ref(change),
                    )
                }
                .unwrap_or_else(|e| e.to_string());
                let mut preview: String = sql.chars().take(4000).collect();
                if preview.len() < sql.len() {
                    preview.push_str("… (preview shortened; copy for full SQL)");
                }
                card = card.child(
                    row()
                        .mt_1()
                        .child(
                            action(
                                ("change-details", i),
                                "",
                                false,
                                true,
                                cx,
                                move |s, _, cx| {
                                    if !s.review_details.remove(&i) {
                                        s.review_details.insert(i);
                                    }
                                    cx.notify();
                                },
                            )
                            .debug_selector(move || format!("change-details-{i}"))
                            .flex_1()
                            .justify_start()
                            .px_0()
                            .accessibility_label("SQL preview and full originals")
                            .child(
                                icon(if expanded {
                                    I::ChevronDown
                                } else {
                                    I::ChevronRight
                                })
                                .size(px(13.)),
                            )
                            .child("SQL preview"),
                        )
                        .child(icon_action(
                            ("copy-change", i),
                            I::Copy,
                            "Copy SQL preview",
                            true,
                            cx,
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(sql.clone()))
                            },
                        )),
                );
                if expanded {
                    card = card.child(
                        action(
                            ("copy-change-evidence", i),
                            "Copy full original / draft JSON",
                            false,
                            true,
                            cx,
                            move |s, _, cx| {
                                if let Some(change) = s.changes.get(i)
                                    && let Ok(data) = serde_json::to_string_pretty(change)
                                {
                                    cx.write_to_clipboard(ClipboardItem::new_string(data));
                                }
                            },
                        )
                        .debug_selector(move || format!("copy-change-evidence-{i}")),
                    );
                    card = card.child(
                        div()
                            .text_size(px(12.))
                            .child(crate::staging::readable(change)),
                    );
                }
                if expanded || query {
                    card = card
                        .child(label("Illustration only · Apply uses bound values", cx))
                        .child(
                            div()
                                .id(("query-update-preview", i))
                                .debug_selector(move || format!("query-update-preview-{i}"))
                                .overflow_x_scroll()
                                .font_family(t.mono_font.clone())
                                .text_size(px(12.))
                                .child(preview),
                        );
                }
                list = list.child(card.pb_3().border_b_1().border_color(t.border));
            }
            if n > 50 {
                list = list.child(
                    row()
                        .child(icon_action(
                            "changes-prev",
                            I::ChevronLeft,
                            "Previous changes",
                            offset > 0,
                            cx,
                            move |s, _, cx| {
                                s.review_offset = offset.saturating_sub(50);
                                cx.notify();
                            },
                        ))
                        .child(label(
                            format!("{}–{} of {n}", offset + 1, (offset + 50).min(n)),
                            cx,
                        ))
                        .child(icon_action(
                            "changes-next",
                            I::ChevronRight,
                            "Next changes",
                            offset + 50 < n,
                            cx,
                            move |s, _, cx| {
                                s.review_offset = offset + 50;
                                cx.notify();
                            },
                        )),
                );
            }
            (
                p.name.clone(),
                format!("{}.{}", target.table.schema, target.table.name),
            )
        } else {
            ("No pending changes".into(), String::new())
        };
        if !query && self.filter_expression().is_some() {
            list = list
                .child(label("Changed rows may leave this filtered view.", cx).text_size(px(12.)));
        }
        if n > 1 {
            list = list.child(action(
                "revert-changes",
                "Discard all",
                false,
                enabled,
                cx,
                |s, w, cx| {
                    s.changes.clear();
                    s.change_target = None;
                    s.query_edit.batch = None;
                    s.review_details.clear();
                    s.review_collapsed.clear();
                    s.status = "Staged changes discarded".into();
                    s.end_review(w, cx)
                },
            ));
        }
        let commit = if !self.transaction_known {
            "Transaction status unknown."
        } else if self.transaction {
            "Apply writes to the open transaction."
        } else if n == 1 {
            "Applying commits this change immediately."
        } else {
            "Applying commits these changes immediately."
        };
        let panel = column()
            .w(px(if self.viewport.width < px(1100.) {
                310.
            } else {
                338.
            }))
            .h_full()
            .flex_shrink_0()
            .text_size(interface_size(cx))
            .border_l_1()
            .border_color(t.border)
            .px_5()
            .bg(t.background)
            .child(
                column()
                    .pt(px(6.))
                    .pb_4()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(t.border)
                    .child(
                        row()
                            .h(px(36.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(interface_size(cx) + px(2.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Review changes"),
                            )
                            .child(icon_action(
                                "back-content",
                                I::Close,
                                "Close review",
                                enabled,
                                cx,
                                |s, w, cx| s.end_review(w, cx),
                            )),
                    )
                    .child(ui::with_tooltip(
                        row()
                            .id("review-target")
                            .text_color(t.secondary)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(profile.clone()),
                            )
                            .when(!relation.is_empty(), |d| {
                                d.child("/").child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(t.mono_font.clone())
                                        .text_size(px(12.))
                                        .child(relation.clone()),
                                )
                            }),
                        format!("{profile} / {relation}"),
                    )),
            )
            .child(
                div()
                    .id("changes-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py_2()
                    .child(list),
            )
            .child(
                column()
                    .id("review-actions")
                    .debug_selector(|| "review-actions".into())
                    .flex_shrink_0()
                    .py_4()
                    .child(
                        label("Rowboat checks for conflicts before writing.", cx)
                            .text_size(px(12.)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(commit),
                    )
                    .child(
                        action(
                            "apply-changes",
                            if self.busy {
                                "Applying…".into()
                            } else {
                                format!("Apply {n} change{}", if n == 1 { "" } else { "s" })
                            },
                            true,
                            enabled && self.grid_writable() && n > 0 && self.transaction_known,
                            cx,
                            |s, _, cx| s.apply_changes(cx),
                        )
                        .debug_selector(|| "apply-changes".into())
                        .h(px(34.))
                        .mt_3()
                        .w_full(),
                    ),
            );
        if self.viewport.width < px(900.) || self.assistant.open {
            return row()
                .justify_center()
                .size_full()
                .child(panel)
                .into_any_element();
        }
        row()
            .size_full()
            .gap_0()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(body),
            )
            .child(panel)
            .into_any_element()
    }
}
