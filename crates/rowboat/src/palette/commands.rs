//! The menus own their actions, guards and execution. The palette adds search
//! vocabulary, shortcuts, and destinations that don't have a menu entry.
use super::*;
use crate::chrome_ui::{Command as M, Menu as Group};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Menu(M),
    Run,
    RunForEditing,
    NewQuery,
    RefreshCatalog,
    Cancel,
    ReviewRows,
    ExpandTrigger,
    Explorer,
    FocusGrid,
    AccessMatrix,
    Backup,
    Restore,
    Ai,
    SwitchWorkspace,
    Export,
    OpenTable,
    Columns,
    HistoryBack,
    HistoryForward,
    Find,
    Diagram,
    Theme,
    Filters,
    Insert,
    RefreshTable,
}

impl Command {
    pub(super) fn picker(self) -> Option<Mode> {
        match self {
            Self::SwitchWorkspace => Some(Mode::Workspaces),
            Self::Export => Some(Mode::Export),
            Self::OpenTable => Some(Mode::Tables),
            Self::Columns => Some(Mode::Columns),
            Self::Theme => Some(Mode::Themes),
            _ => None,
        }
    }

    pub(super) fn aliases(self) -> &'static str {
        use Command::*;
        match self {
            SwitchWorkspace => {
                "switch|workspace|switch connection|change database|jump to workspace|ws"
            }
            Run => "run|execute|execute sql|run query|run query in active sql pane",
            Menu(M::RunAll) => "execute all|run script|entire buffer",
            RunForEditing => "editable query|edit results",
            Menu(M::Format) => {
                "format|format query|format selection|pretty print|prettify|beautify|fmt|format active sql editor"
            }
            Menu(M::ToggleComment) => {
                "comment|uncomment|toggle comment|toggle sql comment|comment selection"
            }
            Menu(M::Definition) => {
                "go to definition|goto definition|jump to definition|structure|show table structure|view structure|inspect table|describe table|jump to table|indexes"
            }
            Menu(M::Explain) => "plan|query plan|performance|explain query",
            Menu(M::History) => "show query history|recent queries|sql history",
            Menu(M::SqlEditor) => "show sql editor|query editor",
            Menu(M::Preferences) => "settings|prefs|options|shortcuts|keybindings|fonts|typography",
            Menu(M::NewConnection) => "new saved connection|add database",
            Menu(M::Connections) => "connection manager|open connection",
            Menu(M::Split) => "split pane|split view|unsplit",
            Menu(M::Move) => "move workspace|detach window|pop out",
            Menu(M::CloseQuery) => "close tab",
            Menu(M::ReopenTab) => "undo close|restore tab|reopen last closed tab",
            Menu(M::SavedQueries) => "favorites|library|bookmarks",
            Menu(M::Snippets) => "templates|snippets",
            Menu(M::Inspect) => "view cell|cell inspector",
            Menu(M::Dashboard) => "metrics|dashboard",
            Menu(M::Related) => "foreign key|relationships",
            Menu(M::Pin) => "pin result|snapshot",
            Menu(M::Tools) => "show database tools|file tools|diagnostics|jobs|activity",
            Backup => "backup|snapshot|dump database",
            Restore => "restore backup|restore snapshot",
            Menu(M::Parameters) => "bindings|variables|params",
            Menu(M::Url) => "paste url|connection string",
            Theme => "theme|color scheme|appearance|dark mode|light mode|palette",
            Export => "export|download|export csv|export json|export sql|save results",
            OpenTable => "table|open view|browse table|find table|search objects",
            Columns => "hide column|show columns|freeze primary keys|jump field|clear sort",
            HistoryBack => "previous relationship|back",
            HistoryForward => "next relationship|forward",
            Find => "find|search results|filter results|search loaded rows",
            Diagram => "erd|foreign keys|relationships diagram",
            NewQuery => "new query|new tab|new editor",
            RefreshCatalog => "reload schema|refresh explorer",
            Cancel => "stop query|abort",
            ReviewRows => "review changes|pending edits|staged changes",
            Explorer => "focus explorer|sidebar",
            FocusGrid => "focus results|focus grid|data grid",
            AccessMatrix => "access matrix|grants|privileges",
            Ai => "ask ai|chat|copilot",
            Filters => "filter rows|where",
            Insert => "add row|new row",
            RefreshTable => "reload table",
            _ => "",
        }
    }

    pub(crate) fn shortcut(self) -> Option<&'static str> {
        Some(match self {
            Self::Run => "run_query",
            Self::NewQuery => "new_query",
            Self::Menu(M::NewConnection) => "new_connection",
            Self::Menu(M::Format) => "format_query",
            Self::Menu(M::ToggleComment) => "toggle_comment",
            Self::Menu(M::Definition) => "go_to_definition",
            Self::Menu(M::CloseQuery) => "close_query",
            Self::Menu(M::ReopenTab) => "reopen_tab",
            Self::Menu(M::Complete) => "complete_sql",
            Self::Menu(M::CopyCell) => "copy_cell",
            Self::Menu(M::Preferences) => "preferences",
            _ => return None,
        })
    }

    pub(super) fn icon(self) -> I {
        use Command::*;
        match self {
            SwitchWorkspace | Menu(M::Move) => I::ArrowRightLeft,
            Theme => I::Palette,
            NewQuery | Insert | Menu(M::NewConnection) => I::Plus,
            RefreshCatalog | RefreshTable | Menu(M::Reconnect | M::RefreshCompletions) => {
                I::RefreshCw
            }
            Cancel | Menu(M::CloseQuery) => I::Close,
            Explorer => I::PanelLeft,
            OpenTable | Menu(M::Definition) => I::Table,
            Find => I::Search,
            Diagram => I::Layers,
            FocusGrid | Menu(M::Database | M::Objects) => I::Table,
            AccessMatrix => I::KeyRound,
            Ai => I::Sparkles,
            Menu(M::Format | M::Parameters | M::Preferences | M::Settings) => I::SlidersHorizontal,
            Menu(M::Split) => I::PanelRight,
            Menu(M::History) => I::Clock,
            Menu(M::SavedQueries) => I::Bookmark,
            Menu(M::Favorite | M::SaveAs | M::SaveFile | M::SaveFileAs) => I::Save,
            Menu(M::Inspect | M::Reveal) | ReviewRows => I::Eye,
            Backup | Restore | Menu(M::Tools) => I::Wrench,
            Menu(M::Explain | M::Dashboard) => I::ChartLine,
            Menu(M::Connections | M::Disconnect | M::Url) => I::Database,
            Menu(
                M::CopyCell
                | M::CopyRange
                | M::CopyRow
                | M::CopyHeaders
                | M::CopyCsv
                | M::CopyJson
                | M::CopyMarkdown,
            ) => I::Copy,
            Menu(M::Pin) => I::Pin,
            Menu(M::OpenSql) => I::FileCode,
            Menu(M::EditRow | M::Fill) | RunForEditing => I::Pencil,
            Menu(M::OnlyValue | M::ExcludeValue) | Filters => I::ListFilter,
            Export
            | Menu(
                M::Csv
                | M::Json
                | M::Sql
                | M::StreamSql
                | M::StreamJson
                | M::StreamCsv
                | M::ExportSelection
                | M::ExportMatching,
            ) => I::Download,
            _ => I::Code,
        }
    }

    pub(super) fn executes_sql(self) -> bool {
        matches!(
            self,
            Self::Run
                | Self::RunForEditing
                | Self::Menu(
                    M::RunAll
                        | M::RunCurrent
                        | M::RunSelection
                        | M::RunResultForEditing
                        | M::Explain
                )
        )
    }

    pub(super) fn uses_editor_source(self) -> bool {
        self.executes_sql()
            || matches!(
                self,
                Self::Menu(M::Format | M::ToggleComment | M::Definition | M::Complete)
                    | Self::ExpandTrigger
            )
    }
}

