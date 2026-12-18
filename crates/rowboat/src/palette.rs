//! Quick Open finds destinations; Command Palette dispatches explicit actions.
//! Typing searches local metadata only. All selections are revalidated when accepted.
use crate::ui::{self, ActiveTheme, IconName as I};
use crate::{
    app::{Page, TablePage, Workbench},
    view::{action, column, key_hint, label, row},
    workspace_model::Route,
};
use gpui_kit::{prelude::*, *};
use rowboat_core::TableRef;

#[path = "palette/commands.rs"]
mod commands;
pub use commands::Command;

const MAX_MATCHES: usize = 80;

// Shared by the main window and satellites, never serialized to profile storage.
#[derive(Default)]
pub struct SharedPalette {
    pub workspaces: Vec<WorkspaceEntry>,
    recent: Vec<Command>,
}

pub struct WorkspaceEntry {
    pub id: u64,
    pub name: String,
    pub status: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Quick,
    Commands,
    Workspaces,
    Tables,
    Columns,
    Export,
    Themes,
}
impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Quick => "Quick Open",
            Self::Commands => "Commands",
            Self::Workspaces => "Switch workspace",
            Self::Tables => "Open table",
            Self::Columns => "Columns",
            Self::Export => "Export results",
            Self::Themes => "Change theme",
        }
    }
    fn placeholder(self) -> &'static str {
        match self {
            Self::Quick => "Find a table, tab, query or connection…",
            Self::Commands => "Search commands…",
            Self::Workspaces => "Find an open workspace…",
            Self::Tables => "Find schema.table or view…",
            Self::Columns => "Jump to a field, hide, freeze, clear sort…",
            Self::Export => "Choose rows or a file format…",
            Self::Themes => "Find a theme to preview…",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Command(Command),
    Tab(usize),
    Table(TableRef),
    Column(usize, String, bool),
    Freeze,
    ShowAll,
    ClearOrder,
    Favorite(String),
    Connection(String),
    WindowConnection(String),
    Snippet(String),
    Workspace(u64),
    Theme(usize),
}
impl Target {
    fn icon(&self) -> I {
        match self {
            Self::Command(c) => c.icon(),
            Self::Table(_) | Self::Column(..) | Self::Freeze | Self::ShowAll | Self::ClearOrder => {
                I::Table
            }
            Self::Tab(_) => I::Code,
            Self::Favorite(_) => I::Bookmark,
            Self::Connection(_) => I::Database,
            Self::WindowConnection(_) => I::ArrowUpRight,
            Self::Snippet(_) => I::FileCode,
            Self::Workspace(_) => I::Layers,
            Self::Theme(_) => I::Palette,
        }
    }
}

#[derive(Clone)]
pub struct Item {
    pub target: Target,
    pub title: String,
    pub detail: String,
    pub enabled: bool,
}
impl Item {
    fn new(
        target: Target,
        title: impl Into<String>,
        detail: impl Into<String>,
        reason: Option<&str>,
    ) -> Self {
        Self {
            target,
            title: title.into(),
            detail: reason.map_or_else(|| detail.into(), str::to_owned),
            enabled: reason.is_none(),
        }
    }
}
#[derive(Default)]
pub struct Cursor {
    pub index: usize,
}
impl Cursor {
    pub fn step(&mut self, items: &[Item], forward: bool) {
        if items.is_empty() {
            self.index = 0;
            return;
        }
        let len = items.len();
        self.index = self.index.min(len - 1);
        for _ in 0..len {
            self.index = if forward {
                (self.index + 1) % len
            } else {
                (self.index + len - 1) % len
            };
            if items[self.index].enabled {
                return;
            }
        }
    }
}
#[derive(Default)]
pub struct PaletteState {
    pub cursor: Cursor,
    pub route: Option<Route>,
    pub scroll: ScrollHandle,
    mode: Mode,
    parent: Option<(Command, String)>,
    host_epoch: u64,
    selected: Option<Target>,
    source: Option<SqlSource>,
    origin: Option<crate::staging::GridOrigin>,
    recent_tables: Vec<TableRef>,
    pub(crate) relations: RelationIndex,
    return_focus: Option<ReturnFocus>,
}
#[derive(Default)]
pub(crate) struct RelationIndex {
    route: Option<Route>,
    pending: Option<uuid::Uuid>,
    extra: Vec<rowboat_core::TableInfo>,
    partial: bool,
}
// A palette can outlive a refresh or a change of host. Bind SQL actions to
// the original pane, text and selection; Rope clones share their storage.
#[derive(PartialEq)]
struct SqlSource {
    tab: usize,
    text: gpui_kit::base::input::Rope,
    selection: std::ops::Range<usize>,
    parameters: gpui_kit::base::input::Rope,
}
impl SqlSource {
    fn capture(s: &Workbench, cx: &App) -> Option<Self> {
        if s.page != Page::Query || s.query_edit.review {
            return None;
        }
        let tab = &s.tabs[s.active_tab];
        let editor = tab.editor.read(cx);
        Some(Self {
            tab: tab.id,
            text: editor.text().clone(),
            selection: editor.selected_range(),
            parameters: tab.parameters.read(cx).text().clone(),
        })
    }
}
struct ReturnFocus {
    handle: FocusHandle,
    route: Route,
    host_epoch: u64,
    page: Page,
    table_page: crate::app::TablePage,
    tab: usize,
}

