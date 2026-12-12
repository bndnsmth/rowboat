//! Display-order selection and review-only grid mutations, owned by one workspace.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::{Page, Workbench},
    forms::{self, RowTarget},
    staging::GridSelection,
    view::{action, column, label, row},
};
use gpui_kit::{base::input::TextareaState, prelude::*, *};
use rowboat_core::{
    Cell, QueryResult, RowChange,
    grid::{self, ClipboardDialect, GridLimits, GridPosition, GridRange},
};

#[path = "grid_clipboard.rs"]
mod clipboard;
#[path = "grid_layout.rs"]
pub(crate) mod layout;
#[path = "record_inspector.rs"]
pub mod record_inspector;

#[derive(Default)]
pub struct GridState {
    pub(crate) columns: layout::ColumnLayout,
    pub context: Option<Point<Pixels>>,
    pub auto_last_width: Option<f32>,
    pub row_selection: bool,
    pub lossless: bool,
    pub draft: Option<CellDraft>,
    pub(crate) paste: Option<clipboard::PastePreview>,
    pub(crate) dragging: Option<Point<Pixels>>,
    pub inspector: Option<CellInspector>,
    pub record: Option<record_inspector::RecordInspector>,
}
pub struct CellDraft {
    pub target: RowTarget,
    pub range: GridRange,
    pub snapshot: QueryResult,
    pub value: Entity<TextareaState>,
    pub kind: ValueKind,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueKind {
    Text,
    Binary,
    Null,
}
impl ValueKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Binary => "Binary hex",
            Self::Null => "SQL NULL",
        }
    }
    pub(crate) fn menu(
        self,
        id: impl Into<ElementId>,
        nullable: bool,
        cx: &mut Context<Workbench>,
        change: impl Fn(&mut Workbench, Self, &mut Context<Workbench>) + 'static,
    ) -> impl IntoElement {
        let id = id.into();
        let kinds = [Self::Text, Self::Binary, Self::Null];
        let owner = cx.weak_entity();
        ui::menu(
            id.clone(),
            ui::menu_button((id, "type"), "Value type", self.label(), cx),
            kinds
                .iter()
                .take(if nullable { 3 } else { 2 })
                .map(|kind| ui::MenuItem::new(kind.label()).checked(*kind == self))
                .collect(),
            move |i, _, cx| {
                let _ = owner.update(cx, |s, cx| change(s, kinds[i], cx));
            },
        )
    }
    pub(crate) fn parse(self, value: &str) -> Result<Cell, String> {
        match self {
            Self::Text => Ok(Cell::Text(value.into())),
            Self::Binary => forms::parse_binary(value).map_err(|e| e.to_string()),
            Self::Null => Ok(Cell::Null),
        }
    }
}
pub struct CellInspector {
    title: String,
    text: Entity<TextareaState>,
    raw: Cell,
    preview: String,
    formatted: Option<String>,
    showing_formatted: bool,
}

impl Workbench {
    pub fn open_grid_context(
        &mut self,
        position: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.grid_range(cx).is_none()
            || self.has_row_draft()
            || self.modal_open()
            || self.busy
            || self.close_requested
        {
            return;
        }
        w.focus(&self.grid_focus, cx);
        self.grid.context = Some(position);
        cx.notify();
    }

