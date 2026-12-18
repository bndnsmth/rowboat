//! Compact daily-driver menus. Commands are revalidated at selection time.
use crate::ui::{self, ActiveTheme};
use crate::{app::*, view::icon};
use gpui_kit::{prelude::*, *};
use rowboat_services::TransferFormat;

#[derive(Clone, Copy)]
pub enum Menu {
    Connection,
    Query,
    Run,
    Save,
    EditResult,
    Selection,
    Transfer,
    Navigate,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewConnection,
    Connections,
    Url,
    ImportProfiles,
    ExportProfiles,
    Settings,
    Reconnect,
    Disconnect,
    Move,
    Preferences,
    Recovery,
    Format,
    ToggleComment,
    Definition,
    RunForEditing,
    RunResultForEditing,
    RunCurrent,
    RunSelection,
    RunAll,
    Complete,
    RefreshCompletions,
    Parameters,
    Explain,
    Favorite,
    SaveAs,
    SaveFile,
    SaveFileAs,
    Reveal,
    Pin,
    OpenSql,
    Snippets,
    Split,
    CloseQuery,
    ReopenTab,
    CopyCell,
    CopyRow,
    SelectRow,
    CopyRange,
    CopyHeaders,
    CopyCsv,
    CopyJson,
    CopyMarkdown,
    Lossless,
    Inspect,
    EditRow,
    DeleteRow,
    Fill,
    Paste,
    Null,
    Related,
    OnlyValue,
    ExcludeValue,
    Csv,
    Json,
    Sql,
    ExportSelection,
    ExportMatching,
    StreamCsv,
    StreamJson,
    StreamSql,
    ImportCsv,
    ImportJson,
    ImportArray,
    History,
    SavedQueries,
    Database,
    SqlEditor,
    Tools,
    Objects,
    Dashboard,
    Drafts,
}
impl Menu {
    pub(crate) fn entries(self) -> &'static [(Command, &'static str)] {
        use Command::*;
        match self {
            Self::Connection => &[
                (Connections, "Manage saved connections…"),
                (NewConnection, "New connection…"),
                (Url, "Connect from URL…"),
                (Settings, "Connection settings…"),
                (Reconnect, "Reconnect…"),
                (Disconnect, "Disconnect"),
                (Move, "Move to other window"),
                (ImportProfiles, "Import connections…"),
                (ExportProfiles, "Export connections…"),
                (Preferences, "Preferences & shortcuts…"),
                (Recovery, "Recover staged edits…"),
            ],
            Self::Save => &[
                (Favorite, "Save named query"),
                (SaveAs, "Save query as…"),
                (SaveFile, "Save file"),
                (SaveFileAs, "Save file as…"),
            ],
            Self::Run => &[
                (RunCurrent, "Run current statement"),
                (RunSelection, "Run selection"),
                (RunAll, "Run all · entire SQL buffer"),
                (Reveal, "Select current statement"),
            ],
            Self::EditResult => &[(RunResultForEditing, "Rerun this SELECT for editing")],
            Self::Query => &[
                (
                    RunForEditing,
                    "Run for editing · selection or current SELECT",
                ),
                (Format, "Format SQL"),
                (Complete, "Complete SQL"),
                (RefreshCompletions, "Refresh SQL suggestions"),
                (Parameters, "Query parameters…"),
                (Explain, "Explain query…"),
                (Definition, "Go to table definition…"),
                (ToggleComment, "Toggle line comments"),
                (OpenSql, "Open SQL file…"),
                (Snippets, "Snippet templates…"),
                (Split, "Toggle split editors"),
                (CloseQuery, "Close active tab"),
                (ReopenTab, "Reopen closed tab"),
            ],
            Self::Selection => &[
                (CopyCell, "Copy cell"),
                (CopyRow, "Copy row"),
                (SelectRow, "Select whole row · Shift+Space"),
                (CopyRange, "Copy selected range"),
                (CopyHeaders, "Copy with headers · TSV"),
                (CopyCsv, "Copy as CSV"),
                (CopyJson, "Copy as JSON"),
                (CopyMarkdown, "Copy as Markdown"),
                (Inspect, "Inspect full cell…"),
                (EditRow, "Edit row…"),
                (Fill, "Edit / fill selected cells"),
                (Paste, "Paste cells…"),
                (Null, "Set NULL → staged"),
                (DeleteRow, "Delete row → staged"),
                (Related, "Related rows…"),
                (Pin, "Pin database result"),
                (Lossless, "Lossless TSV copy / paste"),
            ],
            Self::Transfer => &[
                (ExportSelection, "Export selection…"),
                (Csv, "Loaded rows → CSV…"),
                (Json, "Loaded rows → JSON…"),
                (Sql, "Loaded rows → SQL…"),
                (ExportMatching, "All matching rows…"),
                (StreamCsv, "Entire table → CSV…"),
                (StreamJson, "Entire table → JSON Lines…"),
                (StreamSql, "Entire table → INSERT SQL…"),
                (ImportCsv, "Import CSV…"),
                (ImportJson, "Import JSON Lines…"),
                (ImportArray, "Import JSON array…"),
            ],
            Self::Navigate => &[
                (Database, "Database"),
                (SqlEditor, "SQL editor"),
                (ReopenTab, "Reopen closed tab"),
                (SavedQueries, "Saved queries"),
                (History, "History"),
                (Objects, "Views, routines & objects"),
                (Dashboard, "Metrics dashboards"),
                (Tools, "Database tools"),
                (Drafts, "Unassigned SQL drafts"),
                (Preferences, "Preferences & shortcuts…"),
                (Recovery, "Recover staged edits…"),
            ],
        }
    }
}
impl Workbench {
    pub fn menu_enabled(&self, command: Command, cx: &App) -> bool {
        !self.quick_open && self.command_available(command, cx)
    }

