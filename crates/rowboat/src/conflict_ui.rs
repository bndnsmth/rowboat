//! Detached changes are evidence only. Starting over always fetches a new page
//! and builds a new editor from the freshly verified row, never the saved draft.
use super::*;
use crate::{
    app::{Page, TablePage},
    filters_ui::BoundFilter,
    ui::{self, ActiveTheme},
};

pub(crate) struct Checked {
    id: String,
    index: usize,
    result: Result<QueryResult, String>,
}
pub(super) struct Comparison {
    id: String,
    index: usize,
    total: usize,
    target: RowTarget,
    change: RowChange,
    current: Option<Result<QueryResult, String>>,
}
pub(super) struct Fresh {
    target: RowTarget,
    checked: QueryResult,
    edit: bool,
}

impl Workbench {
    pub(crate) fn close_recovery(&mut self) {
        self.recovery.conflict = None;
        self.recovery.open = false;
    }

    pub(crate) fn offer_conflict_review(
        &mut self,
        state: rowboat_core::ApplyState,
        conflict: Option<usize>,
        error: String,
        cx: &mut Context<Self>,
    ) {
        self.fail(apply_failure(state, error));
        if state == rowboat_core::ApplyState::RolledBack
            && let Some(index) = conflict
            && !self.close_requested
            && let Some(batch) = self.recovery.detached.last()
            && batch.phase == RecoveryPhase::RolledBack
        {
            let id = batch.id.clone();
            self.recovery.open = true;
            self.pending_focus = Some(self.focus.clone());
            if self.transaction_known && !self.transaction {
                self.check_conflict(&id, index, cx);
            }
        }
    }