impl Workbench {
    pub(super) fn command_items(&self, empty: bool, cx: &App) -> Vec<Item> {
        use Command::*;
        let selection = !self.tabs[self.active_tab]
            .editor
            .read(cx)
            .selected_range()
            .is_empty();
        let mut actions = vec![
            (SwitchWorkspace, "Switch workspace…"),
            (NewQuery, "New SQL tab"),
            (OpenTable, "Open table…"),
            (Columns, "Grid columns…"),
            (HistoryBack, "Back in table history"),
            (HistoryForward, "Forward in table history"),
            (
                Run,
                if selection {
                    "Run selection"
                } else {
                    "Run current statement"
                },
            ),
            (Menu(M::RunAll), "Run all"),
            (
                Menu(M::Format),
                if selection {
                    "Format selection"
                } else {
                    "Format SQL"
                },
            ),
            (Menu(M::ToggleComment), "Toggle line comments"),
            (Menu(M::Definition), "Go to table definition…"),
            (Menu(M::Explain), "Explain query…"),
            (Menu(M::History), "Show query history"),
            (ReviewRows, "Review staged changes"),
            (Export, "Export results…"),
            (Find, "Find in loaded rows"),
            (Theme, "Change theme…"),
            (Menu(M::Preferences), "Open preferences…"),
            (Menu(M::Connections), "Manage saved connections…"),
            (Cancel, "Cancel running query"),
            (Menu(M::SqlEditor), "Show SQL editor"),
            (RunForEditing, "Run for editing"),
            (Menu(M::Complete), "Complete SQL"),
            (Menu(M::Split), "Toggle split editors"),
            (Menu(M::Move), "Move workspace to other window"),
            (Menu(M::SavedQueries), "Show saved queries"),
            (Explorer, "Focus table explorer"),
            (FocusGrid, "Focus results grid"),
            (Ai, "Open AI assistant…"),
            (RefreshCatalog, "Refresh database catalog"),
            (Filters, "Filter table…"),
            (Diagram, "Show table diagram…"),
            (RefreshTable, "Refresh table"),
            (Insert, "Insert row…"),
            (Menu(M::OnlyValue), "Filter by this value"),
            (Menu(M::ExcludeValue), "Exclude this value"),
            (AccessMatrix, "Effective permissions…"),
            (Backup, "Back up database…"),
            (Restore, "Restore database…"),
            (ExpandTrigger, "Expand snippet trigger"),
        ];
        // The primary Run command follows the selection just like the toolbar.
        // Keep the other scope discoverable; never substitute a different run
        // for "Run selection" when there is no selection.
        if selection {
            actions.push((Menu(M::RunCurrent), "Run current statement"));
        } else {
            actions.push((Menu(M::RunSelection), "Run selection"));
        }
        for menu in [
            Group::Query,
            Group::Run,
            Group::Save,
            Group::Navigate,
            Group::Connection,
            Group::EditResult,
            Group::Selection,
            Group::Transfer,
        ] {
            for &(command, title) in menu.entries() {
                if matches!(
                    command,
                    M::RunCurrent | M::RunSelection | M::RunForEditing | M::Csv | M::Json | M::Sql
                ) || actions
                    .iter()
                    .any(|&(existing, _)| existing == Menu(command))
                {
                    continue;
                }
                let title = match command {
                    M::StreamCsv if self.page == Page::Query => "Stream SELECT to CSV…",
                    M::StreamJson if self.page == Page::Query => "Stream SELECT to JSON Lines…",
                    M::SelectRow => "Select whole row",
                    _ => title,
                };
                actions.push((Menu(command), title));
            }
        }
        let mut items: Vec<_> = actions
            .into_iter()
            .map(|(command, title)| {
                let reason = self.unavailable(command, empty, cx);
                let detail = match command {
                    Menu(M::RunAll) => "Entire SQL buffer",
                    Menu(M::Definition) => "Structure at cursor",
                    Menu(M::StreamCsv | M::StreamJson) if self.page == Page::Query => {
                        "Reruns SELECT"
                    }
                    _ => "",
                };
                Item::new(Target::Command(command), title, detail, reason)
            })
            .collect();
        if empty {
            let shared = self.shared.borrow();
            items.sort_by_key(|item| {
                let recent = shared
                    .palette
                    .recent
                    .iter()
                    .position(|&c| item.target == Target::Command(c));
                (!item.enabled, recent.unwrap_or(usize::MAX))
            });
        }
        items
    }

