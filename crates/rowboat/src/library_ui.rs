//! Saved-query library and file documents. Each workspace owns its drafts;
//! mutations consult the shared writer rather than its cached AppState.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::Workbench,
    forms,
    view::{action, column, label, row},
};
use gpui_kit::{base::input::InputState, prelude::*, *};
use library::{HistoryFilter, HistoryStatus, QueryMetadata, SavedQuery, SqlDocument};
use rowboat_services::{Snippet, query_library as library};
use std::{collections::BTreeMap, path::PathBuf, sync::mpsc};

pub struct LibraryState {
    pub documents: BTreeMap<usize, SqlDocument>,
    pub search: Entity<InputState>,
    pub from: Entity<InputState>,
    pub through: Entity<InputState>,
    pub connection: Option<String>,
    pub status: HistoryStatus,
    /// Capture scope and writer revision, without duplicating sensitive history.
    pending_delete: Option<(u64, HistoryFilter)>,
    pub form: Option<QueryForm>,
    pub file_pending: bool,
    tx: mpsc::Sender<FileEvent>,
    rx: mpsc::Receiver<FileEvent>,
    _subscriptions: Vec<Subscription>,
}
pub struct QueryForm {
    expected: Option<SavedQuery>,
    id: String,
    sql: String,
    tab: Option<usize>,
    pub name: Entity<InputState>,
    pub folder: Entity<InputState>,
    connection: Option<String>,
}
enum FileEvent {
    Open {
        owner: crate::workspace_model::AsyncOwner,
        result: Result<Option<(String, SqlDocument)>, String>,
    },
    Save {
        tab: usize,
        prior: Option<SqlDocument>,
        result: Result<Option<SqlDocument>, String>,
    },
    CloseChecked {
        tab: usize,
        route: crate::workspace_model::Route,
        prior: SqlDocument,
        current: bool,
    },
}

fn sql_preview(sql: &str) -> String {
    sql.lines()
        .take(3)
        .flat_map(|line| line.chars().chain(std::iter::once('\n')))
        .take(240)
        .collect::<String>()
        .trim_end()
        .to_owned()
}
impl LibraryState {
    pub fn new(window: &mut Window, cx: &mut Context<Workbench>) -> Self {
        let search = forms::input("", "Search SQL, name or folder", window, cx);
        let from = forms::input("", "From YYYY-MM-DD (UTC)", window, cx);
        let through = forms::input("", "Through YYYY-MM-DD (UTC)", window, cx);
        let subscriptions = [&search, &from, &through]
            .into_iter()
            .map(|e| cx.observe(e, |_, _, cx| cx.notify()))
            .collect();
        let (tx, rx) = mpsc::channel();
        Self {
            documents: BTreeMap::new(),
            search,
            from,
            through,
            connection: None,
            status: HistoryStatus::All,
            pending_delete: None,
            form: None,
            file_pending: false,
            tx,
            rx,
            _subscriptions: subscriptions,
        }
    }
}

impl Workbench {
    /// The last recoverable copy may be in the editor even when it matches
    /// the original file. Reuse the bounded, no-symlink reader off the UI thread.
    pub(crate) fn check_file_before_close(&mut self, cx: &mut Context<Self>) -> bool {
        let tab = self.tabs[self.active_tab].id;
        let Some(document @ SqlDocument::File { path, .. }) = self.library.documents.get(&tab)
        else {
            return false;
        };
        let path = path.clone();
        let prior = document.clone();
        let route = self.tx.route;
        let tx = self.library.tx.clone();
        self.library.file_pending = true;
        self.runtime.spawn_blocking(move || {
            let current = library::open_sql_document(&path).is_ok_and(|(_, file)| file == prior);
            let _ = tx.send(FileEvent::CloseChecked {
                tab,
                route,
                prior,
                current,
            });
        });
        cx.notify();
        true
    }