    pub fn grid_context(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::chrome_ui::Command::*;
        let position = self.grid.context?;
        let origin = self.current_origin()?;
        let cell = self.selected_cell()?;
        let range = self.grid_range(cx)?;
        let single = range.rows() == 1 && range.columns() == 1;
        let mut actions = vec![
            (CopyRange, "Copy selection"),
            (CopyHeaders, "Copy with headers · TSV"),
            (CopyCsv, "Copy as CSV"),
            (CopyJson, "Copy as JSON"),
            (CopyMarkdown, "Copy as Markdown"),
            (CopyRow, "Copy row"),
            (ExportSelection, "Export selection…"),
            (Inspect, "Inspect full cell…"),
        ];
        if self.page == Page::Table && single {
            actions.extend([
                (OnlyValue, "Filter by this value"),
                (ExcludeValue, "Exclude this value"),
                (Related, "Related rows…"),
            ]);
        }
        actions.extend([
            (Fill, "Edit / fill selection"),
            (Paste, "Paste cells…"),
            (Null, "Stage NULL"),
        ]);
        let items = actions
            .iter()
            .map(|(command, title)| {
                let item = ui::MenuItem::new(*title).disabled(!self.menu_enabled(*command, cx));
                if matches!(command, OnlyValue | Fill) {
                    item.separator_before()
                } else {
                    item
                }
            })
            .collect();
        let owner = cx.weak_entity();
        let dismiss = owner.clone();
        let menu = ui::menu(
            "grid-context",
            ui::button("grid-anchor", "", ui::ButtonVariant::Secondary, cx)
                .size_0()
                .p_0(),
            items,
            move |index, w, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.grid.context = None;
                    if s.current_origin().as_ref() == Some(&origin)
                        && s.selected_cell() == Some(cell)
                        && s.grid_range(cx) == Some(range)
                        && let Some(&(command, _)) = actions.get(index)
                    {
                        s.choose_menu(command, w, cx);
                    }
                    cx.notify();
                });
            },
        )
        .open(true)
        .on_open_change(move |open, _, cx| {
            if !open {
                let _ = dismiss.update(cx, |s, cx| {
                    s.grid.context = None;
                    cx.notify();
                });
            }
        });
        Some(
            div()
                .absolute()
                .top(position.y)
                .left(position.x)
                .size_0()
                .child(menu)
                .into_any_element(),
        )
    }
    pub(crate) fn live_row_height(&self) -> f32 {
        let prefs = &self.state.preferences;
        let height = prefs.grid_row_height.max(prefs.grid_font_size * 1.5 + 2.);
        if self.grid.draft.is_some() {
            height.max(112.)
        } else if self.page == Page::Table {
            height + 1.
        } else {
            height
        }
    }
    pub fn grid_gutter(&self) -> f32 {
        let base = if self.page == Page::Table { 45. } else { 54. };
        (base * self.state.preferences.grid_font_size / 13.).max(42.)
    }
    /// When only the last column would be cut off by Review, give its text a
    /// real boundary for ellipsis. Keep explicit widths and wide grids scrollable.
    pub(crate) fn fit_review_column(&mut self) {
        let Some(natural) = self.grid.auto_last_width else {
            return;
        };
        let reviewing = self.review_visible();
        let available = f32::from(self.grid_x_scroll.bounds().size.width) - self.grid_gutter();
        if let Some((last, others)) = self.widths.split_last_mut() {
            let room = available - others.iter().sum::<f32>();
            *last = if reviewing && room >= 104. {
                natural.min(room)
            } else {
                natural
            };
        }
    }
    /// Query edits may be parked while another table is in view. Identical
    /// columns and values do not give that table ownership of the batch.
    pub(crate) fn table_overlays(&self) -> &[RowChange] {
        if !self.changes.is_empty()
            && self.query_edit.batch.is_none()
            && self.change_target.is_some()
            && self.change_target == self.current_target()
        {
            &self.changes
        } else {
            &[]
        }
    }
    pub fn has_row_draft(&self) -> bool {
        self.row_editor.is_some() || self.grid.draft.is_some()
    }
    pub fn loaded_find(&self, cx: &App) -> String {
        if self.page == Page::Query
            && self.find_origin.is_some()
            && self.find_origin == self.current_origin()
        {
            self.result_filter.read(cx).value().to_lowercase()
        } else {
            String::new()
        }
    }
    pub fn visible_grid_rows(&self, cx: &App) -> Vec<usize> {
        let filter = self.loaded_find(cx);
        self.current_result()
            .map(|r| {
                r.rows
                    .iter()
                    .enumerate()
                    .filter(|(_, row)| {
                        filter.is_empty()
                            || row
                                .iter()
                                .any(|c| c.display().to_lowercase().contains(&filter))
                    })
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn select_grid_cell(&mut self, row: usize, column: usize, extend: bool, cx: &App) {
        if self.results_read_only() || self.grid.draft.is_some() {
            return;
        }
        let extend = extend && !self.grid.row_selection;
        self.follow_inspected_column(column, cx);
        self.grid.row_selection = false;
        let Some(origin) = self.current_origin() else {
            return;
        };
        let visible_rows = self.visible_grid_rows(cx);
        if extend
            && let Some(selection) = self.selected.as_mut()
            && selection.origin == origin
            && selection.visible_rows == visible_rows
        {
            selection.focus = GridPosition { row, column };
            return;
        }
        self.selected = Some(GridSelection {
            origin,
            row,
            column,
            focus: GridPosition { row, column },
            visible_rows,
        });
    }
    /// Hit-test the same virtual rows and frozen prefix that the grid paints.
    /// The workspace tick continues scrolling while the pointer rests at an edge.
    pub(crate) fn drag_grid_selection(&mut self, w: &Window, cx: &mut Context<Self>) {
        let Some(start) = self.grid.dragging else {
            return;
        };
        if !w.is_window_active()
            || !self.grid_focus.is_focused(w)
            || self.busy
            || self.modal_open()
            || self.has_row_draft()
            || self.selected_cell().is_none()
            || !self.grid_is_rendered()
        {
            self.grid.dragging = None;
            return;
        }
        let p = w.mouse_position();
        if (p.x - start.x).abs() < px(4.) && (p.y - start.y).abs() < px(4.) {
            return;
        }
        let horizontal = &self.grid_x_scroll;
        let vertical = self.grid_scroll.0.borrow().base_handle.clone();
        let viewport = horizontal.bounds();
        let rows = vertical.bounds();
        let (order, frozen) = self.column_order();
        if viewport.size.width <= px(0.)
            || rows.size.height <= px(0.)
            || order.is_empty()
            || order.iter().any(|&c| c >= self.widths.len())
        {
            return;
        }
        let edge = |position: Pixels, length: Pixels, step: f32| {
            if position < px(12.) {
                px(step)
            } else if position > length - px(12.) {
                px(-step)
            } else {
                px(0.)
            }
        };
        let x = p.x - viewport.origin.x;
        let y = p.y - rows.origin.y;
        let mut h = horizontal.offset();
        let mut v = vertical.offset();
        h.x = (h.x + edge(x, viewport.size.width, 18.)).clamp(-horizontal.max_offset().x, px(0.));
        v.y = (v.y + edge(y, rows.size.height, self.live_row_height() * 0.65))
            .clamp(-vertical.max_offset().y, px(0.));
        let scrolled = h != horizontal.offset() || v != vertical.offset();
        if scrolled {
            horizontal.set_offset(h);
            vertical.set_offset(v);
        }
        let mut left = px(self.grid_gutter()) + h.x;
        let mut column = *order.last().unwrap();
        for (i, &c) in order.iter().enumerate() {
            if i == 0 && frozen > 0 {
                left = left.max(px(0.));
            }
            if i == frozen && frozen > 0 {
                left += (px(self.grid_gutter()) + h.x).min(px(0.));
            }
            left += px(self.widths[c]);
            if x < left {
                column = c;
                break;
            }
        }
        let index = (f32::from(y.clamp(px(0.), rows.size.height - px(1.)) - v.y)
            / self.live_row_height()) as usize;
        let Some(selection) = &self.selected else {
            return;
        };
        let Some(&row) = selection
            .visible_rows
            .get(index)
            .or_else(|| selection.visible_rows.last())
        else {
            return;
        };
        if self.selected_cell() != Some((row, column)) {
            self.select_grid_cell(row, column, true, cx);
            cx.notify();
        } else if scrolled {
            cx.notify();
        }
    }
    pub fn select_grid_rows(&mut self, row: usize, extend: bool, cx: &App) {
        if self.results_read_only()
            || self.has_row_draft()
            || self.busy
            || self.close_requested
            || self.modal_open()
            || self.shared.borrow().shell_modal_open
        {
            return;
        }
        let Some(origin) = self.current_origin() else {
            return;
        };
        let visible_rows = self.visible_grid_rows(cx);
        let columns = self.current_result().map_or(0, |r| r.columns.len());
        if columns == 0 || !visible_rows.contains(&row) {
            return;
        }
        let anchor = self
            .selected
            .as_ref()
            .filter(|s| {
                extend
                    && self.grid.row_selection
                    && s.origin == origin
                    && s.visible_rows == visible_rows
            })
            .map_or(row, |s| s.row);
        self.selected = Some(GridSelection {
            origin,
            row: anchor,
            column: 0,
            focus: GridPosition {
                row,
                column: columns - 1,
            },
            visible_rows,
        });
        self.grid.row_selection = true;
    }
    pub fn grid_range(&self, cx: &App) -> Option<GridRange> {
        if self.results_read_only() {
            return None;
        }
        self.selected
            .as_ref()?
            .range(&self.current_origin()?, &self.visible_grid_rows(cx))
    }
    fn clipboard_dialect(&self) -> ClipboardDialect {
        if self.grid.lossless {
            ClipboardDialect::Rowboat
        } else {
            ClipboardDialect::Spreadsheet
        }
    }
    /// Rectangles are drawn/copied in display order. Writes still require one
    /// consecutive source span, with no skipped or reordered destination.
    pub(crate) fn projected_columns(&self, range: GridRange, whole_row: bool) -> Vec<usize> {
        let (order, _) = self.column_order();
        if whole_row || self.grid.row_selection {
            return order;
        }
        let index = |c| order.iter().position(|&i| i == c);
        match (index(range.start().column), index(range.end().column)) {
            (Some(a), Some(b)) => order[a.min(b)..=a.max(b)].to_vec(),
            _ => Vec::new(),
        }
    }
    fn source_span_visible(&self, start: usize, len: usize) -> bool {
        let (order, _) = self.column_order();
        order.iter().position(|&i| i == start).is_some_and(|pos| {
            order
                .iter()
                .skip(pos)
                .take(len)
                .copied()
                .eq(start..start + len)
        })
    }
    pub fn copy_grid(&mut self, whole_row: bool, cx: &mut Context<Self>) {
        let Some(mut range) = self.grid_range(cx) else {
            return;
        };
        let Some(result) = self.current_result() else {
            return;
        };
        if whole_row {
            let Ok(r) = GridRange::from_size(
                GridPosition {
                    row: range.start().row,
                    column: 0,
                },
                range.rows(),
                result.columns.len(),
            ) else {
                return;
            };
            range = r;
        }
        let limits = GridLimits::default();
        let mut width = range.columns();
        let copied = self
            .copy_projection(range, whole_row, limits, cx)
            .and_then(|projected| {
                width = projected.columns.len();
                let local =
                    GridRange::from_size(GridPosition { row: 0, column: 0 }, range.rows(), width)?;
                grid::export_tsv(&projected, local, self.clipboard_dialect(), limits)
            });
        match copied {
            Ok(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status = format!(
                    "Copied {} × {} · {} TSV",
                    range.rows(),
                    width,
                    if self.grid.lossless {
                        "Rowboat lossless"
                    } else {
                        "plain / display"
                    }
                );
            }
            Err(e) => self.fail(e.to_string()),
        }
        cx.notify();
    }
    pub(crate) fn copy_projection(
        &self,
        range: GridRange,
        whole_row: bool,
        limits: GridLimits,
        cx: &App,
    ) -> Result<QueryResult, grid::GridError> {
        use grid::GridError;
        let columns = self.projected_columns(range, whole_row);
        let cells = range
            .rows()
            .checked_mul(columns.len())
            .ok_or(GridError::Overflow)?;
        if range.rows() > limits.max_rows
            || columns.len() > limits.max_columns
            || cells > limits.max_cells
        {
            return Err(GridError::Limit);
        }
        let result = self.current_result().ok_or(GridError::Empty)?;
        let visible = self.visible_grid_rows(cx);
        let selected = visible
            .get(range.start().row..=range.end().row)
            .ok_or(GridError::Bounds)?;
        if range.end().column >= result.columns.len() {
            return Err(GridError::Bounds);
        }
        if columns.is_empty() {
            return Err(GridError::Empty);
        }
        let cell = |row: usize, column: usize| {
            let original = result.rows.get(row)?.get(column)?;
            Some(if self.page == Page::Table {
                effective_cell(result, self.table_overlays(), row, column)
            } else {
                self.query_effective_cell(row, column).unwrap_or(original)
            })
        };
        // Preflight borrowed payloads before allocating any copied cells. Encoded
        // TSV can be larger (quoting/hex); the core exporter enforces that final cap.
        let mut bytes = 0usize;
        for &row in selected {
            for &column in &columns {
                let size = match cell(row, column).ok_or(GridError::Ragged)? {
                    Cell::Null => 0,
                    Cell::Text(value) => value.len(),
                    Cell::Binary(value) => value.len(),
                };
                bytes = bytes.checked_add(size).ok_or(GridError::Overflow)?;
                if bytes > limits.max_bytes {
                    return Err(GridError::Limit);
                }
            }
        }
        Ok(QueryResult {
            columns: columns.iter().map(|&i| result.columns[i].clone()).collect(),
            rows: selected
                .iter()
                .map(|&row| {
                    columns
                        .iter()
                        .copied()
                        .map(|column| cell(row, column).expect("preflight validated cell").clone())
                        .collect()
                })
                .collect(),
            ..Default::default()
        })
    }
    pub fn grid_writable(&self) -> bool {
        if self.results_read_only() {
            return false;
        }
        if self.page == Page::Query {
            return self.database.is_some()
                && !self.busy
                && !self.close_requested
                && !self.transaction
                && self.transaction_known
                && self.profile.as_ref().is_some_and(|p| !p.read_only)
                && self.query_plan().is_some()
                && self.query_batch_matches();
        }
        self.page == Page::Table
            && self.query_edit.batch.is_none()
            && self.database.is_some()
            && !self.busy
            && !self.close_requested
            && self.profile.as_ref().is_some_and(|p| !p.read_only)
            && self.table.as_ref().is_some_and(|table| {
                self.catalog.iter().any(|t| {
                    &t.table == table
                        && matches!(
                            t.kind.as_str(),
                            "TABLE" | "BASE TABLE" | "PARTITIONED TABLE"
                        )
                })
            })
    }
    fn grid_target(&self) -> Result<RowTarget, String> {
        if !self.grid_writable() {
            return Err("Editing requires an idle, writable base-table session.".into());
        }
        if self.row_editor.is_some() {
            return Err("Stage or cancel the row editor first.".into());
        }
        let target = self.editing_target().ok_or("No verified edit source")?;
        if self.change_target.as_ref().is_some_and(|t| t != &target) {
            return Err("Staged changes belong to another table/session.".into());
        }
        Ok(target)
    }
    fn accept_grid_plan(
        &mut self,
        target: RowTarget,
        plan: Result<Vec<RowChange>, grid::GridError>,
        cx: &mut Context<Self>,
    ) {
        match plan {
            Ok(changes) => {
                if let Err(error) = self.validate_query_changes(&changes) {
                    self.fail(error);
                    cx.notify();
                    return;
                }
                self.changes = changes;
                self.bind_query_changes();
                self.change_target = (!self.changes.is_empty()).then_some(target);
                self.grid.draft = None;
                self.status = format!("{} row changes staged · Review → Apply", self.changes.len());
            }
            Err(e) => self.fail(e.to_string()),
        }
        cx.notify();
    }
    pub fn clear_grid(&mut self, cx: &mut Context<Self>) {
        let outcome = (|| {
            let target = self.grid_target()?;
            if self.grid.draft.is_some() {
                return Err("Stage or cancel the cell draft first.".into());
            }
            let range = self
                .grid_range(cx)
                .ok_or("Select a current table range first")?;
            if !self.source_span_visible(range.start().column, range.columns()) {
                return Err(
                    "Show hidden columns or unfreeze keys before clearing across a gap.".into(),
                );
            }
            Ok((
                target,
                grid::stage_clear(
                    &self.editing_result(cx),
                    &self.editing_structure(),
                    range,
                    &self.changes,
                    GridLimits::default(),
                ),
            ))
        })();
        match outcome {
            Ok((target, plan)) => self.accept_grid_plan(target, plan, cx),
            Err(e) => {
                self.fail(e);
                cx.notify();
            }
        }
    }
    pub fn begin_cell_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid.draft.is_some() {
            return;
        }
        let target = match self.grid_target() {
            Ok(t) => t,
            Err(e) => {
                self.fail(e);
                cx.notify();
                return;
            }
        };
        let Some(range) = self.grid_range(cx) else {
            return;
        };
        if !self.source_span_visible(range.start().column, range.columns()) {
            self.fail("Show hidden columns or unfreeze keys before filling across a gap.".into());
            return;
        }
        let result = self.editing_result(cx);
        if range.validate(&result).is_err() {
            return;
        }
        if self.page == Page::Query
            && self.query_plan().is_some_and(|p| {
                p.columns().iter().enumerate().any(|(i, c)| {
                    i >= range.start().column && i <= range.end().column && !c.editable
                })
            })
        {
            self.fail("Selected range includes a generated/noneditable source column".into());
            cx.notify();
            return;
        }
        let position = range.start();
        let cell = effective_cell(&result, &self.changes, position.row, position.column).clone();
        let kind = match cell {
            Cell::Null => ValueKind::Null,
            Cell::Binary(_) => ValueKind::Binary,
            _ => ValueKind::Text,
        };
        let text = if matches!(cell, Cell::Null) {
            String::new()
        } else {
            cell.display()
        };
        let value = forms::textarea(text, window, cx);
        value.update(cx, |v, cx| v.focus(window, cx));
        self.query_edit.draft = if self.page == Page::Query {
            self.query_binding()
        } else {
            None
        };
        self.grid.draft = Some(CellDraft {
            target,
            range,
            snapshot: result,
            value,
            kind,
        });
        cx.notify();
    }
    pub fn cell_edit_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.cell_edit_command(
            &event.keystroke.key,
            event.keystroke.modifiers.control,
            event.keystroke.modifiers.shift,
            window,
            cx,
        )
    }
    pub fn cell_edit_command(
        &mut self,
        key: &str,
        control: bool,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.results_read_only() {
            return false;
        }
        let Some(draft) = self.grid.draft.as_ref() else {
            return false;
        };
        if self.close_requested
            || self.busy
            || self.modal_open()
            || !draft.value.read(cx).focus_handle(cx).is_focused(window)
        {
            return false;
        }
        if key == "escape" {
            self.grid.draft = None;
            window.focus(&self.grid_focus, cx);
            cx.notify();
            return true;
        }
        if key != "tab" && !(key == "enter" && control) {
            return false;
        }
        let position = draft.range.start();
        self.stage_cell_draft(cx);
        if self.grid.draft.is_some() {
            return true;
        }
        window.focus(&self.grid_focus, cx);
        if key == "tab" {
            let (order, _) = self.column_order();
            let columns = order.len();
            let rows = self.visible_grid_rows(cx);
            let count = rows.len() * columns;
            if count > 0 {
                let current = position.row * columns
                    + order
                        .iter()
                        .position(|&i| i == position.column)
                        .unwrap_or(0);
                let next = if shift {
                    current.saturating_sub(1)
                } else {
                    (current + 1).min(count - 1)
                };
                self.select_grid_cell(rows[next / columns], order[next % columns], false, cx);
                self.reveal_selected_cell();
                self.begin_cell_edit(window, cx);
            }
        }
        true
    }
    pub fn stage_cell_draft(&mut self, cx: &mut Context<Self>) {
        let outcome = (|| {
            let target = self.grid_target()?;
            let draft = self.grid.draft.as_ref().ok_or("No cell draft")?;
            let result = self.editing_result(cx);
            if !self.query_draft_current()
                || !draft_matches(&draft.target, &draft.snapshot, &target, &result)
            {
                return Err(
                    "Cell draft belongs to an older table result. Cancel and select again.".into(),
                );
            }
            let value = draft.kind.parse(&draft.value.read(cx).value())?;
            Ok((
                target,
                grid::stage_fill(
                    &result,
                    &self.editing_structure(),
                    draft.range,
                    value,
                    &self.changes,
                    GridLimits::default(),
                ),
            ))
        })();
        match outcome {
            Ok((target, plan)) => self.accept_grid_plan(target, plan, cx),
            Err(e) => {
                self.fail(e);
                cx.notify();
            }
        }
    }
    pub fn inspect_cell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid_range(cx).is_none() {
            return;
        }
        let Some((row, column)) = self.selected_cell() else {
            return;
        };
        let Some(result) = self.current_result() else {
            return;
        };
        let Some(cell) = result.rows.get(row).and_then(|r| r.get(column)) else {
            return;
        };
        let cell = if self.page == Page::Table {
            effective_cell(result, self.table_overlays(), row, column)
        } else {
            self.query_effective_cell(row, column).unwrap_or(cell)
        };
        let title = format!(
            "{} · {}",
            result.columns[column].name, result.columns[column].data_type
        );
        self.inspect_record_value(title, cell.clone(), window, cx);
    }
    /// Shared read-only text/hex modal, including immutable pinned record values.
    pub fn inspect_record_value(
        &mut self,
        title: String,
        raw: Cell,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (description, preview) = inspector_text(&raw);
        let formatted = formatted_json(&raw);
        let title = format!("{title} · {description}");
        let text = forms::textarea(preview.clone(), window, cx);
        text.update(cx, |t, cx| {
            t.set_readonly(true, cx);
            t.focus(window, cx);
        });
        self.grid.inspector = Some(CellInspector {
            title,
            text,
            raw,
            preview,
            formatted,
            showing_formatted: false,
        });
        cx.notify();
    }
    pub fn render_grid_tools(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.grid.draft.is_none() {
            return div().into_any_element();
        }
        let mut tools = row().flex_wrap().px_3().py_1().bg(cx.omarchy().surface);
        if let Some(range) = self.grid_range(cx) {
            tools = tools.child(label(
                format!(
                    "{} × {} · Shift-click to extend",
                    range.rows(),
                    range.columns()
                ),
                cx,
            ));
        }
        if let Some(draft) = &self.grid.draft {
            let input = draft.value.clone();
            tools = tools
                .child(label(
                    format!("Fill {} × {}", draft.range.rows(), draft.range.columns()),
                    cx,
                ))
                .child(draft.kind.menu("cell-kind", true, cx, move |s, kind, cx| {
                    if let Some(d) = s.grid.draft.as_mut().filter(|d| d.value == input) {
                        d.kind = kind;
                        cx.notify();
                    }
                }))
                .child(action(
                    "stage-cell",
                    "Stage · Ctrl+Enter",
                    true,
                    !self.busy,
                    cx,
                    |s, w, cx| {
                        s.stage_cell_draft(cx);
                        if s.grid.draft.is_none() {
                            w.focus(&s.grid_focus, cx);
                        }
                    },
                ))
                .child(action(
                    "cancel-cell",
                    "Cancel · Esc",
                    false,
                    true,
                    cx,
                    |s, w, cx| {
                        s.grid.draft = None;
                        w.focus(&s.grid_focus, cx);
                        cx.notify();
                    },
                ));
        }
        tools.into_any_element()
    }
    pub fn render_cell_inspector(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let inspector = self.grid.inspector.as_ref().unwrap();
        let theme = cx.omarchy().clone();
        let text = inspector.text.read(cx).value();
        let lines = text
            .lines()
            .take(22)
            .map(|line| line.chars().take(1400).count().div_ceil(64).max(1))
            .sum::<usize>();
        let height = px(18. * lines.clamp(4, 22) as f32 + 32.);
        self.modal(
            "value-inspector",
            inspector.title.clone(),
            column()
                .w(px(if lines <= 4 { 596. } else { 752. }))
                .h(height + px(86.))
                .p_5()
                .gap_3()
                .child(
                    ui::textarea("cell-inspector", &inspector.text, window, cx)
                        .font_family(theme.mono_font.clone())
                        .min_h(px(70.))
                        .flex_1(),
                )
                .child(
                    row()
                        .flex_wrap()
                        .flex_shrink_0()
                        .child(label("Read only", cx))
                        .when(inspector.formatted.is_some(), |r| {
                            r.child(action(
                                "inspector-format",
                                if inspector.showing_formatted {
                                    "Show raw"
                                } else {
                                    "Format JSON"
                                },
                                false,
                                true,
                                cx,
                                |s, w, cx| {
                                    if let Some(i) = &mut s.grid.inspector {
                                        i.showing_formatted = !i.showing_formatted;
                                        let text = if i.showing_formatted {
                                            i.formatted.as_ref().unwrap_or(&i.preview)
                                        } else {
                                            &i.preview
                                        };
                                        i.text.update(cx, |v, cx| v.set_value(text.clone(), w, cx));
                                    }
                                    cx.notify();
                                },
                            ))
                        })
                        .child(div().flex_1())
                        .child(action(
                            "inspector-copy-raw",
                            "Copy original",
                            true,
                            true,
                            cx,
                            |s, _, cx| {
                                if let Some(i) = &s.grid.inspector {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        i.raw.display(),
                                    ));
                                }
                                cx.notify();
                            },
                        )),
                ),
            cx,
        )
    }
}