    pub(crate) fn check_conflict(&mut self, id: &str, index: usize, cx: &mut Context<Self>) {
        if self.busy
            || !self.recovery.open
            || self.close_requested
            || self.has_row_draft()
            || !self.transaction_known
            || self.transaction
            || !self.changes.is_empty()
        {
            return;
        }
        let start = (|| -> Result<_> {
            let batch = self
                .recovery
                .detached
                .iter()
                .find(|b| b.id == id)
                .ok_or_else(|| anyhow::anyhow!("Batch no longer available"))?;
            batch.validate()?;
            let profile = self
                .profile
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("Connect the original profile first"))?;
            ensure!(
                batch.owner == profile.id && batch.profile == profile_binding(profile)?,
                "Reconnect the exact original database before checking this row"
            );
            let db = self
                .database
                .clone()
                .ok_or_else(|| anyhow::anyhow!("Connect the original database first"))?;
            let changes: Vec<RowChange> = serde_json::from_str(&batch.changes)?;
            let total = changes.len();
            let change = changes
                .into_iter()
                .nth(index)
                .ok_or_else(|| anyhow::anyhow!("No such change"))?;
            let key = batch.key_values(&change);
            let target = RowTarget {
                connection_id: profile.id.clone(),
                session_generation: self.session_generation,
                table: batch.table.clone(),
            };
            Ok((
                db,
                key,
                Comparison {
                    id: id.into(),
                    index,
                    total,
                    target,
                    change,
                    current: None,
                },
            ))
        })();
        match start {
            Err(e) => self.recovery.error = Some(e.to_string()),
            Ok((db, key, mut review)) => {
                let id = id.to_owned();
                let table = review.target.table.clone();
                if let Ok(key) = key {
                    self.busy = true;
                    let tx = self.tx.clone();
                    self.runtime.spawn(async move {
                        let result = db
                            .inspect_by_key(&table, &key)
                            .await
                            .map_err(|e| format!("{e:#}"));
                        let _ = tx.send(Event::Conflict(Box::new(Checked { id, index, result })));
                    });
                } else {
                    review.current = Some(Err(
                        "No complete explicit primary key. Check this change manually.".into(),
                    ));
                }
                self.recovery.conflict = Some(review);
            }
        }
        cx.notify();
    }

    pub(crate) fn receive_conflict(&mut self, checked: Checked, cx: &mut Context<Self>) {
        let Some(review) = &mut self.recovery.conflict else {
            return;
        };
        if review.id != checked.id || review.index != checked.index {
            return;
        }
        self.busy = false;
        if review.target.session_generation != self.session_generation
            || self.profile.as_ref().map(|p| &p.id) != Some(&review.target.connection_id)
        {
            self.close_recovery();
        } else {
            review.current = Some(checked.result);
        }
        cx.notify();
    }

    pub(crate) fn open_checked_row(&mut self, edit: bool, cx: &mut Context<Self>) {
        if self.busy
            || self.close_requested
            || !self.recovery.open
            || !self.transaction_known
            || self.transaction
            || !self.changes.is_empty()
            || self.has_row_draft()
        {
            return;
        }
        let Some(review) = &self.recovery.conflict else {
            return;
        };
        let Some(batch) = self.recovery.detached.iter().find(|b| b.id == review.id) else {
            return;
        };
        let Some(Ok(checked)) = &review.current else {
            return;
        };
        if checked.rows.len() != 1
            || self.database.is_none()
            || review.target.session_generation != self.session_generation
            || self
                .profile
                .as_ref()
                .is_none_or(|p| profile_binding(p).ok().as_ref() != Some(&batch.profile))
            || (edit && batch.phase != RecoveryPhase::RolledBack)
        {
            return;
        }
        let Ok(expression) = batch.key_filter(&review.change) else {
            return;
        };
        let target = review.target.clone();
        if self.table_tabs.pending.is_some() && !self.park_table(false) {
            cx.notify();
            return;
        }
        let Some(review) = self.recovery.conflict.take() else {
            return;
        };
        let Some(Ok(checked)) = review.current else {
            return;
        };
        self.recovery.fresh = Some(Fresh {
            target: target.clone(),
            checked,
            edit,
        });
        self.close_recovery();
        if self.table.is_some() {
            self.remember_relationship();
        }
        self.grid = Default::default();
        self.widths.clear();
        self.table = Some(target.table.clone());
        self.filters.active = Some(BoundFilter {
            target,
            expression,
            saved: None,
        });
        self.browse_request = Default::default();
        self.structure = Default::default();
        self.page = Page::Table;
        self.database_destination = true;
        self.table_page = TablePage::Content;
        self.refresh_table(cx);
    }

    pub(crate) fn cancel_fresh_edit(&mut self) {
        self.recovery.fresh = None;
    }

    pub(crate) fn finish_fresh_edit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(fresh) = self.recovery.fresh.take() else {
            return;
        };
        if self.close_requested
            || self.page != Page::Table
            || self.current_target().as_ref() != Some(&fresh.target)
            || !self.changes.is_empty()
            || self.has_row_draft()
            || self.modal_open()
        {
            return;
        }
        if self.table_result.truncated
            || self.table_result.rows != fresh.checked.rows
            || self
                .table_result
                .columns
                .iter()
                .map(|c| (&c.name, &c.data_type, c.primary_key))
                .ne(fresh
                    .checked
                    .columns
                    .iter()
                    .map(|c| (&c.name, &c.data_type, c.primary_key)))
        {
            self.fail(
                "The row or schema changed again. Recheck current values before editing.".into(),
            );
            return;
        }
        self.select_grid_cell(0, 0, false, cx);
        self.reveal_grid_cell(0, 0);
        w.focus(&self.grid_focus, cx);
        if fresh.edit && self.grid_writable() {
            self.edit_row(false, w, cx);
        }
    }

    pub(super) fn render_conflict(
        &self,
        review: &Comparison,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.omarchy().clone();
        let batch = self.recovery.detached.iter().find(|b| b.id == review.id);
        let i = review.index;
        let (original, values, verb) = match &review.change {
            RowChange::Update { original, values } => {
                (original.as_slice(), values.as_slice(), "Update")
            }
            RowChange::Delete { original } => (original.as_slice(), &[][..], "Delete"),
            RowChange::Insert { values } => (&[][..], values.as_slice(), "Insert"),
        };
        let mut body = column()
            .gap_2()
            .p_4()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                "{}.{} · {verb} {} of {}",
                review.target.table.schema,
                review.target.table.name,
                i + 1,
                review.total
            )));
        if let Some(error) = &self.error {
            body = body.child(div().text_color(t.warning).child(error.clone()));
        }
        body = body.child(label(if batch.is_some_and(|b| b.phase == RecoveryPhase::RolledBack) {
            "Rollback confirmed. Start a new edit from current values. The previous draft stays detached."
        } else { "Saved evidence only. Check current values before discarding the detached batch." },cx));
        let current = match &review.current {
            Some(Ok(r)) if r.rows.is_empty() => {
                body = body.child(
                    div()
                        .text_color(t.warning)
                        .child("No row visible at this key. It may have moved or been deleted."),
                );
                None
            }
            Some(Ok(r)) => Some(r),
            Some(Err(e)) => {
                body = body.child(div().text_color(t.warning).child(e.clone()));
                None
            }
            None => {
                body = body.child(label("Checking database…", cx));
                None
            }
        };
        let mut fields: Vec<&str> = Vec::new();
        for (name, _) in values.iter().chain(original) {
            if !fields.contains(&name.as_str()) {
                fields.push(name);
            }
        }
        let cell = |v: Option<&Cell>| {
            v.map(crate::result_compare_ui::preview)
                .unwrap_or_else(|| "—".into())
        };
        let line = |name: String, before: String, after: String, now: String, conflict: bool| {
            row()
                .items_start()
                .gap_2()
                .py_2()
                .border_b_1()
                .border_color(t.border)
                .child(div().w(px(130.)).min_w_0().truncate().child(name))
                .child(div().flex_1().min_w_0().child(before))
                .child(div().flex_1().min_w_0().child(after))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(conflict, |d| d.text_color(t.warning))
                        .child(now),
                )
        };
        body = body.child(
            line(
                "Column".into(),
                "Original".into(),
                "Staged".into(),
                "Database now".into(),
                false,
            )
            .font_weight(FontWeight::SEMIBOLD),
        );
        for name in fields {
            let before = original.iter().find(|(k, _)| k == name).map(|(_, v)| v);
            let staged = values.iter().find(|(k, _)| k == name).map(|(_, v)| v);
            let now = current.and_then(|r| {
                r.columns
                    .iter()
                    .zip(&r.rows[0])
                    .find(|(c, _)| c.name == name)
                    .map(|(_, v)| v)
            });
            let key = batch.is_some_and(|b| b.keys.iter().any(|k| k == name));
            body = body.child(line(
                if key {
                    format!("{name} · PK")
                } else {
                    name.into()
                },
                cell(before),
                if verb == "Delete" {
                    "Delete row".into()
                } else {
                    cell(staged.or(before))
                },
                cell(now),
                current.is_some() && now != before,
            ));
        }
        let mut footer = row().flex_wrap().gap_1().child(action(
            "conflict-back",
            "Saved batches",
            false,
            !self.busy,
            cx,
            |s, _, cx| {
                s.recovery.conflict = None;
                cx.notify();
            },
        ));
        for (title, index, enabled) in [
            ("Previous", i.saturating_sub(1), i > 0),
            ("Next", i + 1, i + 1 < review.total),
            ("Recheck", i, true),
        ] {
            let id = review.id.clone();
            footer = footer.child(action(
                format!("conflict-{title}"),
                title,
                false,
                !self.busy && enabled,
                cx,
                move |s, _, cx| s.check_conflict(&id, index, cx),
            ));
        }
        footer = footer.child(div().flex_1()).child(action(
            "conflict-jump",
            "Jump to row",
            false,
            current.is_some(),
            cx,
            |s, _, cx| s.open_checked_row(false, cx),
        ));
        if batch.is_some_and(|b| b.phase == RecoveryPhase::RolledBack) {
            footer = footer.child(
                action(
                    "conflict-fresh",
                    "Edit fresh row…",
                    true,
                    current.is_some()
                        && self.profile.as_ref().is_some_and(|p| !p.read_only)
                        && self.catalog.iter().any(|t| {
                            t.table == review.target.table
                                && matches!(
                                    t.kind.as_str(),
                                    "TABLE" | "BASE TABLE" | "PARTITIONED TABLE"
                                )
                        }),
                    cx,
                    |s, _, cx| s.open_checked_row(true, cx),
                )
                .debug_selector(|| "conflict-fresh".into()),
            );
        }
        self.modal(
            "conflict",
            "Compare database values",
            ui::form_panel("conflict-body", body, footer, w, cx).w(px(960.)),
            cx,
        )
    }
}
