//! Typed FK navigation bound to the source row, table and connection generation.
use crate::{
    app::{Event, Page, TablePage, Workbench},
    filters_ui::BoundFilter,
    forms::RowTarget,
    view::{action, column, label},
};
use gpui_kit::{prelude::*, *};
use gpui_omarchy::ActiveTheme;
use rowboat_core::{
    BrowseRequest, Cell, ForeignKeyRelationship, QueryResult, RelationshipDirection,
    RelationshipTarget, Structure,
};

pub struct Navigation {
    request: uuid::Uuid,
    target: RowTarget,
    row: Vec<(String, Cell)>,
    pending: bool,
    relationships: Vec<ForeignKeyRelationship>,
    error: Option<String>,
}
#[path = "table_tabs.rs"]
mod table_tabs;
pub(crate) use table_tabs::{MAX_TABS, TableTabs};
pub struct Loaded {
    request: uuid::Uuid,
    target: RowTarget,
    result: Result<Vec<ForeignKeyRelationship>, String>,
}
fn row_still_current(
    target: &RowTarget,
    current: Option<RowTarget>,
    row: &[(String, Cell)],
    result: &QueryResult,
) -> bool {
    current.as_ref() == Some(target)
        && result.columns.len() == row.len()
        && result.rows.iter().any(|values| {
            values.len() == result.columns.len()
                && result.columns.iter().zip(values).all(|(column, value)| {
                    row.iter()
                        .any(|(name, original)| name == &column.name && value == original)
                })
        })
}
impl Workbench {
    pub fn show_relationships(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Table || !self.can_leave() {
            cx.notify();
            return;
        }
        let (Some(target), Some((row, _)), Some(database)) = (
            self.current_target(),
            self.selected_cell(),
            self.database.clone(),
        ) else {
            return;
        };
        let Some(values) = self.table_result.rows.get(row) else {
            return;
        };
        let row = self
            .table_result
            .columns
            .iter()
            .zip(values)
            .map(|(c, v)| (c.name.clone(), v.clone()))
            .collect();
        let request = uuid::Uuid::new_v4();
        self.relationships = Some(Navigation {
            request,
            target: target.clone(),
            row,
            pending: true,
            relationships: vec![],
            error: None,
        });
        self.busy = true;
        self.status = "Loading typed foreign-key relationships…".into();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = database
                .relationships(&target.table)
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Relationships(Box::new(Loaded {
                request,
                target,
                result,
            })));
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }
    pub fn receive_relationships(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        if let Some(dialog) = &mut self.relationships
            && dialog.request == loaded.request
            && dialog.target == loaded.target
        {
            dialog.pending = false;
            self.busy = false;
            match loaded.result {
                Ok(relationships) => {
                    dialog.relationships = relationships;
                    self.status = "Relationships loaded · choose an exact key mapping".into();
                }
                Err(error) => dialog.error = Some(error),
            }
        }
        cx.notify();
    }
    pub(crate) fn navigate_relationship(
        &mut self,
        index: usize,
        direction: RelationshipDirection,
        cx: &mut Context<Self>,
    ) {
        let result = (|| {
            anyhow::ensure!(
                !self.busy
                    && !self.close_requested
                    && self.changes.is_empty()
                    && !self.has_row_draft(),
                "Finish pending edits and operations before navigating relationships"
            );
            let dialog = self
                .relationships
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("No relationship navigation"))?;
            anyhow::ensure!(
                row_still_current(
                    &dialog.target,
                    self.current_target(),
                    &dialog.row,
                    &self.table_result
                ),
                "The selected source row or connection session changed; choose it again"
            );
            let relationship = dialog
                .relationships
                .get(index)
                .ok_or_else(|| anyhow::anyhow!("Relationship no longer exists"))?;
            let expected = match direction {
                RelationshipDirection::Referenced => &relationship.source,
                RelationshipDirection::Referencing => &relationship.referenced,
            };
            anyhow::ensure!(
                expected == &dialog.target.table,
                "Relationship direction does not match the source table"
            );
            rowboat_core::relationship_filter(relationship, direction, &dialog.row)
        })();
        match result {
            Ok(Some(RelationshipTarget { table, filter })) => {
                self.remember_relationship();
                let target = RowTarget {
                    table: table.clone(),
                    ..self.current_target().unwrap()
                };
                self.filters.active = Some(BoundFilter {
                    target,
                    expression: filter,
                    saved: None,
                });
                self.filters.editor = None;
                self.relationships = None;
                self.table = Some(table);
                self.structure = Structure::default();
                self.table_result = QueryResult::default();
                self.selected = None;
                self.browse_request = BrowseRequest {
                    limit: self.state.preferences.page_size,
                    ..Default::default()
                };
                self.page = Page::Table;
                self.table_page = TablePage::Content;
                self.refresh_table(cx);
            }
            Ok(None) => {
                if let Some(dialog) = &mut self.relationships {
                    dialog.error=Some("At least one key component is SQL NULL; this row has no relationship target.".into());
                }
            }
            Err(e) => {
                if let Some(dialog) = &mut self.relationships {
                    dialog.error = Some(format!("{e:#}"));
                }
            }
        }
        cx.notify();
    }
    pub fn dismiss_relationships(&mut self) -> bool {
        if self.relationships.as_ref().is_some_and(|d| !d.pending) {
            self.relationships = None;
            true
        } else {
            false
        }
    }
    pub fn render_relationships(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let dialog = self.relationships.as_ref().unwrap();
        let theme = cx.omarchy().clone();
        let mut body=column().w(px(820.)).max_h(px(650.)).p_5().gap_3()
            .child(label("Follow a complete foreign key from the original row. Keys containing NULL cannot be followed.",cx));
        if dialog.pending {
            body = body.child("Loading relationships…");
        } else if dialog.relationships.is_empty() && dialog.error.is_none() {
            body = body.child("No incoming or outgoing foreign keys were reported for this table.");
        }
        if let Some(error) = &dialog.error {
            body = body.child(div().text_color(theme.danger).child(error.clone()));
        }
        let mut items = column().gap_2();
        for (index, relationship) in dialog.relationships.iter().enumerate() {
            let columns = relationship
                .columns
                .iter()
                .map(|c| format!("{} → {}", c.source, c.referenced))
                .collect::<Vec<_>>()
                .join(" · ");
            let mut item = crate::view::row()
                .flex_wrap()
                .flex_shrink_0()
                .p_3()
                .rounded(px(7.))
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(
                    column()
                        .gap_1()
                        .flex_1()
                        .min_w(px(160.))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(relationship.name.clone()),
                        )
                        .child(label(columns, cx).font_family(theme.mono_font.clone())),
                );
            if relationship.source == dialog.target.table {
                item = item.child(action(
                    ("fk-parent", index),
                    format!(
                        "Open parent · {}.{} →",
                        relationship.referenced.schema, relationship.referenced.name
                    ),
                    false,
                    true,
                    cx,
                    move |s, w, cx| {
                        s.navigate_relationship(index, RelationshipDirection::Referenced, cx);
                        if s.relationships.is_none() {
                            w.focus(&s.grid_focus, cx);
                        }
                    },
                ));
            }
            if relationship.referenced == dialog.target.table {
                item = item.child(action(
                    ("fk-children", index),
                    format!(
                        "Open children · {}.{} →",
                        relationship.source.schema, relationship.source.name
                    ),
                    false,
                    true,
                    cx,
                    move |s, w, cx| {
                        s.navigate_relationship(index, RelationshipDirection::Referencing, cx);
                        if s.relationships.is_none() {
                            w.focus(&s.grid_focus, cx);
                        }
                    },
                ));
            }
            items = items.child(item);
        }
        body = body.child(crate::ui::scroll_panel(
            "relationship-list",
            items,
            window,
            cx,
        ));
        self.modal(
            "related-rows",
            format!(
                "Related rows · {}.{}",
                dialog.target.table.schema, dialog.target.table.name
            ),
            body,
            cx,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::row_still_current;
    use crate::forms::RowTarget;
    use rowboat_core::{Cell, Column, QueryResult, TableRef};
    #[test]
    fn relationship_snapshot_rejects_reconnect_other_table_and_changed_original_row() {
        let target = RowTarget {
            connection_id: "pg".into(),
            session_generation: 1,
            table: TableRef {
                schema: "public".into(),
                name: "child".into(),
            },
        };
        let result = QueryResult {
            columns: vec![Column {
                name: "tenant,id".into(),
                data_type: "text".into(),
                nullable: false,
                primary_key: true,
                default_value: None,
            }],
            rows: vec![vec![Cell::Text("original".into())]],
            ..Default::default()
        };
        let row = vec![("tenant,id".into(), Cell::Text("original".into()))];
        assert!(row_still_current(
            &target,
            Some(target.clone()),
            &row,
            &result
        ));
        let mut changed = target.clone();
        changed.session_generation += 1;
        assert!(!row_still_current(&target, Some(changed), &row, &result));
        let mut changed = target.clone();
        changed.table.name = "parent".into();
        assert!(!row_still_current(&target, Some(changed), &row, &result));
        let mut changed = result.clone();
        changed.rows[0][0] = Cell::Text("changed".into());
        assert!(!row_still_current(
            &target,
            Some(target.clone()),
            &row,
            &changed
        ));
    }
}
