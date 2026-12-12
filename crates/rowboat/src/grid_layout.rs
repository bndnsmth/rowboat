//! Ordinal local ordering is independent of SQL edit proofs, which never move.
use super::*;
#[derive(Default, Clone)]
pub(crate) struct ColumnLayout {
    pub hidden: std::collections::BTreeSet<usize>,
    pub freeze: bool,
}
#[derive(Default)]
pub(crate) struct ResultLayout {
    columns: ColumnLayout,
    // (original column ordinal, descending)
    order: Vec<(usize, bool)>,
    original: Vec<usize>,
}
impl ResultLayout {
    pub(crate) fn retained_bytes(&self) -> usize {
        self.original.capacity() * std::mem::size_of::<usize>()
            + self.order.capacity() * std::mem::size_of::<(usize, bool)>()
    }
}
fn toggle<T: PartialEq>(order: &mut Vec<(T, bool)>, column: T, extend: bool, initial: bool) {
    let found = order.iter().position(|(key, _)| *key == column);
    if extend && let Some(i) = found {
        order[i].1 = !order[i].1;
        return;
    }
    let direction = found.filter(|&i| i == 0).map_or(initial, |i| !order[i].1);
    if !extend {
        order.clear();
    }
    order.push((column, direction));
}

impl Workbench {
    fn local_layout(&self) -> Option<&ResultLayout> {
        let tab = &self.tabs[self.active_tab];
        tab.query_progress.as_ref()?.layouts.get(&tab.result_index)
    }
    pub(crate) fn column_layout(&self) -> ColumnLayout {
        if self.results_read_only() {
            return Default::default();
        }
        if self.page == Page::Table {
            self.grid.columns.clone()
        } else {
            self.local_layout()
                .map(|l| l.columns.clone())
                .unwrap_or_default()
        }
    }
    pub(crate) fn column_layout_mut(&mut self) -> &mut ColumnLayout {
        if self.page == Page::Table {
            return &mut self.grid.columns;
        }
        let tab = &mut self.tabs[self.active_tab];
        &mut tab
            .query_progress
            .get_or_insert_default()
            .layouts
            .entry(tab.result_index)
            .or_default()
            .columns
    }
    pub(crate) fn key_column(&self, i: usize) -> bool {
        self.current_result()
            .and_then(|r| r.columns.get(i))
            .is_some_and(|c| {
                c.primary_key
                    || (self.page == Page::Table
                        && self
                            .structure
                            .columns
                            .iter()
                            .any(|k| k.primary_key && k.name == c.name))
                    || (self.page == Page::Query
                        && self
                            .query_plan()
                            .is_some_and(|p| p.columns().get(i).is_some_and(|col| col.primary_key)))
            })
    }
    /// Physical coordinates stay in source order for cell editing and row
    /// identity. Only the view projects keys to the leading edge.
    pub(crate) fn column_order(&self) -> (Vec<usize>, usize) {
        let layout = self.column_layout();
        let count = self.current_result().map_or(0, |r| r.columns.len());
        let mut visible: Vec<_> = (0..count).filter(|i| !layout.hidden.contains(i)).collect();
        if visible.is_empty() {
            visible.extend(0..count);
        }
        if !layout.freeze {
            return (visible, 0);
        }
        let (mut frozen, rest): (Vec<_>, Vec<_>) =
            visible.into_iter().partition(|&i| self.key_column(i));
        let size = frozen
            .iter()
            .filter_map(|&i| self.widths.get(i))
            .sum::<f32>();
        let viewport = f32::from(self.grid_x_scroll.bounds().size.width);
        let n = if viewport > 0. && size + 120. > viewport {
            0
        } else {
            frozen.len()
        };
        frozen.extend(rest);
        (frozen, n)
    }
    pub(crate) fn query_sort(&self) -> Option<(usize, bool)> {
        self.local_layout()?.order.first().copied()
    }
    pub fn sort_grid_column(&mut self, column: usize, cx: &mut Context<Self>) {
        self.change_order(Some(column), false, cx);
    }
    pub(crate) fn change_order(
        &mut self,
        column: Option<usize>,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        if self.results_read_only() || self.busy || self.close_requested || self.has_row_draft() {
            return;
        }
        if self.page == Page::Table {
            if !self.can_leave() {
                cx.notify();
                return;
            }
            let mut order: Vec<_> = self
                .browse_request
                .sort
                .iter()
                .chain(&self.browse_request.then_by)
                .cloned()
                .collect();
            if let Some(i) = column {
                let Some(c) = self.table_result.columns.get(i) else {
                    return;
                };
                toggle(&mut order, c.name.clone(), extend, true);
            } else {
                order.clear();
            }
            let mut order = order.into_iter();
            self.browse_request.sort = order.next();
            self.browse_request.then_by = order.collect();
            self.browse_request.offset = 0;
            self.refresh_table(cx);
            return;
        }
        if self.page != Page::Query {
            return;
        }
        let rows = self.current_result().map_or(0, |r| r.rows.len());
        if column.is_some()
            && self.query_sort().is_none()
            && rows.saturating_mul(std::mem::size_of::<usize>())
                > self.available_results_bytes(None).unwrap_or(0)
        {
            self.fail(
                "Not enough result memory for the sort index. Close a result or pin first.".into(),
            );
            cx.notify();
            return;
        }
        let tab = &mut self.tabs[self.active_tab];
        let Some(result) = tab.results.get_mut(tab.result_index) else {
            return;
        };
        let layout = tab
            .query_progress
            .get_or_insert_default()
            .layouts
            .entry(tab.result_index)
            .or_default();
        if let Some(i) = column {
            if i >= result.columns.len() {
                return;
            }
            toggle(&mut layout.order, i, extend, false);
        } else {
            layout.order.clear();
        }
        if layout.original.len() != result.rows.len() {
            layout.original = (0..result.rows.len()).collect();
        }
        let mut rows: Vec<_> = layout
            .original
            .drain(..)
            .zip(result.rows.drain(..))
            .collect();
        rows.sort_unstable_by(|(a, left), (b, right)| {
            for &(i, desc) in &layout.order {
                let cmp = rowboat_core::sorting::compare_cells(
                    &result.columns[i].data_type,
                    left.get(i).unwrap_or(&Cell::Null),
                    right.get(i).unwrap_or(&Cell::Null),
                );
                if !cmp.is_eq() {
                    return if desc { cmp.reverse() } else { cmp };
                }
            }
            a.cmp(b)
        });
        for (id, row) in rows {
            layout.original.push(id);
            result.rows.push(row);
        }
        if layout.order.is_empty() {
            layout.original = Vec::new();
        }
        self.status = if column.is_some() {
            "Sorted loaded rows locally · Shift-click to add, Ctrl-click to clear"
        } else {
            "Restored original result order"
        }
        .into();
        self.selected = None;
        cx.notify();
    }
    pub fn grid_sort_arrow(&self, column: usize, name: &str) -> String {
        let mut n = 0;
        let mut rank = None;
        if self.page == Page::Table {
            for (key, ascending) in self
                .browse_request
                .sort
                .iter()
                .chain(&self.browse_request.then_by)
            {
                n += 1;
                if key == name {
                    rank = Some((n, !ascending));
                }
            }
        } else if let Some(layout) = self.local_layout() {
            for &(key, desc) in &layout.order {
                n += 1;
                if key == column {
                    rank = Some((n, desc));
                }
            }
        }
        rank.map_or_else(String::new, |(pos, desc)| {
            let arrow = if desc { " ↓" } else { " ↑" };
            if n > 1 {
                format!("{arrow}{pos}")
            } else {
                arrow.into()
            }
        })
    }
}