fn same_snapshot(a: &QueryResult, b: &QueryResult) -> bool {
    a.columns.len() == b.columns.len()
        && a.columns
            .iter()
            .zip(&b.columns)
            .all(|(a, b)| a.name == b.name && a.data_type == b.data_type)
        && a.rows == b.rows
}
fn draft_matches(
    target: &RowTarget,
    snapshot: &QueryResult,
    current: &RowTarget,
    result: &QueryResult,
) -> bool {
    target == current && same_snapshot(snapshot, result)
}
pub fn effective_cell<'a>(
    result: &'a QueryResult,
    changes: &'a [RowChange],
    row: usize,
    column: usize,
) -> &'a Cell {
    let values = &result.rows[row];
    let name = &result.columns[column].name;
    for change in changes {
        if let RowChange::Update {
            original,
            values: updated,
        } = change
            && original.len() == result.columns.len()
            && result
                .columns
                .iter()
                .zip(values)
                .all(|(col, value)| original.iter().any(|(n, v)| n == &col.name && v == value))
            && let Some((_, value)) = updated.iter().find(|(n, _)| n == name)
        {
            return value;
        }
    }
    &values[column]
}
fn inspector_text(cell: &Cell) -> (String, String) {
    const MAX: usize = 64 * 1024;
    match cell {
        Cell::Null => (
            "SQL NULL".into(),
            "SQL NULL (distinct from empty text and the text NULL)".into(),
        ),
        Cell::Text(text) => {
            let preview: String = text.chars().take(MAX).collect();
            (
                format!("Text · {} bytes", text.len()),
                if preview.len() < text.len() {
                    format!("{preview}\n… preview truncated; use Copy range for the full value")
                } else {
                    preview
                },
            )
        }
        Cell::Binary(bytes) => {
            let mut text = String::new();
            for (index, chunk) in bytes.chunks(16).take(MAX / 16).enumerate() {
                let hex = chunk
                    .iter()
                    .map(|b| format!("{b:02x} "))
                    .collect::<String>();
                let ascii = chunk
                    .iter()
                    .map(|b| {
                        if b.is_ascii_graphic() || *b == b' ' {
                            *b as char
                        } else {
                            '.'
                        }
                    })
                    .collect::<String>();
                text.push_str(&format!("{:08x}  {hex:48}  |{ascii}|\n", index * 16));
            }
            if bytes.len() > MAX {
                text.push_str(
                    "… preview truncated; use Rowboat lossless Copy range for all bytes\n",
                );
            }
            if bytes.len() <= MAX
                && let Ok(utf8) = std::str::from_utf8(bytes)
            {
                text.push_str(&format!("\nUTF-8:\n{utf8}"));
            }
            (
                format!("Binary · {} bytes · hex / ASCII", bytes.len()),
                text,
            )
        }
    }
}

