//! Nested parameterized filter drafts; applied expressions are immutable snapshots.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::{Page, TablePage, Workbench},
    forms::{self, RowTarget},
    grid_ui::ValueKind,
    view::{action, column, label, row},
};
use gpui_kit::{base::input::InputState, prelude::*, *};
use rowboat_core::{Cell, Filter, FilterExpr, FilterOp};

// Display only. Filtering continues to use typed, parameterized expressions.
pub(crate) fn describe_filter(expr: &FilterExpr) -> String {
    fn value(cell: &Cell) -> String {
        match cell {
            Cell::Null => "NULL".into(),
            Cell::Binary(bytes) => format!("<{} bytes>", bytes.len()),
            Cell::Text(text) => {
                let v: String = text.chars().take(64).collect();
                format!(
                    "'{}{}'",
                    v.replace('\'', "''"),
                    if v.len() < text.len() { "…" } else { "" }
                )
            }
        }
    }
    match expr {
        FilterExpr::Leaf(f) => {
            let op = match f.op {
                FilterOp::Eq => "=",
                FilterOp::NotEq => "≠",
                FilterOp::Less => "<",
                FilterOp::LessEq => "≤",
                FilterOp::Greater => ">",
                FilterOp::GreaterEq => "≥",
                FilterOp::Contains => "contains",
                FilterOp::StartsWith => "starts with",
                FilterOp::IsNull => return format!("{} IS NULL", f.column),
                FilterOp::IsNotNull => return format!("{} IS NOT NULL", f.column),
            };
            format!("{} {op} {}", f.column, value(&f.value))
        }
        FilterExpr::And(children) | FilterExpr::Or(children) => {
            if children.is_empty() {
                return if matches!(expr, FilterExpr::And(_)) {
                    "All rows"
                } else {
                    "No rows"
                }
                .into();
            }
            let glue = if matches!(expr, FilterExpr::And(_)) {
                " AND "
            } else {
                " OR "
            };
            let body = children
                .iter()
                .map(describe_filter)
                .collect::<Vec<_>>()
                .join(glue);
            if children.len() > 1 {
                format!("({body})")
            } else {
                body
            }
        }
        FilterExpr::In {
            column,
            negated,
            values,
        } => format!(
            "{column} {}IN ({})",
            if *negated { "NOT " } else { "" },
            values.iter().map(value).collect::<Vec<_>>().join(", ")
        ),
        FilterExpr::Between {
            column,
            negated,
            low,
            high,
        } => format!(
            "{column} {}BETWEEN {} AND {}",
            if *negated { "NOT " } else { "" },
            value(low),
            value(high)
        ),
    }
}

