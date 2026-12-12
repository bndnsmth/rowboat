//! A parked document keeps a browse recipe and view, never a page of live rows.
//! Returning re-browses on the current session (SQLite has one native edit proof).
use super::*;
use crate::session::{FilterRef, Inspector, TableView};
use crate::{grid_ui::GridState, staging::GridSelection};
use rowboat_core::TableRef;

pub(crate) const MAX_TABS: usize = 24;
const MAX_HOPS: usize = 24;
const HISTORY_BYTES: usize = 2 * 1024 * 1024;
const MAX_ANCHOR_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub(crate) struct TableTabs {
    parked: Vec<Document>,
    // A saved document has no live RowTarget until the current connection
    // and its catalog have been checked. In particular self.table stays None.
    pub(crate) pending: Option<TableView>,
    pub(crate) problem: Option<(String, bool)>,
    pub(crate) index: usize,
    pub(crate) preview: Option<usize>,
    pub(crate) history: History,
    suspended: Option<GridView>,
    restore: Option<Location>,
}
#[derive(Default)]
pub(crate) struct History {
    pub(crate) back: Vec<Location>,
    pub(crate) forward: Vec<Location>,
}
enum Document {
    Live(Box<Location>, History),
    Saved(TableView),
}
impl Document {
    fn table(&self) -> &TableRef {
        match self {
            Self::Live(here, _) => &here.target.table,
            Self::Saved(saved) => &saved.table,
        }
    }
}
pub(crate) struct Location {
    target: RowTarget,
    request: BrowseRequest,
    expression: Option<rowboat_core::FilterExpr>,
    saved_filter: Option<String>,
    page: TablePage,
    view: GridView,
    names: Vec<(String, bool)>,
    shape: String,
    bytes: usize,
    anchor: Option<(Vec<Cell>, usize)>,
}
impl History {
    fn push(&mut self, here: Location, forward: bool) {
        let (stack, other) = if forward {
            (&mut self.forward, &mut self.back)
        } else {
            (&mut self.back, &mut self.forward)
        };
        stack.push(here);
        let mut bytes = stack
            .iter()
            .chain(other.iter())
            .map(|l| l.bytes)
            .sum::<usize>();
        while stack.len() + other.len() > MAX_HOPS || bytes > HISTORY_BYTES {
            let drop_from = if stack.len() > 1 || other.is_empty() {
                &mut *stack
            } else {
                &mut *other
            };
            bytes -= drop_from.remove(0).bytes;
        }
    }
}
struct GridView {
    widths: Vec<f32>,
    grid: GridState,
    selection: Option<GridSelection>,
    x: ScrollHandle,
    y: UniformListScrollHandle,
}
impl GridView {
    fn take(s: &mut Workbench) -> Self {
        s.resizing = None;
        s.grid.context = None;
        s.grid.inspector = None;
        Self {
            widths: std::mem::take(&mut s.widths),
            selection: s.selected.take(),
            grid: std::mem::take(&mut s.grid),
            x: std::mem::replace(&mut s.grid_x_scroll, ScrollHandle::new()),
            y: std::mem::replace(&mut s.grid_scroll, UniformListScrollHandle::new()),
        }
    }
    fn install(self, s: &mut Workbench) {
        s.widths = self.widths;
        s.grid = self.grid;
        s.selected = self.selection;
        s.grid_x_scroll = self.x;
        s.grid_scroll = self.y;
        s.resizing = None;
    }
}
impl Workbench {
    fn describe_table_view(&self, location: Option<&Location>) -> Option<TableView> {
        let table = location.map(|l| &l.target.table).or(self.table.as_ref())?;
        let suspended = self.table_tabs.suspended.as_ref();
        let view = location.map(|l| &l.view).or(suspended);
        let grid = view.map_or(&self.grid, |v| &v.grid);
        let widths = view.map_or(&self.widths, |v| &v.widths);
        let column_count = location.map_or(self.structure.columns.len(), |l| l.names.len());
        let shape = location.map_or_else(
            || rowboat_services::workspace_columns(&self.structure.columns),
            |l| l.shape.clone(),
        );
        let request = location.map_or(&self.browse_request, |l| &l.request);
        let (expression, saved) = if let Some(l) = location {
            (l.expression.as_ref(), l.saved_filter.as_ref())
        } else if let Some(f) = &self.filters.active {
            (Some(&f.expression), f.saved.as_ref())
        } else {
            (None, None)
        };
        let filter = if !request.filters.is_empty() {
            FilterRef::Omitted
        } else if let Some(expr) = expression {
            saved
                .filter(|id| {
                    self.saved_table_filter(id, table)
                        .is_some_and(|f| &f.expression == expr)
                })
                .cloned()
                .map_or(FilterRef::Omitted, FilterRef::Saved)
        } else {
            FilterRef::None
        };
        let mut widths: Vec<_> = if column_count == widths.len() {
            widths
                .iter()
                .map(|v| v.round().clamp(64., 800.) as u16)
                .collect()
        } else {
            Vec::new()
        };
        if let (Some(auto), Some(last)) = (grid.auto_last_width, widths.last_mut()) {
            *last = auto.round().clamp(64., 800.) as u16;
        }
        Some(TableView {
            target: self.view_target()?,
            table: table.clone(),
            kind: self
                .catalog
                .iter()
                .find(|i| &i.table == table)
                .map(|i| i.kind.clone()),
            structure: location.map_or(self.table_page, |l| l.page) == TablePage::Structure,
            widths,
            auto_last: grid.auto_last_width.is_some(),
            hidden: grid
                .columns
                .hidden
                .iter()
                .copied()
                .filter(|&i| i < column_count)
                .collect(),
            freeze: grid.columns.freeze,
            column_count,
            shape,
            order: request
                .sort
                .iter()
                .chain(&request.then_by)
                .cloned()
                .collect(),
            filter,
            inspector: Inspector::capture(grid),
        })
    }
    pub(crate) fn active_table_view(&self) -> Option<TableView> {
        self.table_tabs
            .pending
            .clone()
            .or_else(|| self.describe_table_view(self.table_tabs.restore.as_ref()))
    }
    pub(crate) fn saved_tables(&self) -> Vec<TableView> {
        let Some(current) = self.active_table_view() else {
            return vec![];
        };
        let Some(mut docs) = self
            .table_tabs
            .parked
            .iter()
            .map(|d| match d {
                Document::Saved(view) => Some(view.clone()),
                Document::Live(l, _) => self.describe_table_view(Some(l)),
            })
            .collect::<Option<Vec<_>>>()
        else {
            return vec![];
        };
        docs.insert(self.table_tabs.index, current);
        docs
    }
    pub(crate) fn install_saved_tables(
        &mut self,
        mut tables: Vec<TableView>,
        index: usize,
        preview: Option<usize>,
    ) {
        self.table_tabs = Default::default();
        if index >= tables.len() {
            return;
        }
        let active = tables.remove(index);
        self.table_page = active.page();
        self.table_tabs = TableTabs {
            index,
            preview,
            parked: tables.into_iter().map(Document::Saved).collect(),
            pending: Some(active),
            ..Default::default()
        };
    }
    fn clear_table_source(&mut self) {
        self.table = None;
        self.structure = Default::default();
        self.table_result = Default::default();
        self.results.table_origin = None;
        self.filters = Default::default();
        self.browse_request = Default::default();
    }
    fn clear_table_data(&mut self) {
        self.clear_table_source();
        self.selected = None;
        self.grid = Default::default();
        self.widths.clear();
        self.grid_scroll = UniformListScrollHandle::new();
        self.grid_x_scroll = ScrollHandle::new();
    }
    pub(crate) fn detach_table_documents(&mut self) {
        if self.table_document().is_none() {
            return;
        }
        let tables = self.saved_tables();
        self.install_saved_tables(tables, self.table_tabs.index, self.table_tabs.preview);
        if self.page == Page::Query {
            // The query editor owns the visible grid and inspector.
            self.clear_table_source();
        } else {
            self.clear_table_data();
        }
        if self.page == Page::Table && self.table_tabs.pending.is_none() {
            self.page = Page::Query;
        }
    }
    pub(crate) fn reopen_saved_table(
        &mut self,
        view: TableView,
        index: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(existing) = self.table_documents().iter().position(|t| t == &view.table) {
            if self.table_tabs.index != existing {
                self.switch_table_tab(existing, cx);
            } else {
                self.resume_table_grid(cx);
                self.page = Page::Table;
                self.resume_saved_table(cx);
            }
            self.keep_table();
            return true;
        }
        if !self.park_table(false) {
            return false;
        }
        let tabs = &mut self.table_tabs;
        let index = index.min(tabs.parked.len());
        tabs.preview = tabs.preview.map(|i| if i >= index { i + 1 } else { i });
        tabs.parked.insert(index, Document::Saved(view));
        self.activate_parked(index, cx);
        true
    }
    pub(crate) fn install_checked_view(
        &mut self,
        view: TableView,
        expression: Option<rowboat_core::FilterExpr>,
        structure: Structure,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.table_tabs.pending = None;
        self.table_tabs.problem = None;
        self.clear_table_data();
        self.page = Page::Table;
        self.database_destination = true;
        self.table_page = view.page();
        self.table = Some(view.table);
        self.structure = structure;
        self.widths = view.widths.into_iter().map(f32::from).collect();
        if view.auto_last {
            self.grid.auto_last_width = self.widths.last().copied();
        }
        self.grid.columns.freeze = view.freeze;
        self.grid.columns.hidden = view.hidden.into_iter().collect();
        let mut order = view.order.into_iter();
        self.browse_request = BrowseRequest {
            limit: self.state.preferences.page_size,
            sort: order.next(),
            then_by: order.collect(),
            ..Default::default()
        };
        if let (Some(target), Some(expression), FilterRef::Saved(id)) =
            (self.current_target(), expression, view.filter)
        {
            self.filters.active = Some(BoundFilter {
                target,
                expression,
                saved: Some(id),
            });
        }
        if let Some(inspector) = view.inspector {
            self.restore_inspector(inspector, w, cx);
        }
        if let Some(index) = self.explorer_items(cx).iter().position(|item| {
            matches!(item, crate::namespace_ui::ExplorerItem::Relation(info) if Some(&info.table) == self.table.as_ref())
        }) {
            self.select_explorer_page(index / crate::namespace_ui::EXPLORER_PAGE_SIZE);
            self.explorer_cursor = index;
            self.explorer_reveal = true;
        }
        if self.table_page == TablePage::Structure {
            self.set_document_status("Restored structure · data loads when opened".into());
        } else {
            self.browse_table(Some(self.structure.clone()), cx);
        }
        cx.notify();
    }
    pub(crate) fn table_document(&self) -> Option<&TableRef> {
        self.table
            .as_ref()
            .or_else(|| self.table_tabs.pending.as_ref().map(|p| &p.table))
    }
    pub(crate) fn table_documents(&self) -> Vec<TableRef> {
        let Some(current) = self.table_document() else {
            return vec![];
        };
        let mut entries: Vec<_> = self
            .table_tabs
            .parked
            .iter()
            .map(|d| d.table().clone())
            .collect();
        entries.insert(self.table_tabs.index, current.clone());
        entries
    }
    pub(crate) fn table_tab_related(&self, index: usize) -> bool {
        let tabs = &self.table_tabs;
        if index == tabs.index {
            return !tabs.history.back.is_empty();
        }
        tabs.parked
            .get(if index > tabs.index { index - 1 } else { index })
            .is_some_and(
                |doc| matches!(doc, Document::Live(_, history) if !history.back.is_empty()),
            )
    }
    pub(crate) fn suspend_table_grid(&mut self) {
        if self.page == Page::Table
            && self.table.is_some()
            && self.table_tabs.suspended.is_none()
            && !self.has_row_draft()
        {
            self.table_tabs.suspended = Some(GridView::take(self));
        }
    }
    pub(crate) fn resume_table_grid(&mut self, cx: &App) {
        if let Some(view) = self.table_tabs.suspended.take() {
            view.install(self);
        }
        if !self.busy && self.table.is_some() && self.table_tabs.restore.is_some() {
            self.page = Page::Table;
            self.restore_table_view(cx);
        }
    }
    fn table_column_identity(&self) -> Vec<(String, bool)> {
        if self.table_result.columns.is_empty() {
            return self
                .structure
                .columns
                .iter()
                .map(|c| (c.name.clone(), c.primary_key))
                .collect();
        }
        let keys: std::collections::HashSet<_> = self
            .structure
            .columns
            .iter()
            .filter(|c| c.primary_key)
            .map(|c| c.name.as_str())
            .collect();
        self.table_result
            .columns
            .iter()
            .map(|c| (c.name.clone(), keys.contains(c.name.as_str())))
            .collect()
    }
    fn take_location(&mut self) -> Option<Location> {
        let target = self.current_target()?;
        // A browse can complete after the user has switched to SQL.
        if let Some(location) = self.table_tabs.restore.take() {
            self.table_tabs.suspended = None;
            return Some(location);
        }
        let names = self.table_column_identity();
        let expression = self.filter_expression();
        let mut retained = self
            .browse_request
            .filter_bytes(expression.as_ref())
            .unwrap_or(HISTORY_BYTES)
            + names
                .iter()
                .map(|(name, _)| {
                    name.len() + std::mem::size_of::<(String, bool)>() + std::mem::size_of::<f32>()
                })
                .sum::<usize>()
            + self
                .browse_request
                .sort
                .iter()
                .chain(&self.browse_request.then_by)
                .map(|(name, _)| name.len() + std::mem::size_of::<(String, bool)>())
                .sum::<usize>()
            + target.table.name.len()
            + target.table.schema.len();
        let mut view = self
            .table_tabs
            .suspended
            .take()
            .unwrap_or_else(|| GridView::take(self));
        let anchor = view.selection.take().and_then(|sel| {
            let (row, column) =
                sel.for_origin(&crate::staging::GridOrigin::Table(target.clone()))?;
            let values = self.table_result.rows.get(row)?;
            let bytes = values
                .iter()
                .map(|v| match v {
                    Cell::Text(v) => v.len(),
                    Cell::Binary(v) => v.len(),
                    Cell::Null => 0,
                })
                .sum::<usize>();
            let bytes = bytes.saturating_add(std::mem::size_of_val(values.as_slice()));
            if bytes > MAX_ANCHOR_BYTES
                || !names.iter().any(|(_, pk)| *pk)
                || sel.focus.column >= names.len()
            {
                return None;
            }
            retained += bytes;
            Some((values.clone(), column))
        });
        Some(Location {
            shape: rowboat_services::workspace_columns(&self.structure.columns),
            saved_filter: self.filters.active.as_ref().and_then(|f| f.saved.clone()),
            target,
            view,
            anchor,
            request: self.browse_request.clone(),
            expression,
            page: self.table_page,
            names,
            bytes: retained,
        })
    }
    fn restore_location(&mut self, location: Location, cx: &mut Context<Self>) {
        self.table = Some(location.target.table.clone());
        self.browse_request = location.request.clone();
        self.filters = Default::default();
        self.filters.active = location.expression.clone().map(|expression| BoundFilter {
            saved: location.saved_filter.clone(),
            target: location.target.clone(),
            expression,
        });
        self.structure = Default::default();
        self.table_page = location.page;
        self.page = Page::Table;
        self.database_destination = true;
        self.results.view = crate::result_snapshots::ResultsView::Live;
        self.query_tab_reveal = None;
        self.query_edit.review = false;
        self.quick_open = false;
        self.grid = Default::default();
        self.widths.clear();
        self.table_tabs.restore = Some(location);
        self.refresh_table(cx);
    }
    pub(crate) fn restore_table_view(&mut self, cx: &App) {
        if self.page != Page::Table {
            return;
        }
        let Some(mut location) = self.table_tabs.restore.take() else {
            return;
        };
        if self.current_target() != Some(location.target) {
            return;
        }
        if self.table_column_identity() != location.names
            || rowboat_services::workspace_columns(&self.structure.columns) != location.shape
        {
            self.status.push_str(" · columns changed; view reset");
            return;
        }
        location.view.selection = None;
        location.view.install(self);
        if let Some((values, column)) = location.anchor {
            let mut matches = self
                .table_result
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| **row == values);
            if let Some((index, _)) = matches.next()
                && matches.next().is_none()
                && column < self.table_result.columns.len()
                && self.structure.columns.iter().any(|c| c.primary_key)
                && self
                    .structure
                    .columns
                    .iter()
                    .filter(|c| c.primary_key)
                    .all(|key| {
                        self.table_result
                            .columns
                            .iter()
                            .position(|c| c.name == key.name)
                            .and_then(|i| values.get(i))
                            .is_some_and(|v| *v != Cell::Null)
                    })
            {
                self.select_grid_cell(index, column, false, cx);
            } else {
                self.status
                    .push_str(" · original row changed, missing or unverified; selection cleared");
            }
        }
    }
    pub(crate) fn tab_browse_failed(&mut self) {
        self.table_tabs.restore = None;
    }
    pub(crate) fn keep_table(&mut self) {
        if self.table_tabs.preview == Some(self.table_tabs.index) {
            self.table_tabs.preview = None;
        }
    }
    /// Called after can_leave. A preview may replace only the explicit
    /// preview slot; opening an already kept table never demotes it.
    pub(crate) fn park_table(&mut self, preview: bool) -> bool {
        if self.table_document().is_none() {
            self.table_tabs.preview = preview.then_some(0);
            return true;
        }
        let replace = self.table_tabs.preview.filter(|_| preview);
        if replace == Some(self.table_tabs.index) {
            self.table_tabs.pending = None;
            self.table_tabs.problem = None;
            self.table_tabs.suspended = None;
            self.table_tabs.restore = None;
            self.table_tabs.history = Default::default();
            return true;
        }
        if replace.is_none() && self.table_tabs.parked.len() + 1 >= MAX_TABS {
            self.fail(format!(
                "Close a table tab before opening another ({MAX_TABS} open)."
            ));
            return false;
        }
        let Some(document) = self.take_document() else {
            return false;
        };
        let tabs = &mut self.table_tabs;
        tabs.parked.insert(tabs.index, document);
        if let Some(index) = replace {
            tabs.parked.remove(index);
            tabs.index = index;
        } else {
            tabs.index = tabs.parked.len();
            if preview {
                tabs.preview = Some(tabs.index);
            }
        }
        true
    }
    fn take_document(&mut self) -> Option<Document> {
        self.table_tabs.problem = None;
        if let Some(saved) = self.table_tabs.pending.take() {
            return Some(Document::Saved(saved));
        }
        Some(Document::Live(
            Box::new(self.take_location()?),
            std::mem::take(&mut self.table_tabs.history),
        ))
    }
    pub(crate) fn switch_table_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let active = self.table_tabs.index;
        if index == active || index > self.table_tabs.parked.len() || !self.can_leave() {
            return;
        }
        let Some(document) = self.take_document() else {
            return;
        };
        let tabs = &mut self.table_tabs;
        tabs.parked.insert(active, document);
        self.activate_parked(index, cx);
    }
    fn activate_parked(&mut self, index: usize, cx: &mut Context<Self>) {
        let tabs = &mut self.table_tabs;
        let document = tabs.parked.remove(index);
        tabs.index = index;
        tabs.pending = None;
        tabs.problem = None;
        tabs.restore = None;
        tabs.suspended = None;
        match document {
            Document::Live(here, history) => {
                tabs.history = history;
                self.restore_location(*here, cx);
            }
            Document::Saved(saved) => {
                self.clear_table_data();
                self.table_tabs.history = Default::default();
                self.table_page = saved.page();
                self.table_tabs.pending = Some(saved);
                self.page = Page::Table;
                self.database_destination = true;
                self.query_tab_reveal = None;
                self.results.view = crate::result_snapshots::ResultsView::Live;
                self.query_edit.review = false;
                self.quick_open = false;
                self.resume_saved_table(cx);
            }
        }
    }
    pub(crate) fn close_active_table(&mut self, cx: &mut Context<Self>) -> bool {
        if self.table_tabs.parked.is_empty() {
            self.table_tabs = Default::default();
            return false;
        }
        let closing = self.table_tabs.index;
        self.table_tabs.preview = self
            .table_tabs
            .preview
            .filter(|&i| i != closing)
            .map(|i| if i > closing { i - 1 } else { i });
        let next = closing.min(self.table_tabs.parked.len() - 1);
        self.activate_parked(next, cx);
        true
    }
    pub(crate) fn remember_relationship(&mut self) {
        self.keep_table();
        if let Some(location) = self.take_location() {
            let history = &mut self.table_tabs.history;
            history.forward.clear();
            history.push(location, false);
        }
    }
    pub(crate) fn navigate_table_history(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.page != Page::Table || !self.can_leave() {
            cx.notify();
            return;
        }
        let history = &mut self.table_tabs.history;
        let Some(next) = (if forward {
            history.forward.pop()
        } else {
            history.back.pop()
        }) else {
            return;
        };
        if next.target.session_generation != self.session_generation
            || self.profile.as_ref().map(|p| &p.id) != Some(&next.target.connection_id)
        {
            self.table_tabs.history = Default::default();
            self.fail("Navigation belongs to an earlier session.".into());
            cx.notify();
            return;
        }
        let Some(current) = self.take_location() else {
            return;
        };
        self.table_tabs.history.push(current, !forward);
        self.restore_location(next, cx);
    }
}