fn formatted_json(cell: &Cell) -> Option<String> {
    let Cell::Text(text) = cell else {
        return None;
    };
    if text.len() > 64 * 1024 {
        return None;
    }
    let json = serde_json::from_str::<serde_json::Value>(text).ok()?;
    serde_json::to_string_pretty(&json).ok()
}

#[cfg(test)]
mod tests {
    use super::{ValueKind, draft_matches, effective_cell, formatted_json, inspector_text};
    use crate::forms::RowTarget;
    use rowboat_core::{
        Cell, QueryResult, RowChange,
        grid::{self, ClipboardDialect, GridLimits, GridPosition, GridRange},
    };
    use rowboat_core::{Column, Structure, TableRef};
    fn result() -> QueryResult {
        let column = |name: &str, key: bool| Column {
            name: name.into(),
            data_type: "text".into(),
            nullable: !key,
            primary_key: key,
            default_value: None,
        };
        QueryResult {
            columns: vec![
                column("tenant", true),
                column("id", true),
                column("value", false),
                column("other", false),
            ],
            rows: vec![vec![
                Cell::Text("a".into()),
                Cell::Text("1".into()),
                Cell::Text("original".into()),
                Cell::Null,
            ]],
            ..Default::default()
        }
    }
    fn target() -> RowTarget {
        RowTarget {
            connection_id: "pg".into(),
            session_generation: 3,
            table: TableRef {
                schema: "public".into(),
                name: "items".into(),
            },
        }
    }
    #[test]
    fn cell_draft_rejects_reconnected_replaced_sorted_or_remapped_results() {
        let original = result();
        let owner = target();
        assert!(draft_matches(&owner, &original, &owner, &original));
        let mut changed = owner.clone();
        changed.session_generation += 1;
        assert!(!draft_matches(&owner, &original, &changed, &original));
        changed = owner.clone();
        changed.connection_id = "mysql".into();
        assert!(!draft_matches(&owner, &original, &changed, &original));
        changed = owner.clone();
        changed.table.name = "other".into();
        assert!(!draft_matches(&owner, &original, &changed, &original));
        let mut refreshed = original.clone();
        refreshed.rows[0][2] = Cell::Text("server changed".into());
        assert!(!draft_matches(&owner, &original, &owner, &refreshed));
        refreshed = original.clone();
        refreshed.columns.swap(2, 3);
        assert!(!draft_matches(&owner, &original, &owner, &refreshed));
    }
    #[test]
    fn staged_display_overlay_keeps_full_original_and_lossless_copy_retains_types() {
        let result = result();
        let structure = Structure {
            columns: result.columns.clone(),
            ..Default::default()
        };
        let range = GridRange::from_size(GridPosition { row: 0, column: 2 }, 1, 1).unwrap();
        let first = grid::stage_fill(
            &result,
            &structure,
            range,
            Cell::Binary(vec![0, 255]),
            &[],
            GridLimits::default(),
        )
        .unwrap();
        let range = GridRange::from_size(GridPosition { row: 0, column: 3 }, 1, 1).unwrap();
        let changes = grid::stage_fill(
            &result,
            &structure,
            range,
            Cell::Text("\\N".into()),
            &first,
            GridLimits::default(),
        )
        .unwrap();
        assert_eq!(changes.len(), 1);
        assert!(
            matches!(&changes[0],RowChange::Update{original,values} if original.len()==4 && values.len()==2)
        );
        assert_eq!(result.rows[0][2], Cell::Text("original".into()));
        let shown = QueryResult {
            columns: result.columns.clone(),
            rows: vec![
                (0..4)
                    .map(|c| effective_cell(&result, &changes, 0, c).clone())
                    .collect(),
            ],
            ..Default::default()
        };
        let range = GridRange::from_size(GridPosition { row: 0, column: 0 }, 1, 4).unwrap();
        let copied = grid::export_tsv(
            &shown,
            range,
            ClipboardDialect::Rowboat,
            GridLimits::default(),
        )
        .unwrap();
        assert_eq!(
            grid::parse_tsv(&copied, ClipboardDialect::Rowboat, GridLimits::default())
                .unwrap()
                .rows(),
            shown.rows
        );
        assert_eq!(
            ValueKind::Text.parse("NULL").unwrap(),
            Cell::Text("NULL".into())
        );
        assert_eq!(ValueKind::Text.parse("").unwrap(), Cell::Text("".into()));
        assert_eq!(ValueKind::Null.parse("ignored").unwrap(), Cell::Null);
        assert!(ValueKind::Binary.parse("zz").is_err());
    }
    #[test]
    fn json_view_preserves_large_integer_decimal_and_raw_spelling() {
        let raw = r#"{"id":1234567890123456789012345678901234567890,"decimal":0.123456789012345678901234567890,"escaped":"\u0041"}"#;
        let cell = Cell::Text(raw.into());
        let formatted = formatted_json(&cell).unwrap();
        assert!(formatted.contains("1234567890123456789012345678901234567890"));
        assert!(formatted.contains("0.123456789012345678901234567890"));
        assert_eq!(inspector_text(&cell).1, raw);
        assert_eq!(cell.display(), raw);
    }
    #[test]
    fn binary_inspection_is_bounded_and_keeps_raw_bytes_untouched() {
        let bytes = vec![255; 128 * 1024];
        let cell = Cell::Binary(bytes.clone());
        let (title, preview) = inspector_text(&cell);
        assert!(title.contains("131072 bytes"));
        assert!(preview.contains("preview truncated"));
        assert!(preview.len() < 400_000);
        assert_eq!(cell, Cell::Binary(bytes));
    }
}