#[derive(Default)]
pub struct FilterState {
    pub active: Option<BoundFilter>,
    pub editor: Option<FilterEditor>,
    next: u64,
}
pub struct BoundFilter {
    pub target: RowTarget,
    pub expression: FilterExpr,
    pub saved: Option<String>,
}
pub struct FilterEditor {
    target: RowTarget,
    root: Node,
    name: Entity<InputState>,
    saved: Option<String>,
}
struct Node {
    id: u64,
    kind: NodeKind,
}
enum NodeKind {
    Group {
        all: bool,
        children: Vec<Node>,
    },
    Condition {
        column: Entity<InputState>,
        op: usize,
        values: Vec<Value>,
    },
}
struct Value {
    kind: ValueKind,
    input: Entity<InputState>,
}
const OPS: [&str; 14] = [
    "=",
    "≠",
    "<",
    ">",
    "≤",
    "≥",
    "contains",
    "starts with",
    "IS NULL",
    "IS NOT NULL",
    "IN",
    "NOT IN",
    "BETWEEN",
    "NOT BETWEEN",
];
fn predicate(column: String, op: usize, values: Vec<Cell>) -> anyhow::Result<FilterExpr> {
    let leaf = match op {
        0 => FilterOp::Eq,
        1 => FilterOp::NotEq,
        2 => FilterOp::Less,
        3 => FilterOp::Greater,
        4 => FilterOp::LessEq,
        5 => FilterOp::GreaterEq,
        6 => FilterOp::Contains,
        7 => FilterOp::StartsWith,
        8 => FilterOp::IsNull,
        9 => FilterOp::IsNotNull,
        10 | 11 => {
            return Ok(FilterExpr::In {
                column,
                values,
                negated: op == 11,
            });
        }
        12 | 13 => {
            anyhow::ensure!(values.len() == 2, "BETWEEN needs two values");
            return Ok(FilterExpr::Between {
                column,
                low: values[0].clone(),
                high: values[1].clone(),
                negated: op == 13,
            });
        }
        _ => anyhow::bail!("Unknown filter operator"),
    };
    Ok(FilterExpr::Leaf(Filter {
        column,
        op: leaf,
        value: if matches!(op, 8 | 9) {
            Cell::Null
        } else {
            values
                .into_iter()
                .next()
                .ok_or_else(|| anyhow::anyhow!("Filter needs a value"))?
        },
    }))
}
impl Value {
    fn new(cell: Cell, window: &mut Window, cx: &mut App) -> Self {
        let kind = match &cell {
            Cell::Text(_) => ValueKind::Text,
            Cell::Binary(_) => ValueKind::Binary,
            Cell::Null => ValueKind::Null,
        };
        Self {
            kind,
            input: forms::input(
                if matches!(cell, Cell::Null) {
                    String::new()
                } else {
                    cell.display()
                },
                "Bound value",
                window,
                cx,
            ),
        }
    }
}
impl Node {
    fn from_expr(expr: FilterExpr, next: &mut u64, window: &mut Window, cx: &mut App) -> Self {
        let id = *next;
        *next += 1;
        let condition =
            |column, op, cells: Vec<Cell>, window: &mut Window, cx: &mut App| NodeKind::Condition {
                column: forms::input(column, "Column name", window, cx),
                op,
                values: cells
                    .into_iter()
                    .map(|cell| Value::new(cell, window, cx))
                    .collect(),
            };
        let kind = match expr {
            FilterExpr::And(children) => NodeKind::Group {
                all: true,
                children: children
                    .into_iter()
                    .map(|c| Self::from_expr(c, next, window, cx))
                    .collect(),
            },
            FilterExpr::Or(children) => NodeKind::Group {
                all: false,
                children: children
                    .into_iter()
                    .map(|c| Self::from_expr(c, next, window, cx))
                    .collect(),
            },
            FilterExpr::Leaf(filter) => {
                let op = match filter.op {
                    FilterOp::Eq => 0,
                    FilterOp::NotEq => 1,
                    FilterOp::Less => 2,
                    FilterOp::Greater => 3,
                    FilterOp::LessEq => 4,
                    FilterOp::GreaterEq => 5,
                    FilterOp::Contains => 6,
                    FilterOp::StartsWith => 7,
                    FilterOp::IsNull => 8,
                    FilterOp::IsNotNull => 9,
                };
                condition(filter.column, op, vec![filter.value], window, cx)
            }
            FilterExpr::In {
                column,
                values,
                negated,
            } => condition(column, if negated { 11 } else { 10 }, values, window, cx),
            FilterExpr::Between {
                column,
                low,
                high,
                negated,
            } => condition(
                column,
                if negated { 13 } else { 12 },
                vec![low, high],
                window,
                cx,
            ),
        };
        Self { id, kind }
    }
    fn find_mut(&mut self, id: u64) -> Option<&mut Node> {
        if self.id == id {
            return Some(self);
        }
        if let NodeKind::Group { children, .. } = &mut self.kind {
            return children.iter_mut().find_map(|child| child.find_mut(id));
        }
        None
    }
    fn remove(&mut self, id: u64) {
        if let NodeKind::Group { children, .. } = &mut self.kind {
            children.retain(|c| c.id != id);
            for child in children {
                child.remove(id);
            }
        }
    }
    fn count(&self) -> usize {
        1 + match &self.kind {
            NodeKind::Group { children, .. } => children.iter().map(Self::count).sum(),
            _ => 0,
        }
    }
    fn expression(&self, columns: &[rowboat_core::Column], cx: &App) -> anyhow::Result<FilterExpr> {
        match &self.kind {
            NodeKind::Group { all, children } => {
                let children = children
                    .iter()
                    .map(|c| c.expression(columns, cx))
                    .collect::<anyhow::Result<Vec<_>>>()?;
                Ok(if *all {
                    FilterExpr::And(children)
                } else {
                    FilterExpr::Or(children)
                })
            }
            NodeKind::Condition { column, op, values } => {
                let name = column.read(cx).value().to_string();
                anyhow::ensure!(
                    columns.iter().any(|c| c.name == name),
                    "Unknown filter column: {name}"
                );
                let values = if matches!(op, 8 | 9) {
                    vec![]
                } else {
                    values
                        .iter()
                        .map(|v| {
                            v.kind
                                .parse(&v.input.read(cx).value())
                                .map_err(anyhow::Error::msg)
                        })
                        .collect::<anyhow::Result<Vec<_>>>()?
                };
                predicate(name, *op, values)
            }
        }
    }
}
impl Workbench {
    pub(crate) fn saved_table_filter(
        &self,
        id: &str,
        table: &rowboat_core::TableRef,
    ) -> Option<&rowboat_services::SavedFilter> {
        self.state.saved_filters.iter().find(|f| {
            f.id == id && &f.table == table && Some(&f.connection_id) == self.owner.as_ref()
        })
    }