    pub(crate) fn query_needs_close_confirmation(&self, cx: &App) -> bool {
        let tab = &self.tabs[self.active_tab];
        let sql = tab.editor.read(cx).value();
        let Some(document) = self.library.documents.get(&tab.id) else {
            return !sql.trim().is_empty();
        };
        // A second workspace may have replaced or removed our saved copy.
        // Even a locally unchanged buffer can then be the last copy of its SQL.
        document.dirty(&sql)
            || matches!(document, SqlDocument::Saved { baseline }
                if library::saved_query(&self.shared.borrow().state, &baseline.snippet.id)
                    .as_ref() != Some(baseline))
    }

    pub(crate) fn enter_history(&mut self) {
        self.cancel_history_delete();
        if self.page != crate::app::Page::History || self.saved_queries_view {
            self.library.connection = self
                .owner
                .clone()
                .or_else(|| self.profile.as_ref().map(|profile| profile.id.clone()));
        }
        self.saved_queries_view = false;
        self.page = crate::app::Page::History;
    }

    /// Snapshot only live tabs; closed tabs must not keep orphaned recovery entries.
    pub fn library_document_snapshot(&self) -> BTreeMap<usize, SqlDocument> {
        self.library
            .documents
            .iter()
            .filter(|(id, _)| self.tabs.iter().any(|tab| tab.id == **id))
            .map(|(id, document)| (*id, document.clone()))
            .collect()
    }

    /// Restore bindings without rereading files or replacing the recovered editor
    /// buffer. Its original fingerprint makes the next explicit Save detect edits
    /// made on disk while Rowboat was closed.
    pub fn restore_library_documents(&mut self, documents: &BTreeMap<usize, SqlDocument>) {
        self.library.documents = documents
            .iter()
            .filter(|(id, _)| self.tabs.iter().any(|tab| tab.id == **id))
            .map(|(id, document)| (*id, document.clone()))
            .collect();
    }

    fn library_navigation_allowed(&self) -> bool {
        self.session_ready
            && !self.busy
            && !self.close_requested
            && !self.has_row_draft()
            && self.changes.is_empty()
            && !self.library.file_pending
    }

    pub fn open_library_query(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_leave() {
            cx.notify();
            return;
        }
        let query = library::saved_query(&self.shared.borrow().state, id);
        if let Some(query) = query {
            self.new_query(Some(query.snippet.sql.clone()), window, cx);
            let tab = &mut self.tabs[self.active_tab];
            tab.title = query.snippet.name.clone();
            self.library
                .documents
                .insert(tab.id, SqlDocument::Saved { baseline: query });
            self.status = "Opened saved copy in this workspace · connection association does not connect or run SQL".into();
            self.queue_session_save(cx);
        }
    }

    /// Save updates a bound identity. A new draft opens the naming form.
    pub fn save_library_query(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.library_navigation_allowed() || self.modal_open() {
            return;
        }
        let tab = &self.tabs[self.active_tab];
        if let Some(SqlDocument::Saved { baseline }) = self.library.documents.get(&tab.id).cloned()
        {
            let mut query = baseline.clone();
            query.snippet.sql = tab.editor.read(cx).value().to_string();
            let tab_id = tab.id;
            match self.commit_library_query(query.clone(), Some(&baseline)) {
                Ok(()) => {
                    self.library
                        .documents
                        .insert(tab_id, SqlDocument::Saved { baseline: query });
                    self.status = "Saved query updated · same identity".into();
                    self.queue_session_save(cx);
                }
                Err(error) => self.fail(format!("{error:#}")),
            }
            cx.notify();
        } else {
            self.save_library_query_as(window, cx);
        }
    }

    fn commit_library_query(
        &mut self,
        query: SavedQuery,
        expected: Option<&SavedQuery>,
    ) -> anyhow::Result<()> {
        anyhow::ensure!(
            self.shared.borrow().writable,
            "Application data is not writable"
        );
        let mut result = Ok(());
        self.edit_state(|state| result = library::save_query(state, query, expected));
        result
    }

