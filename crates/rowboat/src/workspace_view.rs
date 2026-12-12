//! Durable view descriptions. Keep the wire types separate from live grids:
//! no cells, predicates, scroll anchors, query parameters or execution proofs.
use super::{TabBuffer, WorkspaceBuffer};
use crate::{
    app::{Event, Page, TablePage, Workbench},
    grid_ui::{GridState, record_inspector::RecordDock},
    view::{action, column, label},
};
use anyhow::{Result, ensure};
use gpui_kit::{base::ResizableState, prelude::*, *};
use rowboat_core::{Engine, NamespaceCatalog, Structure, TableRef};
use rowboat_services::query_library::SqlDocument;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WorkspaceView {
    pub tables: Vec<TableView>,
    pub selected: usize,
    pub on_table: bool,
    pub preview: Option<usize>,
    cursors: BTreeMap<usize, usize>,
    panes: PaneSizes,
    query_inspector: Option<Inspector>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PaneSizes {
    pub sidebar: Option<u16>,
    pub editor: Option<u16>,
    pub split: Option<u16>,
    pub inspector_width: Option<u16>,
    pub inspector_height: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Inspector {
    pub bottom: bool,
    pub open: bool,
}
impl Inspector {
    pub fn capture(grid: &GridState) -> Option<Self> {
        grid.record.as_ref().map(|r| Self {
            bottom: r.dock == RecordDock::Bottom,
            open: r.open,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FilterRef {
    None,
    Saved(String),
    Omitted,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TableView {
    pub target: String,
    pub table: TableRef,
    pub kind: Option<String>,
    pub structure: bool,
    pub column_count: usize,
    pub shape: String,
    pub widths: Vec<u16>,
    pub auto_last: bool,
    pub hidden: Vec<usize>,
    pub freeze: bool,
    pub order: Vec<(String, bool)>,
    pub filter: FilterRef,
    pub inspector: Option<Inspector>,
}
impl TableView {
    pub fn page(&self) -> TablePage {
        if self.structure {
            TablePage::Structure
        } else {
            TablePage::Content
        }
    }
}

impl WorkspaceView {
    pub(super) fn validate(&self, layout: &WorkspaceBuffer, tabs: &[TabBuffer]) -> Result<()> {
        let n = self.tables.len();
        ensure!(
            n <= crate::relationships_ui::MAX_TABS
                && self.selected < n.max(1)
                && self.preview.is_none_or(|i| i < n)
                && (!self.on_table || n > 0)
                && (n == 0 || layout.connection_id.is_some()),
            "Invalid recovered table strip"
        );
        for view in &self.tables {
            ensure!(
                view.target.len() == 64
                    && view.target.bytes().all(|b| b.is_ascii_hexdigit())
                    && !view.table.name.is_empty()
                    && !view.table.schema.is_empty()
                    && view.shape.len() == 64
                    && view.shape.bytes().all(|b| b.is_ascii_hexdigit())
                    && (view.widths.is_empty() || view.widths.len() == view.column_count)
                    && view.widths.iter().all(|w| (64..=800).contains(w))
                    && view.hidden.iter().all(|&i| i < view.column_count),
                "Invalid recovered table layout"
            );
        }
        for id in self.cursors.keys() {
            ensure!(
                tabs.iter()
                    .any(|t| t.id == *id && t.connection_id == layout.connection_id),
                "Recovered cursor belongs to another workspace"
            );
        }
        Ok(())
    }
}

/// Closed tabs are short-lived undo, never a second disk archive of discarded SQL.
enum Closed {
    Sql {
        title: String,
        sql: String,
        cursor: usize,
        binding: Option<SqlDocument>,
    },
    Table(TableView),
}
struct Entry {
    owner: Option<String>,
    index: usize,
    bytes: usize,
    tab: Closed,
}
#[derive(Default)]
pub(crate) struct ViewMemory {
    pub file_id: Option<(u64, u64)>,
    pub panes: PaneSizes,
    pub resizing: Option<(RecordDock, Pixels, Pixels)>,
    closed: VecDeque<Entry>,
}
impl ViewMemory {
    fn push(&mut self, entry: Entry) {
        const BUDGET: usize = 8 * 1024 * 1024;
        if entry.bytes > BUDGET {
            return;
        }
        self.closed.push_back(entry);
        while self.closed.len() > 24 || self.closed.iter().map(|e| e.bytes).sum::<usize>() > BUDGET
        {
            self.closed.pop_front();
        }
    }
}

pub(crate) struct TableCheck {
    view: TableView,
    reset: bool,
    result: Result<(NamespaceCatalog, Structure), String>,
}
fn first_size(split: &Entity<ResizableState>, cx: &App) -> Option<u16> {
    split
        .read(cx)
        .sizes()
        .first()
        .map(|p| f32::from(*p).round() as u16)
        .filter(|&n| n > 0)
}

impl Workbench {
    pub(crate) fn view_target(&self) -> Option<String> {
        let profile = self.profile.as_ref()?;
        if self.owner.as_ref() != Some(&profile.id) {
            return None;
        }
        rowboat_services::workspace_target(profile, self.view_memory.file_id).ok()
    }

    pub(super) fn workspace_view(&self, cx: &App) -> WorkspaceView {
        let mut panes = self.view_memory.panes.clone();
        panes.sidebar = first_size(&self.sidebar_split, cx).or(panes.sidebar);
        panes.editor = first_size(&self.editor_split, cx).or(panes.editor);
        let sizes = self.split_layout.read(cx).sizes();
        if let [left, right] = sizes.as_slice() {
            let total = f32::from(*left + *right);
            if total > 0. {
                panes.split = Some((f32::from(*left) / total * 1000.).round() as u16);
            }
        }
        let tables = self.saved_tables();
        let has_tables = !tables.is_empty();
        WorkspaceView {
            panes,
            tables,
            on_table: has_tables && self.page == Page::Table,
            selected: if has_tables { self.table_tabs.index } else { 0 },
            preview: self.table_tabs.preview.filter(|_| has_tables),
            cursors: self
                .tabs
                .iter()
                .map(|t| (t.id, t.editor.read(cx).cursor()))
                .collect(),
            query_inspector: (self.page == Page::Query)
                .then(|| Inspector::capture(&self.grid))
                .flatten(),
        }
    }
    pub(super) fn restore_workspace_view(
        &mut self,
        view: WorkspaceView,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for tab in &self.tabs {
            if let Some(&cursor) = view.cursors.get(&tab.id) {
                tab.editor.update(cx, |e, cx| {
                    let text = e.value();
                    let position = text.floor_char_boundary(cursor.min(text.len()));
                    e.set_selected_range(position..position, cx);
                });
            }
        }
        self.view_memory.panes = view.panes;
        self.install_saved_tables(view.tables, view.selected, view.preview);
        if view.on_table && self.startup.sql.is_none() && self.table_tabs.pending.is_some() {
            self.page = Page::Table;
            self.database_destination = true;
        } else if let Some(inspector) = view.query_inspector {
            self.restore_inspector(inspector, w, cx);
        }
    }
    pub(crate) fn remember_closed_query(&mut self, id: usize, cx: &App) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        let t = &self.tabs[index];
        let editor = t.editor.read(cx);
        let sql = editor.value();
        let binding = self.library.documents.get(&id).cloned();
        let bytes = sql.len() + t.title.len() + serde_json::to_vec(&binding).map_or(0, |v| v.len());
        self.view_memory.push(Entry {
            owner: t.connection_id.clone(),
            index,
            bytes,
            tab: Closed::Sql {
                title: t.title.clone(),
                sql: sql.to_string(),
                cursor: editor.cursor(),
                binding,
            },
        });
    }
    pub(crate) fn remember_closed_table(&mut self) {
        if let Some(view) = self.active_table_view() {
            self.view_memory.push(Entry {
                owner: self.owner.clone(),
                index: self.table_tabs.index,
                bytes: serde_json::to_vec(&view).map_or(usize::MAX, |v| v.len()),
                tab: Closed::Table(view),
            });
        }
    }
    pub(crate) fn can_reopen_tab(&self) -> bool {
        self.session_ready
            && !self.busy
            && !self.close_requested
            && !self.library.file_pending
            && !self.has_row_draft()
            && self.changes.is_empty()
            && !self.shared.borrow().shell_modal_open
            && self
                .view_memory
                .closed
                .back()
                .is_some_and(|e| e.owner == self.owner)
    }
    pub(crate) fn reopen_tab(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.can_reopen_tab() || self.modal_open() || !self.can_leave() {
            return;
        }
        let entry = self.view_memory.closed.pop_back().unwrap();
        match entry.tab {
            Closed::Sql {
                title,
                sql,
                cursor,
                binding,
            } => {
                let len = self.tabs.len();
                self.new_query(Some(sql), w, cx);
                if self.tabs.len() == len {
                    return;
                }
                let mut tab = self.tabs.pop().unwrap();
                tab.title = title;
                tab.editor
                    .update(cx, |e, cx| e.set_selected_range(cursor..cursor, cx));
                if let Some(doc) = binding {
                    self.library.documents.insert(tab.id, doc);
                }
                self.active_tab = entry.index.min(len);
                self.tabs.insert(self.active_tab, tab);
                self.reconcile_panes();
            }
            Closed::Table(view) => {
                if !self.reopen_saved_table(view.clone(), entry.index, cx) {
                    self.view_memory.closed.push_back(Entry {
                        tab: Closed::Table(view),
                        ..entry
                    });
                } else {
                    w.focus(&self.grid_focus, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn resume_saved_table(&mut self, cx: &mut Context<Self>) {
        if self.table_tabs.problem.is_none() {
            self.check_saved_table(false, cx);
        }
        cx.notify();
    }
    fn check_saved_table(&mut self, reset: bool, cx: &mut Context<Self>) {
        let (Some(view), Some(db)) = (self.table_tabs.pending.clone(), self.database.clone())
        else {
            return;
        };
        if self.busy
            || self.close_requested
            || self.page != Page::Table
            || !self.changes.is_empty()
            || self.has_row_draft()
        {
            return;
        }
        let problem = if self.view_target().as_ref() != Some(&view.target) {
            Some(
                "This connection now points to a different target. Close this tab or reconnect to the original database.",
            )
        } else if !self.namespace.known || !self.transaction_known || self.transaction {
            Some("Restoring a table requires a verified, idle connection.")
        } else if db.engine() == Engine::Sqlite && view.table.schema != "main" {
            Some(
                "Temporary and attached SQLite databases belong to the previous session. Open the object from Explorer.",
            )
        } else {
            None
        };
        if let Some(message) = problem {
            self.table_tabs.problem = Some((message.into(), false));
            cx.notify();
            return;
        }
        self.table_tabs.problem = None;
        self.busy = true;
        self.status = format!("Checking {}.{}…", view.table.schema, view.table.name);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = async {
                let catalog = db.namespace_catalog(Some(&view.table.schema)).await?;
                let mut found = catalog
                    .tables
                    .iter()
                    .filter(|info| info.table == view.table);
                ensure!(
                    found.next().is_some() && found.next().is_none(),
                    "This table is missing or no longer accessible."
                );
                let structure = db.structure(&view.table).await?;
                ensure!(!structure.columns.is_empty(), "No accessible columns");
                Ok::<_, anyhow::Error>((catalog, structure))
            }
            .await
            .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::TableChecked(Box::new(TableCheck {
                view,
                reset,
                result,
            })));
        });
        cx.notify();
    }
    pub(crate) fn finish_table_check(
        &mut self,
        check: TableCheck,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        self.set_document_status("Table restoration paused".into());
        let mut view = check.view;
        if self.table_tabs.pending.as_ref() != Some(&view)
            || self.page != Page::Table
            || self.close_requested
        {
            return;
        }
        let (catalog, structure) = match check.result {
            Ok(pair) => pair,
            Err(e) => {
                self.table_tabs.problem = Some((e, false));
                return;
            }
        };
        if self.view_target().as_ref() != Some(&view.target)
            || self
                .profile
                .as_ref()
                .is_none_or(|p| p.database != catalog.database)
            || self.database.is_none()
            || self.transaction
            || !self.transaction_known
            || !self.namespace.known
        {
            self.table_tabs.problem = Some((
                "The database context changed. Reconnect and try again.".into(),
                false,
            ));
            return;
        }
        let info = catalog
            .tables
            .iter()
            .find(|t| t.table == view.table)
            .unwrap();
        let changed = view.column_count != structure.columns.len()
            || view.shape != rowboat_services::workspace_columns(&structure.columns)
            || view.kind.as_ref().is_some_and(|k| k != &info.kind)
            || view
                .order
                .iter()
                .any(|(name, _)| !structure.columns.iter().any(|c| &c.name == name));
        let filter = match &view.filter {
            FilterRef::Saved(id) => self
                .saved_table_filter(id, &view.table)
                .map(|f| f.expression.clone()),
            _ => None,
        };
        if !check.reset {
            let why = if changed {
                Some(
                    "The table definition changed. Open the current table with default columns and no filter?",
                )
            } else if view.filter == FilterRef::Omitted {
                Some(
                    "The previous filter was temporary. Its values were not saved. Open without a filter?",
                )
            } else if view.filter != FilterRef::None && filter.is_none() {
                Some("The saved filter is unavailable for this table. Open without a filter?")
            } else {
                None
            };
            if let Some(message) = why {
                self.table_tabs.problem = Some((message.into(), true));
                return;
            }
        }
        if changed {
            view.widths.clear();
            view.hidden.clear();
            view.freeze = false;
            view.order.clear();
        }
        if check.reset {
            view.filter = FilterRef::None;
        }
        if self.namespace.discovery == crate::namespace_ui::Discovery::Pending
            || self.namespace_behavior() == rowboat_core::NamespaceBehavior::Schemas
                && self.namespace_scope() != Some(&view.table.schema)
        {
            let tabs = std::mem::take(&mut self.table_tabs);
            self.accept_namespace(catalog, Some(view.table.schema.clone()), cx);
            self.table_tabs = tabs;
        }
        self.install_checked_view(
            view,
            if check.reset { None } else { filter },
            structure,
            w,
            cx,
        );
    }

    pub(crate) fn render_saved_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let tabs = &self.table_tabs;
        let saved = tabs.pending.as_ref().unwrap();
        let offline = self.database.is_none();
        let reset = tabs.problem.as_ref().is_some_and(|(_, reset)| *reset);
        let mut details = Vec::new();
        if let FilterRef::Saved(id) = &saved.filter {
            let name = self
                .saved_table_filter(id, &saved.table)
                .map_or("Unavailable", |f| f.name.as_str());
            details.push(format!("Filter: {name}"));
        } else if saved.filter == FilterRef::Omitted {
            details.push("Temporary filter not saved".into());
        }
        if let Some((first, ascending)) = saved.order.first() {
            let extra = saved.order.len() - 1;
            let suffix = if extra > 0 {
                format!(" +{extra}")
            } else {
                String::new()
            };
            details.push(format!(
                "{} {}{suffix}",
                first,
                if *ascending { "↑" } else { "↓" }
            ));
        }
        if !saved.hidden.is_empty() {
            details.push(format!("{} hidden", saved.hidden.len()));
        }
        if saved.freeze {
            details.push("Frozen keys".to_owned());
        }
        let message = if self.busy {
            self.status.as_str()
        } else if offline {
            "Offline · Connect to verify this table and load fresh data."
        } else {
            tabs.problem
                .as_ref()
                .map_or("Verify this table before loading data.", |(msg, _)| msg)
        };
        column()
            .size_full()
            .items_center()
            .justify_center()
            .p_4()
            .child(
                column()
                    .w_full()
                    .max_w(px(440.))
                    .gap_3()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "{}.{} · {}",
                        saved.table.schema,
                        saved.table.name,
                        if saved.structure { "Structure" } else { "Data" }
                    )))
                    .when(!details.is_empty(), |d| {
                        d.child(label(details.join("  ·  "), cx).truncate())
                    })
                    .child(label(message.to_owned(), cx))
                    .child(
                        div().child(
                            action(
                                "resume-table",
                                if offline {
                                    "Connect workspace"
                                } else if reset {
                                    "Open without filter"
                                } else {
                                    "Check again"
                                },
                                true,
                                !self.busy,
                                cx,
                                move |s, w, cx| {
                                    if offline {
                                        s.connect_workspace(w, cx);
                                    } else {
                                        s.check_saved_table(reset, cx);
                                    }
                                },
                            )
                            .debug_selector(|| "resume-table".into()),
                        ),
                    ),
            )
            .into_any_element()
    }
}