    pub fn filter_expression(&self) -> Option<FilterExpr> {
        let target = self.current_target()?;
        self.filters
            .active
            .as_ref()
            .filter(|a| a.target == target)
            .map(|a| a.expression.clone())
    }
    pub(crate) fn filter_selected_value(&mut self, exclude: bool, cx: &mut Context<Self>) {
        let (Some(target), Some((row, column))) = (self.current_target(), self.selected_cell())
        else {
            return;
        };
        let Some(value) = self.table_result.rows.get(row).and_then(|r| r.get(column)) else {
            return;
        };
        let Some(field) = self.table_result.columns.get(column) else {
            return;
        };
        let op = match (exclude, value) {
            (true, Cell::Null) => FilterOp::IsNotNull,
            (false, Cell::Null) => FilterOp::IsNull,
            (true, _) => FilterOp::NotEq,
            (false, _) => FilterOp::Eq,
        };
        let mut predicate = FilterExpr::Leaf(Filter {
            column: field.name.clone(),
            op,
            value: value.clone(),
        });
        if exclude && !matches!(value, Cell::Null) {
            // SQL inequality alone would also hide every null row.
            predicate = FilterExpr::Or(vec![
                predicate,
                FilterExpr::Leaf(Filter {
                    column: field.name.clone(),
                    op: FilterOp::IsNull,
                    value: Cell::Null,
                }),
            ]);
        }
        let expression = match self.filter_expression() {
            Some(FilterExpr::And(mut items)) => {
                items.push(predicate);
                FilterExpr::And(items)
            }
            Some(existing) => FilterExpr::And(vec![existing, predicate]),
            None => predicate,
        };
        if let Err(e) = expression.validate() {
            self.fail(format!("Filter: {e:#}"));
            cx.notify();
            return;
        }
        self.filters.active = Some(BoundFilter {
            target,
            expression,
            saved: None,
        });
        self.browse_request.filters.clear();
        self.browse_request.offset = 0;
        self.refresh_table(cx);
    }
    pub fn show_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_extension_dialog() {
            return;
        }
        if self.busy
            || self.close_requested
            || self.has_row_draft()
            || self.preferences_form.is_some()
        {
            return;
        }
        let Some(target) = self.current_target() else {
            return;
        };
        let expression = self
            .filter_expression()
            .unwrap_or_else(|| FilterExpr::And(vec![]));
        let (saved, name) = self
            .filters
            .active
            .as_ref()
            .and_then(|filter| filter.saved.as_ref())
            .and_then(|id| self.saved_table_filter(id, &target.table))
            .filter(|f| f.expression == expression)
            .map(|f| (Some(f.id.clone()), f.name.clone()))
            .unwrap_or_default();
        let expression = match expression {
            FilterExpr::And(_) | FilterExpr::Or(_) => expression,
            other => FilterExpr::And(vec![other]),
        };
        let root = Node::from_expr(expression, &mut self.filters.next, window, cx);
        self.error = None;
        self.filters.editor = Some(FilterEditor {
            target,
            root,
            name: forms::input(name, "Saved filter name", window, cx),
            saved,
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }
    fn filter_draft(&self, cx: &App) -> anyhow::Result<(RowTarget, FilterExpr)> {
        let editor = self
            .filters
            .editor
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("No filter draft"))?;
        anyhow::ensure!(
            self.current_target() == Some(editor.target.clone()),
            "Filter draft belongs to another table or session"
        );
        let expression = editor.root.expression(&self.structure.columns, cx)?;
        expression.validate()?;
        Ok((editor.target.clone(), expression))
    }
    fn apply_filter_draft(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.close_requested || self.has_row_draft() || !self.changes.is_empty() {
            self.fail("Apply or revert pending row edits before changing filters.".into());
            cx.notify();
            return;
        }
        match self.filter_draft(cx) {
            Ok((target, mut expression)) => {
                let saved = self
                    .filters
                    .editor
                    .as_ref()
                    .and_then(|e| e.saved.as_deref())
                    .and_then(|id| self.saved_table_filter(id, &target.table));
                // The editor adds a root group around a single saved condition.
                // Preserve the stored form only if the condition is untouched.
                if let Some(f) = saved
                    && let FilterExpr::And(items) = &expression
                    && items.as_slice() == std::slice::from_ref(&f.expression)
                {
                    expression = f.expression.clone();
                }
                self.filters.active = Some(BoundFilter {
                    saved: saved
                        .filter(|f| f.expression == expression)
                        .map(|f| f.id.clone()),
                    target,
                    expression,
                });
                self.filters.editor = None;
                self.browse_request.filters.clear();
                self.browse_request.offset = 0;
                self.page = Page::Table;
                self.table_page = TablePage::Content;
                self.refresh_table(cx);
            }
            Err(e) => {
                self.fail(format!("Filter: {e:#}"));
                cx.notify();
            }
        }
    }
    fn save_filter_draft(&mut self, cx: &mut Context<Self>) {
        let result = (|| {
            let (target, expression) = self.filter_draft(cx)?;
            let editor = self.filters.editor.as_ref().unwrap();
            let id = editor
                .saved
                .clone()
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let saved = rowboat_services::SavedFilter {
                id,
                name: editor.name.read(cx).value().trim().into(),
                connection_id: target.connection_id,
                table: target.table,
                expression,
            };
            let shared = self.shared.borrow();
            anyhow::ensure!(shared.writable, "App data is not writable");
            let mut state = shared.state.clone();
            state.saved_filters.retain(|f| f.id != saved.id);
            state.saved_filters.push(saved.clone());
            rowboat_services::validate_app_state(&state)?;
            Ok::<_, anyhow::Error>(saved)
        })();
        match result {
            Ok(saved) => {
                self.filters.editor.as_mut().unwrap().saved = Some(saved.id.clone());
                self.edit_state(|state| {
                    state.saved_filters.retain(|f| f.id != saved.id);
                    state.saved_filters.push(saved);
                });
                self.status =
                    "Filter saved for this connection and table; apply explicitly to browse."
                        .into();
            }
            Err(e) => self.fail(format!("Save filter: {e:#}")),
        }
        cx.notify();
    }
    fn add_filter_node(
        &mut self,
        parent: u64,
        group: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = &mut self.filters.editor else {
            return;
        };
        if editor.root.count() >= 256 {
            return;
        }
        let expr = if group {
            FilterExpr::And(vec![])
        } else {
            FilterExpr::Leaf(Filter {
                column: self
                    .structure
                    .columns
                    .first()
                    .map(|c| c.name.clone())
                    .unwrap_or_default(),
                op: FilterOp::Eq,
                value: Cell::Text(String::new()),
            })
        };
        let node = Node::from_expr(expr, &mut self.filters.next, window, cx);
        if let Some(Node {
            kind: NodeKind::Group { children, .. },
            ..
        }) = editor.root.find_mut(parent)
        {
            children.push(node);
        }
        cx.notify();
    }
    fn change_filter_op(
        &mut self,
        id: u64,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Node {
            kind: NodeKind::Condition { op, values, .. },
            ..
        }) = self
            .filters
            .editor
            .as_mut()
            .and_then(|e| e.root.find_mut(id))
        {
            *op = index;
            let required = if *op >= 12 { 2 } else { 1 };
            while values.len() < required {
                values.push(Value::new(Cell::Text(String::new()), window, cx));
            }
            if *op < 10 || *op >= 12 {
                values.truncate(required);
            }
            if !matches!(*op, 10 | 11) {
                for value in values {
                    if value.kind == ValueKind::Null {
                        value.kind = ValueKind::Text;
                    }
                }
            }
        }
        cx.notify();
    }
    fn render_filter_node(
        &self,
        node: &Node,
        columns: &std::rc::Rc<[String]>,
        root: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = node.id;
        let theme = cx.omarchy().clone();
        let remove = (!root).then(|| {
            crate::view::icon_action(
                ("filter-remove", id),
                ui::IconName::Close,
                "Remove from filter",
                true,
                cx,
                move |s, _, cx| {
                    if let Some(e) = &mut s.filters.editor {
                        e.root.remove(id);
                    }
                    cx.notify();
                },
            )
        });
        let mut body = column()
            .flex_shrink_0()
            .p_2()
            .gap_2()
            .rounded(px(8.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.background);
        match &node.kind {
            NodeKind::Group { all, children } => {
                let owner = cx.weak_entity();
                let logic = ["AND · match all", "OR · match any"];
                let selected = usize::from(!*all);
                let mode = ui::menu(
                    ("filter-group", id),
                    ui::menu_button(("filter-logic", id), "Group logic", logic[selected], cx)
                        .bg(theme.hover_fill()),
                    logic
                        .into_iter()
                        .enumerate()
                        .map(|(i, label)| ui::MenuItem::new(label).checked(i == selected))
                        .collect(),
                    move |index, _, cx| {
                        let _ = owner.update(cx, |s, cx| {
                            if let Some(Node {
                                kind: NodeKind::Group { all, .. },
                                ..
                            }) = s.filters.editor.as_mut().and_then(|e| e.root.find_mut(id))
                            {
                                *all = index == 0;
                                cx.notify();
                            }
                        });
                    },
                );
                body = body.child(
                    row()
                        .flex_wrap()
                        .child(mode)
                        .child(action(
                            ("filter-add", id),
                            "+ Condition",
                            false,
                            true,
                            cx,
                            move |s, w, cx| s.add_filter_node(id, false, w, cx),
                        ))
                        .child(action(
                            ("filter-nest", id),
                            "+ Nested group",
                            false,
                            true,
                            cx,
                            move |s, w, cx| s.add_filter_node(id, true, w, cx),
                        ))
                        .child(div().flex_1())
                        .children(remove),
                );
                if children.is_empty() {
                    body = body.child(label(
                        if *all {
                            "Empty AND matches all rows"
                        } else {
                            "Empty OR matches no rows"
                        },
                        cx,
                    ));
                }
                for child in children {
                    body = body.child(self.render_filter_node(child, columns, false, window, cx));
                }
            }
            NodeKind::Condition {
                column: field,
                op,
                values,
            } => {
                let weak = cx.weak_entity();
                let current = field.read(cx).value();
                let options = columns.clone();
                let names = columns.clone();
                let input = field.clone();
                let picker = ui::menu_with(
                    ("filter-columns", id),
                    ui::icon_button(
                        ("choose-column", id),
                        ui::IconName::ChevronDown,
                        "Choose filter column",
                        ui::ButtonVariant::Secondary,
                        cx,
                    )
                    .size(px(22.))
                    .p_0()
                    .debug_selector(move || format!("filter-choose-column-{id}")),
                    move || {
                        options
                            .iter()
                            .map(|name| {
                                ui::MenuItem::new(name.clone()).checked(name == current.as_ref())
                            })
                            .collect()
                    },
                    move |index, w, cx| {
                        if let Some(name) = names.get(index) {
                            input.update(cx, |field, cx| field.set_value(name.clone(), w, cx));
                        }
                    },
                );
                let mut condition = row()
                    .flex_wrap()
                    .child(
                        div().w(px(180.)).child(
                            ui::input(("filter-column", id), field, window, cx).suffix(picker),
                        ),
                    )
                    .child(ui::menu(
                        ("filter-operators", id),
                        ui::menu_button(("filter-operator", id), "Operator", OPS[*op], cx),
                        OPS.iter()
                            .enumerate()
                            .map(|(i, name)| ui::MenuItem::new(*name).checked(i == *op))
                            .collect(),
                        move |index, w, cx| {
                            let _ = weak.update(cx, |s, cx| s.change_filter_op(id, index, w, cx));
                        },
                    ));
                if !matches!(op, 8 | 9) {
                    for (index, value) in values.iter().enumerate() {
                        let input = value.input.clone();
                        condition = condition.child(
                            row()
                                .gap_1()
                                .flex_wrap()
                                .child(value.kind.menu(
                                    format!("filter-kind-{id}-{index}"),
                                    matches!(op, 10 | 11),
                                    cx,
                                    move |s, kind, cx| {
                                        if let Some(Node {
                                            kind: NodeKind::Condition { op, values, .. },
                                            ..
                                        }) = s
                                            .filters
                                            .editor
                                            .as_mut()
                                            .and_then(|e| e.root.find_mut(id))
                                            && let Some(value) = values.get_mut(index)
                                            && value.input == input
                                            && (kind != ValueKind::Null || matches!(*op, 10 | 11))
                                        {
                                            value.kind = kind;
                                            cx.notify();
                                        }
                                    },
                                ))
                                .when(value.kind != ValueKind::Null, |d| {
                                    d.child(div().w(px(180.)).child(ui::input(
                                        SharedString::from(format!("filter-value-{id}-{index}")),
                                        &value.input,
                                        window,
                                        cx,
                                    )))
                                }),
                        );
                    }
                }
                if matches!(op, 10 | 11) {
                    condition = condition
                        .child(action(
                            ("filter-list-add", id),
                            "+ Value",
                            false,
                            values.len() < 256,
                            cx,
                            move |s, w, cx| {
                                if let Some(Node {
                                    kind: NodeKind::Condition { values, .. },
                                    ..
                                }) = s.filters.editor.as_mut().and_then(|e| e.root.find_mut(id))
                                {
                                    values.push(Value::new(Cell::Text(String::new()), w, cx));
                                }
                                cx.notify();
                            },
                        ))
                        .child(action(
                            ("filter-list-remove", id),
                            "− Value",
                            false,
                            !values.is_empty(),
                            cx,
                            move |s, _, cx| {
                                if let Some(Node {
                                    kind: NodeKind::Condition { values, .. },
                                    ..
                                }) = s.filters.editor.as_mut().and_then(|e| e.root.find_mut(id))
                                {
                                    values.pop();
                                }
                                cx.notify();
                            },
                        ));
                }
                body = body.child(row().child(condition.flex_1().min_w_0()).children(remove));
            }
        }
        body.into_any_element()
    }
    pub fn render_filters(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.filters.editor.as_ref().unwrap();
        let target = editor.target.clone();
        let columns = self
            .structure
            .columns
            .iter()
            .map(|c| c.name.clone())
            .collect();
        let writable = self.loaded && self.shared.borrow().writable;
        let mut body = column()
            .p_5()
            .gap_3()
            .child(label(
                "Apply filter reloads the table. Save filter keeps a reusable copy on this device.",
                cx,
            ))
            .child(self.render_filter_node(&editor.root, &columns, true, window, cx));
        let footer = row()
            .child(div().w(px(230.)).child(ui::input(
                "saved-filter-name",
                &editor.name,
                window,
                cx,
            )))
            .child(action(
                "save-filter",
                if editor.saved.is_some() {
                    "Update filter"
                } else {
                    "Save filter"
                },
                false,
                writable,
                cx,
                |s, _, cx| s.save_filter_draft(cx),
            ))
            .child(div().flex_1())
            .child(
                action(
                    "apply-filter-tree",
                    "Apply filter",
                    true,
                    !self.busy && self.changes.is_empty() && !self.has_row_draft(),
                    cx,
                    |s, _, cx| s.apply_filter_draft(cx),
                )
                .debug_selector(|| "apply-filter-tree".into()),
            );
        for saved in self
            .state
            .saved_filters
            .iter()
            .filter(|f| f.connection_id == target.connection_id && f.table == target.table)
        {
            let id = saved.id.clone();
            let remove = id.clone();
            let selector = format!("load-filter-{id}");
            let revision = self.state_revision_cache;
            body = body.child(
                row()
                    .child(action(
                        SharedString::from(selector.clone()),
                        format!("Load: {}", saved.name),
                        false,
                        true,
                        cx,
                        move |s, w, cx| {
                            if let Some(saved) =
                                s.state.saved_filters.iter().find(|f| f.id == id).cloned()
                                && let Some(editor) = &mut s.filters.editor
                                && saved.connection_id == editor.target.connection_id
                                && saved.table == editor.target.table
                            {
                                let expr = match saved.expression {
                                    FilterExpr::And(_) | FilterExpr::Or(_) => saved.expression,
                                    other => FilterExpr::And(vec![other]),
                                };
                                editor.root = Node::from_expr(expr, &mut s.filters.next, w, cx);
                                editor.saved = Some(saved.id);
                                editor
                                    .name
                                    .update(cx, |n, cx| n.set_value(saved.name, w, cx));
                            }
                            cx.notify();
                        },
                    ).debug_selector(move || selector.clone()))
                    .child(div().flex_1())
                    .child(crate::view::remove_saved(
                        SharedString::from(format!("delete-filter-{remove}")),
                        "Delete saved filter",
                        writable,
                        cx,
                        move |s, _, cx| {
                            if !s.shared.borrow().writable {
                                return;
                            }
                            if s.shared.borrow().revision != revision {
                                s.fail("Saved filters may have changed. Reopen the filter before deleting.".into());
                                cx.notify();
                                return;
                            }
                            s.edit_state(|state| state.saved_filters.retain(|f| f.id != remove));
                            if let Some(editor) = &mut s.filters.editor
                                && editor.saved.as_ref() == Some(&remove)
                            {
                                editor.saved = None;
                            }
                            cx.notify();
                        },
                    )),
            );
        }
        if let Some(error) = &self.error {
            body = body.child(label(error.clone(), cx));
        }
        self.modal(
            "filters",
            format!("Filter · {}.{}", target.table.schema, target.table.name),
            ui::form_panel("filter-tree-scroll", body, footer, window, cx).w(px(800.)),
            cx,
        )
    }
    pub fn render_filter_toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let clean = !self.busy && !self.has_row_draft() && self.changes.is_empty();
        let t = cx.omarchy().clone();
        let predicate = self.filter_expression().as_ref().map(describe_filter);
        let columns = &self.table_result.columns;
        let hidden = self.column_layout().hidden.len();
        row()
            .px_3()
            .pb_1()
            .h(px(44.))
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(t.border)
            .child(ui::with_tooltip(
                action(
                    "nested-filters",
                    "",
                    false,
                    !self.busy && !self.has_row_draft(),
                    cx,
                    |s, w, cx| s.show_filters(w, cx),
                )
                .debug_selector(|| "nested-filters".into())
                .accessibility_label("Filter table")
                .px_1()
                .child(ui::icon(ui::IconName::ListFilter))
                .when(predicate.is_none(), |b| b.child("Filter")),
                "Filter table",
            ))
            .when_some(predicate, |d, text| {
                d.child(
                    row()
                        .gap_0()
                        .min_w_0()
                        .bg(t.hover_fill())
                        .rounded(px(6.))
                        .child(ui::with_tooltip(
                            action(
                                "edit-predicate",
                                "",
                                false,
                                !self.busy && !self.has_row_draft(),
                                cx,
                                |s, w, cx| s.show_filters(w, cx),
                            )
                            .min_w_0()
                            .px_2()
                            .text_color(t.foreground)
                            .font_family(t.mono_font.clone())
                            .accessibility_label("Edit predicate")
                            .child(div().text_size(px(12.)).truncate().child(text.clone())),
                            text,
                        ))
                        .child(crate::view::icon_action(
                            "reset-filter-tree",
                            ui::IconName::Close,
                            "Clear filter",
                            clean,
                            cx,
                            |s, _, cx| {
                                s.filters.active = None;
                                s.browse_request.filters.clear();
                                s.browse_request.offset = 0;
                                s.refresh_table(cx);
                            },
                        )),
                )
                .child(crate::view::icon_action(
                    "add-filter",
                    ui::IconName::Plus,
                    "Add condition",
                    clean,
                    cx,
                    |s, w, cx| {
                        s.show_filters(w, cx);
                        if let Some(editor) = s.filters.editor.as_ref() {
                            s.add_filter_node(editor.root.id, false, w, cx);
                        }
                    },
                ))
            })
            .when(
                !self.table_tabs.history.back.is_empty()
                    || !self.table_tabs.history.forward.is_empty(),
                |d| {
                    d.child(action(
                        "back-related-origin",
                        "← Back",
                        false,
                        clean && !self.table_tabs.history.back.is_empty(),
                        cx,
                        |s, w, cx| {
                            s.navigate_table_history(false, cx);
                            w.focus(&s.grid_focus, cx)
                        },
                    ))
                    .child(action(
                        "forward-related",
                        "Forward →",
                        false,
                        clean && !self.table_tabs.history.forward.is_empty(),
                        cx,
                        |s, w, cx| {
                            s.navigate_table_history(true, cx);
                            w.focus(&s.grid_focus, cx)
                        },
                    ))
                },
            )
            .child(div().flex_1())
            .when(!columns.is_empty(), |d| {
                d.child(
                    action(
                        "column-selector",
                        if hidden == 0 {
                            "Columns".into()
                        } else {
                            format!("Columns · {hidden} hidden")
                        },
                        false,
                        !self.busy && !self.has_row_draft(),
                        cx,
                        |s, w, cx| s.show_grid_columns(w, cx),
                    )
                    .debug_selector(|| "column-selector".into())
                    .child(ui::icon(ui::IconName::ChevronDown).size(px(12.))),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::predicate;
    use rowboat_core::{Cell, FilterExpr};
    #[test]
    fn null_operators_do_not_reuse_hidden_text_and_between_rejects_null_endpoints() {
        let null = predicate("value".into(), 8, vec![Cell::Text("stale draft".into())]).unwrap();
        assert!(matches!(null,FilterExpr::Leaf(f) if f.value==Cell::Null));
        let between = predicate("id".into(), 12, vec![Cell::Null, Cell::Text("2".into())]).unwrap();
        assert!(between.validate().is_err());
    }
    #[test]
    fn nested_applied_expression_is_an_independent_snapshot_with_typed_values() {
        let mut draft = FilterExpr::And(vec![FilterExpr::Or(vec![
            predicate("id".into(), 0, vec![Cell::Text("1".into())]).unwrap(),
            predicate(
                "blob".into(),
                10,
                vec![Cell::Binary(vec![0, 255]), Cell::Null],
            )
            .unwrap(),
        ])]);
        let active = draft.clone();
        let original = serde_json::to_value(&active).unwrap();
        if let FilterExpr::And(children) = &mut draft {
            children.clear();
        }
        assert_eq!(serde_json::to_value(&active).unwrap(), original);
        assert_ne!(serde_json::to_value(&draft).unwrap(), original);
        active.validate().unwrap();
    }
}