    pub fn save_library_query_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.library_navigation_allowed() || self.modal_open() {
            return;
        }
        let tab = &self.tabs[self.active_tab];
        let metadata = match self.library.documents.get(&tab.id) {
            Some(SqlDocument::Saved { baseline }) => baseline.metadata.clone(),
            _ => QueryMetadata {
                folder: String::new(),
                connection_id: self.owner.clone(),
            },
        };
        self.library.form = Some(QueryForm {
            expected: None,
            id: uuid::Uuid::new_v4().to_string(),
            sql: tab.editor.read(cx).value().to_string(),
            tab: Some(tab.id),
            name: forms::input(tab.title.clone(), "Query name", window, cx),
            folder: forms::input(metadata.folder, "Folder (optional)", window, cx),
            connection: metadata.connection_id,
        });
        self.library
            .form
            .as_ref()
            .unwrap()
            .name
            .update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn rename_library_query(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.library_navigation_allowed() || self.modal_open() {
            return;
        }
        let Some(query) = library::saved_query(&self.shared.borrow().state, id) else {
            return;
        };
        self.library.form = Some(QueryForm {
            id: query.snippet.id.clone(),
            sql: query.snippet.sql.clone(),
            tab: None,
            name: forms::input(query.snippet.name.clone(), "Query name", window, cx),
            folder: forms::input(
                query.metadata.folder.clone(),
                "Folder (optional)",
                window,
                cx,
            ),
            connection: query.metadata.connection_id.clone(),
            expected: Some(query),
        });
        self.library
            .form
            .as_ref()
            .unwrap()
            .name
            .update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn submit_library_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.library.form else {
            return;
        };
        let query = SavedQuery {
            snippet: Snippet {
                id: form.id.clone(),
                name: form.name.read(cx).value().trim().to_string(),
                sql: form.sql.clone(),
            },
            metadata: QueryMetadata {
                folder: form.folder.read(cx).value().trim().to_string(),
                connection_id: form.connection.clone(),
            },
        };
        let expected = form.expected.clone();
        let tab = form.tab;
        match self.commit_library_query(query.clone(), expected.as_ref()) {
            Ok(()) => {
                if let Some(tab) = tab.and_then(|id| self.tabs.iter_mut().find(|t| t.id == id)) {
                    tab.title = query.snippet.name.clone();
                    self.library.documents.insert(
                        tab.id,
                        SqlDocument::Saved {
                            baseline: query.clone(),
                        },
                    );
                }
                // Rename keeps open bindings current without discarding edited SQL.
                for (id, document) in &mut self.library.documents {
                    if let SqlDocument::Saved { baseline } = document
                        && Some(&*baseline) == expected.as_ref()
                    {
                        *baseline = query.clone();
                        if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == *id) {
                            tab.title = query.snippet.name.clone();
                        }
                    }
                }
                self.library.form = None;
                self.status =
                    "Named query saved locally · association does not connect or execute".into();
                window.focus(&self.focus, cx);
                self.queue_session_save(cx);
            }
            Err(error) => self.fail(format!("{error:#}")),
        }
        cx.notify();
    }

    pub fn dismiss_library(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.library.form.take().is_none() {
            return false;
        }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    fn delete_library_query(&mut self, expected: SavedQuery, cx: &mut Context<Self>) {
        if !self.shared.borrow().writable {
            self.fail("Application data is not writable".into());
            return;
        }
        let mut result = Ok(());
        self.edit_state(|state| result = library::remove_query(state, &expected));
        match result {
            Ok(()) => self.status = "Saved copy removed · open SQL drafts retained".into(),
            Err(error) => self.fail(format!("{error:#}")),
        }
        cx.notify();
    }

    pub fn open_library_file(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_leave() || self.library.file_pending {
            cx.notify();
            return;
        }
        let owner = crate::workspace_model::AsyncOwner {
            route: self.tx.route,
            connection: self.owner.clone(),
        };
        let dialog = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        let tx = self.library.tx.clone();
        let runtime = self.runtime.clone();
        self.library.file_pending = true;
        cx.spawn(async move |_, _| {
            let result = async {
                let Some(path) = dialog.await??.and_then(|paths| paths.into_iter().next()) else {
                    return anyhow::Ok(None);
                };
                Ok(Some(
                    runtime
                        .spawn_blocking(move || library::open_sql_document(&path))
                        .await??,
                ))
            }
            .await
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(FileEvent::Open { owner, result });
        })
        .detach();
        cx.notify();
    }

    pub fn save_library_file(&mut self, save_as: bool, cx: &mut Context<Self>) {
        if !self.library_navigation_allowed() || self.modal_open() {
            return;
        }
        let tab = &self.tabs[self.active_tab];
        let tab_id = tab.id;
        let sql = tab.editor.read(cx).value().to_string();
        let prior = self.library.documents.get(&tab.id).cloned();
        let file = prior
            .clone()
            .filter(|d| matches!(d, SqlDocument::File { .. }) && !save_as);
        let dialog = file.is_none().then(|| {
            cx.prompt_for_new_path(
                std::path::Path::new(std::env::var("HOME").as_deref().unwrap_or(".")),
                Some("query.sql"),
            )
        });
        let tx = self.library.tx.clone();
        let runtime = self.runtime.clone();
        self.library.file_pending = true;
        cx.spawn(async move |_, _| {
            let result = async {
                let path: Option<PathBuf> = if let Some(dialog) = dialog {
                    dialog.await??
                } else {
                    None
                };
                if file.is_none() && path.is_none() {
                    return anyhow::Ok(None);
                }
                Ok(Some(
                    runtime
                        .spawn_blocking(move || match file {
                            Some(document) => library::save_sql_document(&document, &sql),
                            None => library::create_sql_document(&path.unwrap(), &sql),
                        })
                        .await??,
                ))
            }
            .await
            .map_err(|error| format!("{error:#}"));
            let _ = tx.send(FileEvent::Save {
                tab: tab_id,
                prior,
                result,
            });
        })
        .detach();
        cx.notify();
    }

    /// Call from the existing UI poll. No connection/session event can redirect a
    /// completed open into another workspace; a save updates only its original tab.
    pub fn poll_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Ok(event) = self.library.rx.try_recv() {
            self.library.file_pending = false;
            match event {
                FileEvent::CloseChecked {
                    tab,
                    route,
                    prior,
                    current,
                } => {
                    if route == self.tx.route
                        && self.tabs[self.active_tab].id == tab
                        && self.library.documents.get(&tab) == Some(&prior)
                    {
                        self.close_query_checked(Some(current), window, cx);
                    }
                }
                FileEvent::Open { owner, result } => {
                    if owner.route != self.tx.route
                        || owner.connection != self.owner
                        || self.close_requested
                    {
                        self.status =
                            "Workspace changed while choosing SQL file; open it again".into();
                    } else {
                        match result {
                            Ok(Some((sql, document))) => {
                                if self.can_leave() {
                                    self.new_query(Some(sql), window, cx);
                                    let tab = &mut self.tabs[self.active_tab];
                                    if let SqlDocument::File { path, .. } = &document {
                                        tab.title = path
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned();
                                    }
                                    self.library.documents.insert(tab.id, document);
                                    self.status = "File-backed SQL opened · not executed".into();
                                    self.queue_session_save(cx);
                                }
                            }
                            Ok(None) => (),
                            Err(error) => self.fail(error),
                        }
                    }
                }
                FileEvent::Save { tab, prior, result } => match result {
                    Ok(Some(document)) => {
                        if self.tabs.iter().any(|t| t.id == tab)
                            && self.library.documents.get(&tab) == prior.as_ref()
                        {
                            self.library.documents.insert(tab, document);
                        }
                        self.status =
                            "SQL file saved · edits made during saving remain dirty".into();
                        self.queue_session_save(cx);
                    }
                    Ok(None) => (),
                    Err(error) => self.fail(error),
                },
            }
            cx.notify();
        }
    }

    fn library_history_filter(&self, cx: &App) -> anyhow::Result<HistoryFilter> {
        let parse = |input: &Entity<InputState>| -> anyhow::Result<_> {
            let text = input.read(cx).value();
            if text.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(
                    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d")
                        .map_err(|_| anyhow::anyhow!("Use dates in YYYY-MM-DD format (UTC)"))?,
                ))
            }
        };
        let from = parse(&self.library.from)?;
        let through = parse(&self.library.through)?;
        anyhow::ensure!(
            !matches!((from, through), (Some(a), Some(b)) if a > b),
            "From date must not follow Through date"
        );
        Ok(HistoryFilter {
            text: self.library.search.read(cx).value().to_string(),
            connection_id: self.library.connection.clone(),
            from,
            through,
            status: self.library.status,
        })
    }

    pub(crate) fn cancel_history_delete(&mut self) {
        self.library.pending_delete = None;
    }

    fn delete_history_matches(&mut self, cx: &mut Context<Self>) {
        let Some((revision, expected)) = self.library.pending_delete.take() else {
            return;
        };
        let Ok(filter) = self.library_history_filter(cx) else {
            return;
        };
        if filter != expected
            || !self.shared.borrow().writable
            || self.shared.borrow().revision != revision
        {
            self.fail("History or filters changed. Review the matches again.".into());
        } else {
            self.edit_state(|state| state.history.retain(|entry| !filter.matches(entry)));
            self.status = "Matching history entries deleted".into();
        }
        cx.notify();
    }

    pub fn render_library(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.omarchy().clone();
        let saved = self.saved_queries_view;
        let shared = self.shared.borrow();
        let state = &shared.state;
        let enabled = self.library_navigation_allowed();
        // The scroll viewport owns the bounded height; this content column keeps
        // its intrinsic height. Otherwise flexbox squeezes hundreds of cards into
        // one viewport and their text paints over adjacent rows.
        let mut body = column().w_full().flex_shrink_0().p_4().gap_3().debug_selector(||"library-content".into())
            .child(div().flex_shrink_0().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(if saved { "Saved queries" } else { "Query history" }))
            .child(label(if saved { "Stored locally · Open loads SQL into this workspace without connecting or executing" } else { "Stored locally · Open loads SQL into its originating workspace without connecting or executing" }, cx).flex_shrink_0())
            .child(div().w_full().flex_shrink_0().child(ui::input("library-search", &self.library.search, window, cx)));
        if saved {
            let queries = state
                .snippets
                .iter()
                .filter_map(|s| library::saved_query(state, &s.id))
                .filter(|q| library::query_matches(q, &self.library.search.read(cx).value()))
                .collect::<Vec<_>>();
            body = body.child(label(
                format!(
                    "{} of {} saved queries",
                    queries.len(),
                    state.snippets.len()
                ),
                cx,
            ));
            for query in queries {
                let preview = sql_preview(&query.snippet.sql);
                let open = query.snippet.id.clone();
                let rename = open.clone();
                let delete = query.clone();
                let association = query
                    .metadata
                    .connection_id
                    .as_deref()
                    .map(|id| self.connection_label(Some(id)))
                    .unwrap_or_else(|| "No connection association".into());
                body = body.child(
                    column()
                        .flex_shrink_0()
                        .min_h(px(88.))
                        .debug_selector({
                            let id = format!("saved-library-row-{}", query.snippet.id);
                            move || id.clone()
                        })
                        .gap_2()
                        .p_3()
                        .border_b_1()
                        .border_color(theme.divider())
                        .child(
                            row()
                                .flex_shrink_0()
                                .flex_wrap()
                                .child(
                                    div()
                                        .flex_1()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(query.snippet.name.clone()),
                                )
                                .child(
                                    action(
                                        format!("library-open-{open}"),
                                        "Open",
                                        false,
                                        enabled,
                                        cx,
                                        move |s, w, cx| s.open_library_query(&open, w, cx),
                                    )
                                    .accessibility_label(format!(
                                        "Open saved query · {}",
                                        query.snippet.name
                                    ))
                                    .aria_description(preview.clone())
                                    .debug_selector({
                                        let selector =
                                            format!("saved-query-open-{}", query.snippet.id);
                                        move || selector.clone()
                                    }),
                                )
                                .child(
                                    action(
                                        format!("library-rename-{rename}"),
                                        "Rename / organize",
                                        false,
                                        enabled && shared.writable,
                                        cx,
                                        move |s, w, cx| s.rename_library_query(&rename, w, cx),
                                    )
                                    .accessibility_label(format!(
                                        "Rename or organize · {}",
                                        query.snippet.name
                                    ))
                                    .debug_selector({
                                        let selector =
                                            format!("library-rename-{}", query.snippet.id);
                                        move || selector.clone()
                                    }),
                                )
                                .child(crate::view::remove_saved(
                                    format!("library-delete-{}", query.snippet.id),
                                    "Delete saved query",
                                    enabled && shared.writable,
                                    cx,
                                    move |s, _, cx| s.delete_library_query(delete.clone(), cx),
                                )),
                        )
                        .child(label(
                            format!(
                                "Saved copy · {} · {association}",
                                if query.metadata.folder.is_empty() {
                                    "Unfiled"
                                } else {
                                    &query.metadata.folder
                                }
                            ),
                            cx,
                        ))
                        .child(
                            div()
                                .child(crate::sql_editor::preview(preview, &theme))
                                .w_full()
                                .flex_shrink_0()
                                .whitespace_normal()
                                .font_family(theme.mono_font.clone()),
                        ),
                );
            }
        } else {
            let mut ids = state
                .connections
                .iter()
                .map(|p| &p.id)
                .chain(state.history.iter().map(|h| &h.connection_id))
                .chain(self.library.connection.iter())
                .collect::<Vec<_>>();
            ids.sort();
            ids.dedup();
            let mut choices = ids
                .into_iter()
                .map(|id| (Some(id.clone()), self.connection_label(Some(id))))
                .collect::<Vec<_>>();
            choices.sort_by(|a, b| a.1.cmp(&b.1));
            choices.insert(0, (None, "All connections".into()));
            let name = self
                .library
                .connection
                .as_deref()
                .map(|id| self.connection_label(Some(id)))
                .unwrap_or_else(|| "All connections".into());
            let owner = cx.weak_entity();
            let connection = ui::menu(
                "history-connection",
                ui::menu_button("history-connection-trigger", "Connection", name, cx)
                    .max_w(px(220.))
                    .debug_selector(|| "history-connection".into()),
                choices
                    .iter()
                    .map(|(id, name)| {
                        ui::MenuItem::new(name.clone()).checked(id == &self.library.connection)
                    })
                    .collect(),
                move |index, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.cancel_history_delete();
                        s.library.connection = choices[index].0.clone();
                        cx.notify();
                    });
                },
            );
            let statuses = [
                (HistoryStatus::All, "All statuses"),
                (HistoryStatus::Success, "Succeeded"),
                (HistoryStatus::Failure, "Failed"),
            ];
            let owner = cx.weak_entity();
            let status = ui::menu(
                "history-status",
                ui::menu_button(
                    "history-status-trigger",
                    "Query status",
                    statuses
                        .iter()
                        .find(|(s, _)| *s == self.library.status)
                        .unwrap()
                        .1,
                    cx,
                )
                .debug_selector(|| "history-status".into()),
                statuses
                    .iter()
                    .map(|(s, label)| ui::MenuItem::new(*label).checked(self.library.status == *s))
                    .collect(),
                move |index, _, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        s.cancel_history_delete();
                        s.library.status = statuses[index].0;
                        cx.notify();
                    });
                },
            );
            let date_width = px(220.).max(crate::theme_controller::interface_size(cx) * 16.);
            body = body.child(
                row()
                    .flex_shrink_0()
                    .flex_wrap()
                    .gap_2()
                    .child(connection)
                    .child(status)
                    .child(ui::input("history-from", &self.library.from, window, cx).w(date_width))
                    .child(
                        ui::input("history-through", &self.library.through, window, cx)
                            .w(date_width),
                    ),
            );
            match self.library_history_filter(cx) {
                Err(error) => {
                    body = body.child(label(error.to_string(), cx).text_color(theme.danger))
                }
                Ok(filter) => {
                    let entries = library::history_matches(state, &filter).collect::<Vec<_>>();
                    let n = entries.len();
                    let total = state.history.len();
                    let count = if total == 1 {
                        "execution"
                    } else {
                        "executions"
                    };
                    let revision = shared.revision;
                    let mut summary = row()
                        .flex_shrink_0()
                        .child(label(
                            format!(
                                "{n} of {total} {count} · limit {}",
                                rowboat_services::HISTORY_LIMIT
                            ),
                            cx,
                        ))
                        .child(div().flex_1());
                    if shared.writable && n > 0 {
                        if self
                            .library
                            .pending_delete
                            .as_ref()
                            .is_some_and(|(rev, scope)| *rev == revision && scope == &filter)
                        {
                            let label = if total == 1 {
                                "Delete the only history entry".into()
                            } else if n == total {
                                format!("Delete all {n} across connections")
                            } else if n == 1 {
                                "Delete 1 matching entry".into()
                            } else {
                                format!("Delete {n} matching entries")
                            };
                            summary = summary
                                .child(
                                    action(
                                        "confirm-history-delete",
                                        label,
                                        false,
                                        true,
                                        cx,
                                        |s, _, cx| s.delete_history_matches(cx),
                                    )
                                    .debug_selector(|| "confirm-history-delete".into()),
                                )
                                .child(action(
                                    "cancel-history-delete",
                                    "Cancel",
                                    false,
                                    true,
                                    cx,
                                    |s, _, cx| {
                                        s.cancel_history_delete();
                                        cx.notify();
                                    },
                                ));
                        } else {
                            let scope = filter.clone();
                            summary = summary.child(
                                action(
                                    "clear-history",
                                    "Delete matches…",
                                    false,
                                    true,
                                    cx,
                                    move |s, _, cx| {
                                        s.library.pending_delete = Some((revision, scope.clone()));
                                        cx.notify();
                                    },
                                )
                                .debug_selector(|| "clear-history".into()),
                            );
                        }
                    }
                    body = body.child(summary);
                    for entry in entries {
                        let preview = sql_preview(&entry.sql);
                        let status = if entry.error.is_some() {
                            "Failed"
                        } else {
                            "Succeeded"
                        };
                        let timestamp = chrono::DateTime::parse_from_rfc3339(&entry.executed_at)
                            .map(|time| {
                                time.with_timezone(&chrono::Utc)
                                    .format("%Y-%m-%d %H:%M:%S UTC")
                                    .to_string()
                            })
                            .unwrap_or_else(|_| entry.executed_at.clone());
                        let sql = entry.sql.clone();
                        let owner = entry.connection_id.clone();
                        body = body.child(
                            column()
                                .flex_shrink_0()
                                .min_h(px(88.))
                                .debug_selector({ let id = format!("history-library-row-{}",entry.id); move || id.clone() })
                                .gap_2()
                                .p_3()
                                .border_b_1()
                                .border_color(theme.divider())
                                .child(
                                    row()
                                        .flex_shrink_0()
                                        .flex_wrap()
                                        .child(div().font_weight(FontWeight::MEDIUM)
                                            .child(self.connection_label(Some(&entry.connection_id))))
                                        .child(ui::with_tooltip(
                                            label(timestamp, cx).id(format!("history-time-{}",entry.id)),
                                            entry.executed_at.clone(),
                                        ))
                                        .child(label(status, cx)
                                            .when(entry.error.is_some(), |d| d.text_color(theme.danger)))
                                        .child(label(format!("{} ms", entry.elapsed_ms),cx))
                                        .child(div().flex_1())
                                        .child(action(
                                            format!("library-history-{}", entry.id),
                                            "Open",
                                            false,
                                            enabled,
                                            cx,
                                            move |s, _, cx| {
                                                if s.library_navigation_allowed() {
                                                    let _ = s.shell_tx.send(crate::workspace_shell::Command::OpenQuery { owner: Some(owner.clone()), sql: sql.clone(), title: "History query".into() });
                                                    cx.notify();
                                                }
                                            },
                                        ).accessibility_label(format!("Open history query · {} · {} · {status}", self.connection_label(Some(&entry.connection_id)), entry.executed_at))
                                        .aria_description(preview.clone())
                                        .debug_selector({ let selector = format!("history-query-open-{}",entry.id); move || selector.clone() })),
                                )
                                .child(div().child(crate::sql_editor::preview(preview, &theme))
                                    .w_full().flex_shrink_0().whitespace_normal().font_family(theme.mono_font.clone())
                                    .debug_selector({ let id=format!("history-library-preview-{}",entry.id);move ||id.clone() })),
                        );
                    }
                }
            }
        }
        div()
            .id("query-library-scroll")
            .size_full()
            .overflow_y_scroll()
            .debug_selector(|| "library-scroll".into())
            .child(body)
            .into_any_element()
    }

    pub fn render_library_form(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let form = self.library.form.as_ref().unwrap();
        let theme = cx.omarchy().clone();
        let mut choices = vec![(None, "No connection".to_owned())];
        choices.extend(
            self.shared
                .borrow()
                .state
                .connections
                .iter()
                .map(|profile| (Some(profile.id.clone()), profile.name.clone())),
        );
        let selected = form
            .connection
            .as_deref()
            .map(|id| self.connection_label(Some(id)))
            .unwrap_or_else(|| "No connection".into());
        let items = choices
            .iter()
            .map(|(id, name)| ui::MenuItem::new(name.clone()).checked(id == &form.connection))
            .collect();
        let owner = cx.weak_entity();
        let draft = form.name.clone();
        let association = ui::menu(
            "library-association",
            ui::button("association-trigger", "", ui::ButtonVariant::Secondary, cx)
                .accessibility_label("Connection label")
                .debug_selector(|| "library-association".into())
                .w_full()
                .h(px(34.))
                .bg(theme.background)
                .border_color(theme.foreground.opacity(0.16))
                .child(div().flex_1().min_w_0().truncate().child(selected))
                .child(ui::icon(ui::IconName::ChevronDown).size(px(14.))),
            items,
            move |index, _, cx| {
                let _ = owner.update(cx, |s, cx| {
                    if let Some(f) = s.library.form.as_mut().filter(|f| f.name == draft)
                        && let Some((id, _)) = choices.get(index)
                    {
                        f.connection = id.clone();
                        cx.notify();
                    }
                });
            },
        )
        .w_full();
        self.modal(
            "query-library",
            if form.expected.is_some() {
                "Edit saved query"
            } else {
                "Save query as"
            },
            column()
                .id("saved-query-form")
                .w(px(540.))
                .p_5()
                .gap_4()
                .child(
                    column()
                        .gap_1()
                        .child(label("Query name", cx))
                        .child(ui::input("library-name", &form.name, window, cx)),
                )
                .child(
                    row()
                        .gap_3()
                        .items_start()
                        .child(
                            column()
                                .flex_1()
                                .gap_1()
                                .child(label("Folder · optional", cx))
                                .child(ui::input("library-folder", &form.folder, window, cx)),
                        )
                        .child(
                            column()
                                .flex_1()
                                .gap_1()
                                .child(label("Connection label", cx))
                                .child(association),
                        ),
                )
                .child(label(
                    "The label helps you find this query. Opening it never connects or runs SQL.",
                    cx,
                ))
                .child(
                    row()
                        .justify_end()
                        .pt_3()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            action("library-cancel", "Cancel", false, true, cx, |s, w, cx| {
                                s.dismiss_library(w, cx);
                            })
                            .debug_selector(|| "library-cancel".into()),
                        )
                        .child(
                            action(
                                "library-submit",
                                "Save query",
                                true,
                                self.shared.borrow().writable,
                                cx,
                                |s, w, cx| s.submit_library_form(w, cx),
                            )
                            .debug_selector(|| "library-submit".into()),
                        ),
                ),
            cx,
        )
    }
}