    fn unavailable(&self, command: Command, empty: bool, cx: &App) -> Option<&'static str> {
        use Command::*;
        let sql = self.page == Page::Query && !self.query_edit.review;
        let table = self.page == Page::Table
            && self.table.is_some()
            && self.table_page == TablePage::Content;
        let connected = self.database.is_some();
        let clean = !self.busy && self.changes.is_empty();
        if command.executes_sql() {
            let tab = &self.tabs[self.active_tab];
            if !sql {
                return Some("Open the SQL editor");
            }
            if !connected {
                return Some("Connect a database");
            }
            if !self.busy && !self.sql_session_ready() {
                return Some("Verify the session or reconnect");
            }
            if tab.connection_id.as_ref() != self.profile.as_ref().map(|p| &p.id) {
                return Some("Switch to the tab’s connection");
            }
            if tab.editor.read(cx).text().chars().all(char::is_whitespace) {
                return Some("Enter SQL first");
            }
            if command == Menu(M::RunSelection) && tab.editor.read(cx).selected_range().is_empty() {
                return Some("Select SQL first");
            }
            if !clean {
                return Some(if self.busy {
                    "Operation in progress"
                } else {
                    "Review staged edits first"
                });
            }
            if empty {
                return Some("Type to enable");
            }
        }
        let available = match command {
            Menu(M::Disconnect) if !self.transaction_known || self.transaction => false,
            Menu(M::Format | M::Complete | M::Parameters | M::Reveal) if !sql => false,
            Menu(m) => self.command_available(m, cx),
            Run => self.command_available(M::RunCurrent, cx),
            RunForEditing => self.command_available(M::RunForEditing, cx),
            NewQuery => self.session_ready && clean,
            RefreshCatalog => connected && clean,
            Cancel => {
                self.busy
                    && connected
                    && !self.transfer_running
                    && self.query_wait_label().is_none()
            }
            ReviewRows => !self.busy && !self.changes.is_empty(),
            ExpandTrigger => sql && !self.busy,
            Explorer => true,
            FocusGrid => self.grid_is_rendered(),
            AccessMatrix => {
                connected
                    && clean
                    && self.admin_supported(rowboat_admin::providers::Operation::AccessManagement)
            }
            Backup | Restore => {
                connected
                    && clean
                    && self.transaction_known
                    && !self.transaction
                    && !self.has_row_draft()
                    && (command == Backup || self.profile.as_ref().is_some_and(|p| !p.read_only))
                    && self.service_supported(if command == Backup {
                        rowboat_services::ServiceOperation::Backup
                    } else {
                        rowboat_services::ServiceOperation::Restore
                    })
            }
            Ai => self.ai_entry_enabled(),
            SwitchWorkspace => self
                .shared
                .borrow()
                .palette
                .workspaces
                .iter()
                .any(|w| w.id != self.workspace_id),
            Theme => self.command_available(M::Preferences, cx),
            Export => self.grid_is_rendered() && self.command_available(M::Csv, cx),
            OpenTable => clean && connected,
            Columns => !self.busy && self.grid_is_rendered() && !self.results_read_only(),
            HistoryBack => clean && table && !self.table_tabs.history.back.is_empty(),
            HistoryForward => clean && table && !self.table_tabs.history.forward.is_empty(),
            Find => sql && self.grid_is_rendered() && !self.results_read_only(),
            Diagram => self.page == Page::Table && self.table.is_some() && connected && clean,
            Filters | RefreshTable => table && connected && clean && !self.results_read_only(),
            Insert => table && self.grid_writable() && !self.busy,
        };
        if available {
            return None;
        }
        Some(match command {
            SwitchWorkspace => "No other open workspaces",
            Menu(M::Disconnect) if !self.transaction_known => "Transaction state unknown",
            Menu(M::StreamCsv | M::StreamJson) if self.page == Page::Query => {
                "Requires an unchanged SELECT"
            }
            Cancel => "No running query",
            ReviewRows if self.changes.is_empty() => "No staged edits",
            _ if self.busy => "Operation in progress",
            Menu(M::ReopenTab) if self.changes.is_empty() => "No recently closed tabs",
            Menu(M::CloseQuery | M::ReopenTab) if !self.changes.is_empty() => {
                "Review staged edits first"
            }
            Menu(M::CloseQuery) => "Open a SQL or table tab",
            Menu(
                M::Format
                | M::Definition
                | M::ToggleComment
                | M::Split
                | M::Explain
                | M::Complete
                | M::Parameters
                | M::Favorite
                | M::SaveAs
                | M::SaveFile
                | M::SaveFileAs
                | M::Snippets
                | M::OpenSql
                | M::Reveal,
            )
            | ExpandTrigger
                if !sql =>
            {
                "Open the SQL editor"
            }
            Diagram
            | Filters
            | RefreshTable
            | Insert
            | Menu(
                M::OnlyValue
                | M::ExcludeValue
                | M::Related
                | M::DeleteRow
                | M::ImportCsv
                | M::ImportJson
                | M::ImportArray
                | M::ExportMatching
                | M::StreamSql,
            ) if !table => "Open a table",
            Menu(M::Drafts) => "No unassigned drafts",
            Menu(M::RunResultForEditing) => "No matching SELECT result",
            Export | FocusGrid | Find | Menu(M::Pin) => "Show a live result",
            Menu(
                M::CopyCell
                | M::CopyRow
                | M::SelectRow
                | M::CopyRange
                | M::CopyHeaders
                | M::CopyCsv
                | M::CopyJson
                | M::CopyMarkdown
                | M::ExportSelection
                | M::Inspect
                | M::EditRow
                | M::Fill
                | M::DeleteRow
                | M::Paste
                | M::Null
                | M::Related
                | M::OnlyValue
                | M::ExcludeValue,
            ) if self.selected_cell().is_none() => "Select a grid cell",
            _ if !connected => "Connect a database",
            Restore if self.profile.as_ref().is_some_and(|p| p.read_only) => {
                "Restore requires a writable connection"
            }
            Backup | Restore | Menu(M::Definition) if !self.transaction_known => {
                "Verify the session or reconnect"
            }
            _ if !self.changes.is_empty() => "Review staged edits first",
            Columns => "Show a live grid",
            HistoryBack | HistoryForward => "No relationship in this direction",
            OpenTable => "Connect a database",
            AccessMatrix | Menu(M::Objects | M::Dashboard | M::Explain) => {
                "Unsupported by this database"
            }
            RunForEditing
            | Insert
            | Menu(M::EditRow | M::DeleteRow | M::Paste | M::Null | M::Fill) => {
                "Requires an editable source"
            }
            _ if self.transaction => "Finish the transaction first",
            _ => "Unavailable in this view",
        })
    }

    pub(super) fn perform_command(
        &mut self,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use Command::*;
        // Hand the caret back before invoking actions that continue editing.
        if command.uses_editor_source() {
            self.tabs[self.active_tab]
                .editor
                .update(cx, |e, cx| e.focus(window, cx));
        }
        match command {
            Menu(m) => self.choose_menu(m, window, cx),
            Run => self.run_query(cx),
            RunForEditing => self.choose_menu(M::RunForEditing, window, cx),
            NewQuery => self.new_query(None, window, cx),
            RefreshCatalog => self.refresh_catalog(cx),
            Cancel => self.cancel(cx),
            ReviewRows => self.review_pending(cx),
            ExpandTrigger => self.expand_snippet_trigger(window, cx),
            Explorer => self.explorer_filter.update(cx, |e, cx| e.focus(window, cx)),
            FocusGrid => self.focus_grid(window, cx),
            Find => self.find_in_result(window, cx),
            Diagram => self.show_diagram(window, cx),
            AccessMatrix => self.show_access_matrix(window, cx),
            Backup => self.show_transfer(crate::services_ui::TransferKind::Backup, window, cx),
            Restore => self.show_transfer(crate::services_ui::TransferKind::Restore, window, cx),
            Ai => self.open_ai_assistant(window, cx),
            Filters => self.show_filters(window, cx),
            RefreshTable => self.refresh_table(cx),
            Insert => self.edit_row(true, window, cx),
            HistoryBack | HistoryForward => {
                self.navigate_table_history(command == HistoryForward, cx);
                window.focus(&self.grid_focus, cx);
            }
            SwitchWorkspace | Export | Theme | OpenTable | Columns => {
                unreachable!("handled by nested picker")
            }
        }
    }
}