    // A palette can inspect the same guards as the menus while it owns focus.
    // The final dispatch still goes through choose_menu after dismissal.
    pub(crate) fn command_available(&self, command: Command, cx: &App) -> bool {
        use Command::*;
        if self.close_requested
            || self.shared.borrow().shell_modal_open
            || self.other_modal_open()
            || self.library.file_pending
        {
            return false;
        }
        if self.results_read_only()
            && matches!(
                command,
                CopyCell
                    | CopyRow
                    | Inspect
                    | SelectRow
                    | CopyRange
                    | CopyHeaders
                    | CopyCsv
                    | CopyJson
                    | CopyMarkdown
                    | ExportSelection
                    | ExportMatching
                    | Lossless
                    | EditRow
                    | Fill
                    | Paste
                    | Null
                    | DeleteRow
                    | Related
                    | Csv
                    | Json
                    | Sql
                    | StreamCsv
                    | StreamJson
                    | StreamSql
                    | ImportCsv
                    | ImportJson
                    | ImportArray
            )
        {
            return false;
        }
        let idle = !self.busy;
        let clean = idle && !self.has_row_draft() && self.changes.is_empty();
        let selected = self.selected_cell().is_some();
        let writable = self.grid_writable() && !self.has_row_draft();
        let connected = self.database.is_some();
        let table = self.page == Page::Table && self.table.is_some();
        match command {
            ReopenTab => self.can_reopen_tab(),
            Pin => {
                idle && !self.review_visible()
                    && self.current_result().is_some()
                    && !self.results_read_only()
            }
            Reveal | SaveAs | SaveFile | SaveFileAs => {
                idle && self.page == Page::Query && !self.has_row_draft()
            }
            Connections => !self.has_row_draft(),
            RunForEditing => self.run_for_editing_enabled(),
            RunResultForEditing => {
                self.run_for_editing_enabled() && self.matching_result_scope(cx).is_some()
            }
            RunCurrent | RunAll => {
                clean
                    && self.sql_session_ready()
                    && self.page == Page::Query
                    && !self.query_edit.review
            }
            RunSelection => {
                clean
                    && self.sql_session_ready()
                    && self.page == Page::Query
                    && !self.query_edit.review
                    && !self.tabs[self.active_tab]
                        .editor
                        .read(cx)
                        .selected_range()
                        .is_empty()
            }
            NewConnection | Url | ImportProfiles => idle && self.loaded && !self.has_row_draft(),
            ExportProfiles => idle && self.loaded && !self.state.connections.is_empty(),
            Settings => self.connection_settings_enabled(),
            Reconnect => self.reconnect_available(),
            Disconnect => clean && connected,
            Move => true,
            Preferences | Recovery => idle && !self.has_row_draft(),
            Format => {
                idle && self.session_ready
                    && self.page == Page::Query
                    && !self.query_edit.review
                    && !self.has_row_draft()
                    && rowboat_services::service_support(
                        self.execution_engine(),
                        rowboat_services::ServiceOperation::FormatSql,
                    )
                    .is_ok()
            }
            ToggleComment | Definition => {
                idle && self.session_ready
                    && self.page == Page::Query
                    && !self.query_edit.review
                    && !self.has_row_draft()
                    && (command == ToggleComment || self.can_inspect_definition())
            }
            CloseQuery => {
                idle && !self.has_row_draft()
                    && (self.page == Page::Query
                        || self.page == Page::Table
                            && self.table_document().is_some()
                            && self.changes.is_empty())
            }
            Parameters | Favorite | OpenSql | Snippets | Split => {
                idle && self.page == Page::Query && !self.has_row_draft()
            }
            Complete | RefreshCompletions => {
                idle && self.page == Page::Query && !self.has_row_draft()
            }
            Explain => {
                idle && connected
                    && self.page == Page::Query
                    && !self.has_row_draft()
                    && self.admin_supported(rowboat_admin::providers::Operation::Explain)
            }
            CopyCell | CopyRow | Inspect => selected && !self.has_row_draft(),
            SelectRow => idle && selected && !self.has_row_draft(),
            CopyRange | CopyHeaders | CopyCsv | CopyJson | CopyMarkdown | ExportSelection => {
                idle && self.grid_range(cx).is_some() && !self.has_row_draft()
            }
            Lossless => !self.has_row_draft(),
            EditRow | Fill | Paste | Null => idle && writable && selected,
            DeleteRow => table && idle && writable && selected,
            Related => clean && table && selected,
            OnlyValue | ExcludeValue => {
                clean
                    && table
                    && connected
                    && !self.results_read_only()
                    && self.table_page == TablePage::Content
                    && selected
            }
            Csv | Json | Sql => {
                idle && !self.has_row_draft()
                    && (command != Sql || table)
                    && self.current_result().is_some_and(|r| !r.columns.is_empty())
            }
            ExportMatching => {
                clean
                    && connected
                    && table
                    && self.current_target().is_some()
                    && !self.table_result.columns.is_empty()
            }
            StreamCsv | StreamJson => {
                clean && connected && (table || self.stream_result_source(cx).is_some())
            }
            StreamSql => clean && connected && table,
            ImportCsv | ImportJson | ImportArray => {
                table && clean && writable && !self.transaction && self.transaction_known
            }
            History | SavedQueries | Database | SqlEditor | Tools => !self.has_row_draft(),
            Objects => {
                !self.has_row_draft()
                    && self.admin_supported(rowboat_admin::providers::Operation::Namespaces)
            }
            Dashboard => {
                !self.has_row_draft()
                    && self.admin_supported(rowboat_admin::providers::Operation::ServerMetrics)
            }
            Drafts => !self.has_row_draft() && self.tabs.iter().any(|t| t.connection_id.is_none()),
        }
    }
    pub fn choose_menu(&mut self, command: Command, w: &mut Window, cx: &mut Context<Self>) {
        if !self.menu_enabled(command, cx) {
            return;
        }
        use Command::*;
        match command {
            Pin => self.pin_current_result(cx),
            Reveal => self.reveal_current_execution(w, cx),
            SaveAs => self.save_library_query_as(w, cx),
            SaveFile => self.save_library_file(false, cx),
            SaveFileAs => self.save_library_file(true, cx),
            Connections => {
                let _ = self
                    .shell_tx
                    .send(crate::workspace_shell::Command::Connections {
                        new_connection: false,
                    });
            }
            RunForEditing => self.run_query_for_editing(cx),
            RunResultForEditing => {
                if let Some(scope) = self.matching_result_scope(cx) {
                    self.run_query_scope(scope, true, cx);
                }
            }
            RunCurrent => {
                self.run_query_scope(rowboat_core::execution::RunScope::Current, false, cx)
            }
            RunSelection => {
                self.run_query_scope(rowboat_core::execution::RunScope::Selection, false, cx)
            }
            RunAll => self.run_query_scope(rowboat_core::execution::RunScope::All, false, cx),
            NewConnection => self.show_connection(None, w, cx),
            Url => self.show_connection_url(w, cx),
            ImportProfiles => self.import_profiles(cx),
            ExportProfiles => self.export_profiles(cx),
            Settings => {
                self.connection_settings(w, cx);
            }
            Reconnect => self.reconnect(w, cx),
            Disconnect => self.disconnect(cx),
            Move => self.request_move(cx),
            Preferences => self.show_preferences(w, cx),
            Recovery => self.show_recovery(w, cx),
            Format => self.format_query(w, cx),
            ToggleComment => self.toggle_sql_comment(w, cx),
            Definition => self.editor_definition(w, cx),
            Complete => self.complete_sql(w, cx),
            RefreshCompletions => self.refresh_completions(w, cx),
            Parameters => self.open_parameters(None, None, cx),
            Explain => self.explain_query(w, cx),
            Favorite => self.favorite(w, cx),
            OpenSql => self.import_sql(w, cx),
            Snippets => self.show_snippets(w, cx),
            Split => self.toggle_editor_split(w, cx),
            CloseQuery => self.close_document(w, cx),
            ReopenTab => self.reopen_tab(w, cx),
            CopyCell => self.copy_cell(cx),
            CopyRow => self.copy_row(cx),
            SelectRow => {
                if let Some((r, _)) = self.selected_cell() {
                    self.select_grid_rows(r, false, cx);
                    w.focus(&self.grid_focus, cx);
                }
            }
            CopyRange => self.copy_grid(false, cx),
            CopyHeaders | CopyCsv | CopyJson | CopyMarkdown => self.copy_formatted(command, cx),
            Lossless => self.grid.lossless = !self.grid.lossless,
            Inspect => self.inspect_cell(w, cx),
            EditRow => self.edit_row(false, w, cx),
            DeleteRow => self.stage_delete(cx),
            Fill => self.begin_cell_edit(w, cx),
            Paste => self.paste_grid(w, cx),
            Null => self.clear_grid(cx),
            Related => self.show_relationships(w, cx),
            OnlyValue | ExcludeValue => self.filter_selected_value(command == ExcludeValue, cx),
            Csv | ExportSelection => {
                self.export_local(command == ExportSelection, TransferFormat::Csv, cx)
            }
            Json => self.export_local(false, TransferFormat::JsonArray, cx),
            Sql => self.export_local(false, TransferFormat::Sql, cx),
            ExportMatching => self.export_matching(cx),
            StreamCsv => self.show_data_transfer(false, TransferFormat::Csv, cx),
            StreamJson => self.show_data_transfer(false, TransferFormat::JsonLines, cx),
            StreamSql => self.show_data_transfer(false, TransferFormat::Sql, cx),
            ImportCsv => self.import("csv", cx),
            ImportJson => self.import("json", cx),
            ImportArray => self.show_data_transfer(true, TransferFormat::JsonArray, cx),
            History => {
                self.enter_history();
                w.focus(&self.focus, cx);
            }
            SavedQueries => {
                self.saved_queries_view = true;
                self.page = Page::History;
                w.focus(&self.focus, cx);
            }
            Database => {
                self.resume_table_grid(cx);
                self.database_destination = true;
                self.page = if self.table_document().is_some() {
                    Page::Table
                } else {
                    Page::Query
                };
                self.resume_saved_table(cx);
                w.focus(&self.focus, cx);
            }
            SqlEditor => {
                self.suspend_table_grid();
                self.database_destination = false;
                self.page = Page::Query;
                self.selected = None;
                self.tabs[self.active_tab]
                    .editor
                    .update(cx, |e, cx| e.focus(w, cx));
            }
            Tools => {
                self.page = Page::Tools;
                w.focus(&self.focus, cx);
            }
            Objects => self.show_objects_page(cx),
            Dashboard => self.show_dashboards(cx),
            Drafts => {
                if let Some(i) = self.tabs.iter().position(|t| t.connection_id.is_none()) {
                    self.suspend_table_grid();
                    self.active_tab = i;
                    self.page = Page::Query;
                    self.selected = None;
                    self.tabs[i].editor.update(cx, |e, cx| e.focus(w, cx));
                }
            }
        }
        cx.notify();
    }
    pub fn action_menu(
        &self,
        id: &'static str,
        title: &'static str,
        menu: Menu,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = menu.entries();
        let shortcuts = self
            .state
            .preferences
            .effective_shortcuts()
            .unwrap_or_default();
        let items = entries
            .iter()
            .map(|(command, title)| {
                let title = match command {
                    Command::Format
                        if !self.tabs[self.active_tab]
                            .editor
                            .read(cx)
                            .selected_range()
                            .is_empty() =>
                    {
                        "Format selection"
                    }
                    Command::StreamCsv if self.page == Page::Query => "Rerun SQL → CSV…",
                    Command::StreamJson if self.page == Page::Query => "Rerun SQL → JSON Lines…",
                    Command::Csv if !self.changes.is_empty() => "Original rows → CSV…",
                    Command::Json if !self.changes.is_empty() => "Original rows → JSON…",
                    Command::Sql if !self.changes.is_empty() => "Original rows → SQL…",
                    _ => *title,
                };
                let shortcut = crate::palette::Command::Menu(*command).shortcut();
                let title = match shortcut.and_then(|id| shortcuts.get(id)) {
                    Some(key) => format!("{title} · {}", crate::view::key_hint(key)),
                    None => title.to_string(),
                };
                let item = ui::MenuItem::new(title).disabled(!self.menu_enabled(*command, cx));
                if matches!(
                    command,
                    Command::Reconnect
                        | Command::ImportProfiles
                        | Command::Preferences
                        | Command::SaveFile
                        | Command::Reveal
                        | Command::Parameters
                        | Command::OpenSql
                        | Command::CloseQuery
                        | Command::Inspect
                        | Command::Related
                        | Command::StreamCsv
                        | Command::ImportCsv
                ) {
                    item.separator_before()
                } else if *command == Command::Lossless {
                    item.checked(self.grid.lossless)
                } else {
                    item
                }
            })
            .collect();
        let owner = self.tx.route;
        let epoch = self.host_epoch;
        let entity = cx.weak_entity();
        let t = cx.omarchy().clone();
        use ui::IconName as I;
        let trigger = ui::button((id, 0usize), "", ui::ButtonVariant::Secondary, cx)
            .text_size(crate::theme_controller::interface_size(cx))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.secondary)
            .rounded(px(6.))
            .h(px(30.))
            .gap_2()
            .px_1()
            .accessibility_label(title.trim_end_matches(" ▾").to_string())
            .debug_selector(move || id.into());
        let trigger = match menu {
            Menu::Run => trigger
                .bg(t.foreground)
                .text_color(t.background)
                .rounded_l_none()
                .w(px(30.))
                .child(icon(I::ChevronDown).size(px(13.))),
            Menu::Connection | Menu::Save => {
                trigger.w(px(22.)).child(icon(I::ChevronDown).size(px(13.)))
            }
            Menu::Transfer => trigger.child(icon(I::Download).size(px(15.))).when(
                self.viewport.width >= px(1100.)
                    && !self.assistant.open
                    && !self.record_panel_open(),
                |b| b.child("Export"),
            ),
            Menu::EditResult => trigger
                .font_weight(FontWeight::NORMAL)
                .child(icon(I::Lock).size(px(13.)))
                .child("Grid: view only")
                .text_size(px(12.))
                .child(icon(I::ChevronDown).size(px(12.))),
            Menu::Navigate | Menu::Selection | Menu::Query => {
                trigger.size(px(28.)).child(icon(I::Ellipsis))
            }
        };
        ui::menu(
            id,
            ui::with_tooltip(trigger, title),
            items,
            move |index, w, cx| {
                let Some((command, _)) = entries.get(index) else {
                    return;
                };
                let _ = entity.update(cx, |s, cx| {
                    if s.tx.route == owner && s.host_epoch == epoch {
                        s.choose_menu(*command, w, cx);
                    }
                });
            },
        )
        .into_any_element()
    }
}