#[path = "palette/search.rs"]
mod search;
use search::search;

impl Workbench {
    fn load_relation_index(&mut self) {
        let Some(db) = self.database.clone() else {
            return;
        };
        if self.palette.relations.route == Some(self.tx.route) && !self.palette.relations.partial {
            return;
        }
        if self.busy || !self.namespace.known || self.transaction || !self.transaction_known {
            return;
        }
        let request = uuid::Uuid::new_v4();
        self.palette.relations = RelationIndex {
            route: Some(self.tx.route),
            pending: Some(request),
            ..Default::default()
        };
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = db.search_relations().await.map_err(|e| e.to_string());
            let _ = tx.send(crate::app::Event::RelationIndex { request, result });
        });
    }
    pub(crate) fn receive_relation_index(
        &mut self,
        request: uuid::Uuid,
        result: Result<Vec<rowboat_core::TableInfo>, String>,
        cx: &mut Context<Self>,
    ) {
        let index = &mut self.palette.relations;
        if index.pending != Some(request) || index.route != Some(self.tx.route) {
            return;
        }
        index.pending = None;
        index.partial = result.is_err();
        let loaded: std::collections::HashSet<_> = self
            .catalog
            .iter()
            .map(|t| (&t.table.schema, &t.table.name))
            .collect();
        index.extra = result
            .unwrap_or_default()
            .into_iter()
            .filter(|t| !loaded.contains(&(&t.table.schema, &t.table.name)))
            .collect();
        if self.quick_open && matches!(self.palette.mode, Mode::Quick | Mode::Tables) {
            let items = self.palette_items(cx);
            if let Some(i) = items
                .iter()
                .position(|i| Some(&i.target) == self.palette.selected.as_ref())
            {
                self.select_palette_item(&items, i);
            } else if self.palette.selected.is_none() {
                self.reset_palette_cursor(cx);
            }
            cx.notify();
        }
    }
    fn table_items(&self, reason: Option<&str>) -> Vec<Item> {
        let mut rows = self
            .catalog
            .iter()
            .chain(self.palette.relations.extra.iter().filter(|_| {
                self.palette.relations.route == Some(self.tx.route) && self.namespace.known
            }))
            .map(|t| {
                let kind = if self.namespace_behavior()
                    == rowboat_core::NamespaceBehavior::Databases
                    && Some(t.table.schema.as_str()) != self.namespace_scope()
                {
                    "Other database · qualified"
                } else if crate::namespace_ui::is_view(t) {
                    "View"
                } else {
                    "Table"
                };
                Item::new(
                    Target::Table(t.table.clone()),
                    format!("{}.{}", t.table.schema, t.table.name),
                    kind,
                    reason,
                )
            })
            .collect::<Vec<_>>();
        if !self.palette.recent_tables.is_empty() {
            rows.sort_by_key(|item| {
                self.palette
                    .recent_tables
                    .iter()
                    .position(|t| matches!(&item.target, Target::Table(table) if t == table))
                    .unwrap_or(usize::MAX)
            });
        }
        rows
    }

    fn open_palette_table(&mut self, table: TableRef, preview: bool, cx: &mut Context<Self>) {
        self.open_table_as(table.clone(), preview, cx);
        if self.table.as_ref() != Some(&table) {
            return;
        }
        self.palette.recent_tables.retain(|t| t != &table);
        self.palette.recent_tables.insert(0, table.clone());
        self.palette.recent_tables.truncate(8);
        // Follow the picked object when visible without discarding the
        // user's Explorer filter or expanding unrelated groups.
        if let Some(index) = self.explorer_items(cx).iter().position(|item| {
            matches!(item, crate::namespace_ui::ExplorerItem::Relation(info) if info.table == table)
        }) {
            self.explorer_cursor = index;
            self.explorer_page = index / crate::namespace_ui::EXPLORER_PAGE_SIZE;
            self.explorer_reveal = true;
        }
    }
    fn navigation_blocker(&self) -> Option<&'static str> {
        if self.busy {
            Some("Operation in progress")
        } else if !self.changes.is_empty() {
            Some("Review staged edits first")
        } else {
            None
        }
    }
    fn quick_items(&self, empty: bool) -> Vec<Item> {
        let mut items = Vec::new();
        let reason = self.navigation_blocker();
        let active = &self.tabs[self.active_tab];
        items.extend(
            self.tabs
                .iter()
                .filter(|tab| tab.connection_id == active.connection_id)
                .enumerate()
                .map(|(index, tab)| {
                    let detail = if tab.id == active.id && self.page == Page::Query {
                        format!("SQL tab {} · Current", index + 1)
                    } else {
                        format!("SQL tab {}", index + 1)
                    };
                    Item::new(Target::Tab(tab.id), &tab.title, detail, None)
                }),
        );
        let shared = self.shared.borrow();
        items.extend(shared.state.connections.iter().map(|p| {
            Item::new(
                Target::Connection(p.id.clone()),
                &p.name,
                format!(
                    "Connection · {:?} · {}",
                    p.engine,
                    crate::profiles_ui::connection_target(p).compact
                ),
                None,
            )
        }));
        items.extend(shared.state.snippets.iter().map(|s| {
            let folder = shared
                .state
                .query_metadata
                .get(&s.id)
                .map_or("", |m| m.folder.as_str());
            let detail = if folder.is_empty() {
                "Saved query".to_owned()
            } else {
                format!("Saved query · {folder}")
            };
            Item::new(Target::Favorite(s.id.clone()), &s.name, detail, reason)
        }));
        items.extend(self.table_items(reason));
        items.extend(shared.state.snippet_templates.iter().map(|t| {
            Item::new(
                Target::Snippet(t.id.clone()),
                format!("{} · {}", t.name, t.trigger),
                "Snippet",
                (self.busy || self.page != Page::Query).then_some("Open an idle SQL editor"),
            )
        }));
        if !empty {
            items.extend(shared.state.connections.iter().map(|p| {
                Item::new(
                    Target::WindowConnection(p.id.clone()),
                    format!("Open window: {}", p.name),
                    "Focus or open workspace",
                    (!self.loaded).then_some("Loading connections"),
                )
            }));
        }
        items
    }

    pub(crate) fn show_grid_columns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.grid_is_rendered() && !self.busy && !self.results_read_only() {
            self.open_palette(Mode::Columns, window, cx);
        }
    }
    fn column_items(&self) -> Vec<Item> {
        if self.busy || !self.grid_is_rendered() || self.results_read_only() {
            return Vec::new();
        }
        let Some(result) = self.current_result() else {
            return Vec::new();
        };
        let layout = self.column_layout();
        let mut items = vec![];
        if (0..result.columns.len()).any(|i| self.key_column(i)) {
            items.push(Item::new(
                Target::Freeze,
                if layout.freeze {
                    "Unfreeze primary keys"
                } else {
                    "Freeze primary keys"
                },
                "Keep keys visible",
                None,
            ));
        }
        if !layout.hidden.is_empty() {
            items.push(Item::new(
                Target::ShowAll,
                "Show all columns",
                format!("{} hidden", layout.hidden.len()),
                None,
            ));
        }
        if (self.page == Page::Query && self.query_sort().is_some())
            || (self.page == Page::Table && self.browse_request.sort.is_some())
        {
            items.push(Item::new(
                Target::ClearOrder,
                "Clear sorting",
                if self.page == Page::Table {
                    "Server · primary key order"
                } else {
                    "Local · original result order"
                },
                None,
            ));
        }
        for (i, col) in result.columns.iter().enumerate() {
            let hidden = layout.hidden.contains(&i);
            items.push(Item::new(
                Target::Column(i, col.name.clone(), false),
                col.name.clone(),
                format!(
                    "#{} · {} · {}",
                    i + 1,
                    col.data_type,
                    if hidden { "Show and jump" } else { "Jump" }
                ),
                None,
            ));
            if !hidden {
                items.push(Item::new(
                    Target::Column(i, col.name.clone(), true),
                    format!("Hide {}", col.name),
                    format!("Column {}", i + 1),
                    (layout.hidden.len() + 1 >= result.columns.len())
                        .then_some("Keep one visible column"),
                ));
            }
        }
        items
    }
    pub fn palette_items(&self, cx: &App) -> Vec<Item> {
        use crate::chrome_ui::Command as M;
        let filter = self.quick_filter.read(cx).value();
        let empty = filter.trim().is_empty();
        let items = match self.palette.mode {
            Mode::Quick => self.quick_items(empty),
            Mode::Commands => self.command_items(empty, cx),
            Mode::Tables => self.table_items(self.navigation_blocker()),
            Mode::Columns => self.column_items(),
            Mode::Workspaces => self
                .shared
                .borrow()
                .palette
                .workspaces
                .iter()
                .map(|entry| {
                    let current = entry.id == self.workspace_id;
                    let detail = if entry.status.is_empty() {
                        "Open workspace"
                    } else {
                        entry.status.as_str()
                    };
                    Item::new(
                        Target::Workspace(entry.id),
                        &entry.name,
                        detail,
                        current.then_some("Current workspace"),
                    )
                })
                .collect(),
            Mode::Themes => {
                let shared = self.shared.borrow();
                crate::preferences_ui::theme_choices()
                    .into_iter()
                    .enumerate()
                    .map(|(index, choice)| {
                        let detail = if choice.value.as_ref() == shared.state.preferences.theme {
                            "Current theme"
                        } else {
                            "Preview"
                        };
                        let name = if choice.value.as_ref() == "system" {
                            "Follow system appearance".to_owned()
                        } else {
                            choice.label.to_string()
                        };
                        Item::new(Target::Theme(index), name, detail, None)
                    })
                    .collect()
            }
            Mode::Export => [
                (M::Csv, "CSV"),
                (M::Json, "JSON"),
                (M::Sql, "SQL inserts"),
                (M::ExportSelection, "Selection"),
                (M::ExportMatching, "All matching"),
                (
                    M::StreamCsv,
                    if self.page == Page::Table {
                        "Entire table"
                    } else {
                        "Rerun SELECT"
                    },
                ),
            ]
            .into_iter()
            .map(|(command, name)| {
                let available = self.grid_is_rendered() && self.command_available(command, cx);
                let reason =
                    if matches!(command, M::Sql | M::ExportMatching) && self.page != Page::Table {
                        "Open a table"
                    } else if command == M::ExportSelection {
                        "Select grid cells"
                    } else if !self.changes.is_empty() {
                        "Review staged edits first"
                    } else {
                        "Show a live result"
                    };
                Item::new(
                    Target::Command(Command::Menu(command)),
                    name,
                    match command {
                        M::ExportSelection => "Displayed values",
                        M::ExportMatching => "Run with filters and sort",
                        M::StreamCsv => "Run read-only SQL",
                        _ => "Loaded rows",
                    },
                    (!available).then_some(reason),
                )
            })
            .collect(),
        };
        let shared = self.shared.borrow();
        let saved = if self.palette.mode == Mode::Quick {
            shared.state.snippets.as_slice()
        } else {
            &[]
        };
        search(items, &filter, saved)
    }

    pub fn show_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(Mode::Quick, window, cx);
    }
    pub fn show_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(Mode::Commands, window, cx);
    }
    fn open_palette(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        if self.library.file_pending
            || self.other_modal_open()
            || self.has_row_draft()
            || self.close_requested
            || self.shared.borrow().shell_modal_open
        {
            return;
        }
        if !self.quick_open {
            self.palette.return_focus = window.focused(cx).map(|handle| ReturnFocus {
                handle,
                route: self.tx.route,
                host_epoch: self.host_epoch,
                page: self.page,
                table_page: self.table_page,
                tab: self.tabs[self.active_tab].id,
            });
        }
        self.dismiss_completions(cx);
        self.quick_open = true;
        self.palette.route = Some(self.tx.route);
        self.palette.host_epoch = self.host_epoch;
        self.palette.source = SqlSource::capture(self, cx);
        self.palette.origin = self.current_origin();
        self.palette.parent = None;
        self.set_palette_mode(mode, "", window, cx);
    }

    fn set_palette_mode(
        &mut self,
        mode: Mode,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(mode, Mode::Quick | Mode::Tables) {
            self.load_relation_index();
        }
        self.palette.mode = mode;
        self.quick_filter.update(cx, |input, cx| {
            input.set_placeholder(mode.placeholder(), window, cx);
            input.set_value(query.to_owned(), window, cx);
            input.focus(window, cx);
        });
        self.reset_palette_cursor(cx);
        cx.notify();
    }

    pub(crate) fn palette_filter_changed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.quick_filter.read(cx).value();
        if self.palette.mode == Mode::Quick
            && let Some(query) = text.strip_prefix('>')
        {
            self.set_palette_mode(Mode::Commands, query.trim_start(), w, cx);
            return;
        }
        self.reset_palette_cursor(cx);
    }

    fn reset_palette_cursor(&mut self, cx: &App) {
        let items = self.palette_items(cx);
        // Never fall through an unavailable search hit to a different action
        // (e.g. "export" on an empty grid mustn't export connections).
        let index = if self.quick_filter.read(cx).value().trim().is_empty() {
            items.iter().position(|i| i.enabled).unwrap_or(0)
        } else {
            0
        };
        self.palette.scroll.set_offset(Default::default());
        self.select_palette_item(&items, index);
    }

    fn select_palette_item(&mut self, items: &[Item], index: usize) {
        self.palette.cursor.index = index;
        self.palette.selected = items
            .get(index)
            .filter(|i| i.enabled)
            .map(|i| i.target.clone());
        self.palette.scroll.scroll_to_item(index);
    }

    fn palette_edge(&mut self, last: bool, cx: &mut Context<Self>) {
        let items = self.palette_items(cx);
        let index = if last {
            items.iter().rposition(|i| i.enabled)
        } else {
            items.iter().position(|i| i.enabled)
        };
        self.select_palette_item(&items, index.unwrap_or(0));
        cx.notify();
    }
    /// Cancellation restores the initiator. Executing a command deliberately
    /// does not use this path: the command owns its destination focus.
    pub fn dismiss_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.quick_open {
            return false;
        }
        if let Some((command, query)) = self.palette.parent.take() {
            self.set_palette_mode(Mode::Commands, &query, window, cx);
            let items = self.palette_items(cx);
            if let Some(index) = items
                .iter()
                .position(|i| i.target == Target::Command(command))
            {
                self.select_palette_item(&items, index);
            }
            return true;
        }
        self.quick_open = false;
        self.palette.source = None;
        let target = self.palette.return_focus.take().filter(|saved| {
            saved.route == self.tx.route
                && saved.host_epoch == self.host_epoch
                && saved.page == self.page
                && saved.table_page == self.table_page
                && saved.tab == self.tabs[self.active_tab].id
                && self.focus.contains(&saved.handle, window)
                && !self.modal_focus.contains(&saved.handle, window)
                && (saved.handle != self.grid_focus || self.grid_is_rendered())
        });
        window.focus(
            target.as_ref().map_or(&self.focus, |saved| &saved.handle),
            cx,
        );
        self.repair_keyboard_focus(window, cx);
        cx.notify();
        true
    }
    pub fn accept_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.quick_open {
            return;
        }
        // Revalidate the highlighted identity, never a freshly populated row
        // at the same index (e.g. after closing a workspace in another window).
        if let Some(target) = self.palette.selected.clone() {
            self.dispatch_palette(target, false, window, cx);
        }
    }

    fn dispatch_palette(
        &mut self,
        target: Target,
        preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.quick_open {
            return;
        }
        let changed_source = matches!(target, Target::Command(c) if c.uses_editor_source())
            && self.palette.source != SqlSource::capture(self, cx);
        if self.palette.route != Some(self.tx.route)
            || self.palette.host_epoch != self.host_epoch
            || self.palette.origin != self.current_origin()
            || changed_source
        {
            self.quick_open = false;
            self.palette.source = None;
            self.palette.return_focus = None;
            self.status = "Workspace or source changed; reopen the palette.".into();
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        if self.library.file_pending
            || self.close_requested
            || self.has_row_draft()
            || self.other_modal_open()
            || self.shared.borrow().shell_modal_open
            || !self
                .palette_items(cx)
                .iter()
                .any(|item| item.target == target && item.enabled)
        {
            return;
        }
        if let Target::Command(command) = target
            && let Some(mode) = command.picker()
        {
            self.palette.parent = Some((command, self.quick_filter.read(cx).value().to_string()));
            self.set_palette_mode(mode, "", window, cx);
            return;
        }

        let recent = self.palette.parent.take().map(|p| p.0).or(match target {
            Target::Command(c) => Some(c),
            _ => None,
        });
        if let Some(command) = recent {
            let mut shared = self.shared.borrow_mut();
            shared
                .palette
                .recent
                .retain(|&previous| previous != command);
            shared.palette.recent.insert(0, command);
            shared.palette.recent.truncate(6);
        }
        self.quick_open = false;
        self.palette.source = None;
        self.palette.return_focus = None;
        window.focus(&self.focus, cx);
        match target {
            Target::Command(c) => self.perform_command(c, window, cx),
            Target::Tab(id) => self.open_sql_document(id, window, cx),
            Target::Theme(index) => self.preview_theme(index, window, cx),
            Target::Workspace(target) => {
                let _ = self
                    .shell_tx
                    .send(crate::workspace_shell::Command::Activate {
                        route: self.tx.route,
                        host_epoch: self.host_epoch,
                        target,
                    });
            }
            Target::Snippet(id) => self.insert_snippet(&id, window, cx),
            Target::Column(i, _, hide) => {
                let r = self
                    .selected_cell()
                    .map(|p| p.0)
                    .or_else(|| self.visible_grid_rows(cx).first().copied());
                if hide {
                    self.column_layout_mut().hidden.insert(i);
                    self.selected = None;
                } else {
                    self.column_layout_mut().hidden.remove(&i);
                    if let Some(r) = r {
                        self.select_grid_cell(r, i, false, cx);
                        self.reveal_selected_cell();
                    } else {
                        self.reveal_grid_cell(0, i);
                    }
                }
                window.focus(&self.grid_focus, cx);
            }
            Target::Freeze => {
                let layout = self.column_layout_mut();
                layout.freeze = !layout.freeze;
                self.selected = None;
                self.grid_x_scroll.set_offset(Default::default());
                window.focus(&self.grid_focus, cx);
            }
            Target::ShowAll => {
                self.column_layout_mut().hidden.clear();
                self.selected = None;
                window.focus(&self.grid_focus, cx);
            }
            Target::ClearOrder => {
                self.change_order(None, false, cx);
                window.focus(&self.grid_focus, cx);
            }
            Target::Table(table) => {
                self.open_palette_table(table, preview, cx);
                window.focus(&self.grid_focus, cx);
            }
            Target::Favorite(id) => self.open_library_query(&id, window, cx),
            Target::Connection(ref id) | Target::WindowConnection(ref id) => {
                let profile = self
                    .shared
                    .borrow()
                    .state
                    .connections
                    .iter()
                    .find(|p| &p.id == id)
                    .cloned();
                if let Some(profile) = profile {
                    if matches!(target, Target::WindowConnection(_)) {
                        let _ = self
                            .shell_tx
                            .send(crate::workspace_shell::Command::OpenWindow {
                                profile: Box::new(profile),
                            });
                    } else {
                        self.show_connection(Some(profile), window, cx);
                    }
                }
            }
        }
        cx.notify();
    }
}

#[path = "palette/render.rs"]
mod render;

#[cfg(test)]
mod tests {
    use super::{Command, Cursor, Item, Target};
    fn item(title: &str, enabled: bool) -> Item {
        Item {
            target: Target::Command(Command::Run),
            title: title.into(),
            detail: "Command query".into(),
            enabled,
        }
    }
    #[test]
    fn keyboard_navigation_wraps_and_skips_disabled_actions() {
        let items = vec![item("a", true), item("b", false), item("c", true)];
        let mut cursor = Cursor::default();
        cursor.step(&items, true);
        assert_eq!(cursor.index, 2);
        cursor.step(&items, true);
        assert_eq!(cursor.index, 0);
        cursor.step(&items, false);
        assert_eq!(cursor.index, 2);
        cursor.step(&[], true);
        assert_eq!(cursor.index, 0);
    }
}
