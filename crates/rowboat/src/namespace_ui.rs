//! Explicit explorer/session context, owned by the retained physical workspace.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::*,
    forms,
    view::{action, column, icon, label, row},
};
use gpui_kit::{prelude::*, *};
use rowboat_core::{
    DatabaseCatalog, DatabaseSelection, NamespaceBehavior, NamespaceCatalog, QueryResult,
    Structure, TableInfo,
};
use std::collections::HashMap;

pub(crate) const EXPLORER_PAGE_SIZE: usize = 200;

#[derive(Clone, Copy)]
pub(crate) enum ExplorerItem<'a> {
    Relation(&'a TableInfo),
    Object(&'a rowboat_admin::object_editor::ObjectIdentity),
}
pub(crate) enum ExplorerTarget {
    Relation(rowboat_core::TableRef),
    Object(rowboat_admin::object_editor::ObjectIdentity),
}
impl ExplorerItem<'_> {
    pub(crate) fn group(self) -> usize {
        match self {
            Self::Relation(info) => usize::from(is_view(info)),
            Self::Object(id) => {
                2 + crate::objects_ui::SIDEBAR_OBJECT_KINDS
                    .iter()
                    .position(|(kind, _)| *kind == id.kind)
                    .unwrap_or(0)
            }
        }
    }
    pub(crate) fn label(self) -> String {
        match self {
            Self::Relation(info) => info.table.name.clone(),
            Self::Object(id) => crate::objects_ui::identity_label(id),
        }
    }
    pub(crate) fn target(self) -> ExplorerTarget {
        match self {
            Self::Relation(info) => ExplorerTarget::Relation(info.table.clone()),
            Self::Object(id) => ExplorerTarget::Object(id.clone()),
        }
    }
}

#[derive(Default)]
pub struct NamespaceState {
    pub snapshot: Option<NamespaceCatalog>,
    pub selected: Option<String>,
    pub known: bool,
    pub request: u64,
    pub discovery: Discovery,
    pub verifying_tab: Option<usize>,
    pub picker: Option<Picker>,
    pub collapsed: [bool; 2],
    pub result_context: HashMap<usize, String>,
    pub databases: Option<DatabaseCatalog>,
    database_request: u64,
    pending_database: Option<(u64, u64)>,
}
#[derive(Default, PartialEq, Eq)]
pub enum Discovery {
    #[default]
    Ready,
    Pending,
    Loading,
    Failed,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerKind {
    Namespace,
    Database,
}
pub struct Picker {
    pub filter: Entity<gpui_kit::base::input::InputState>,
    pub cursor: usize,
    scroll: ScrollHandle,
    route: crate::workspace_model::Route,
    epoch: u64,
    _subscription: Subscription,
    pub(crate) kind: PickerKind,
    error: Option<String>,
}
pub enum DatabaseEvent {
    Discovered {
        request: u64,
        result: Option<NamespaceCatalog>,
    },
    Catalog {
        request: u64,
        result: Result<DatabaseCatalog, String>,
    },
    Switched {
        request: u64,
        transaction: Option<bool>,
        result: Result<Box<ConnectedData>, String>,
    },
}
pub struct Loaded {
    reason: LoadReason,
    context_retry: bool,
    context_only: bool,
    context_ms: u64,
    request: u64,
    error: Option<String>,
    result: Result<NamespaceCatalog, String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum LoadReason {
    Select,
    SwitchDatabase,
    Refresh,
    Query(usize),
    TransactionEnd,
}
pub fn is_view(info: &TableInfo) -> bool {
    info.kind
        .as_bytes()
        .windows(4)
        .any(|s| s.eq_ignore_ascii_case(b"view"))
}
impl Workbench {
    /// Discovery uses the workspace's physical session, but never owns the
    /// foreground busy flag. The route, request and SQL context must all match.
    pub(crate) fn discover_explorer(&mut self, cx: &mut Context<Self>) {
        let Some(db) = self.database.clone() else {
            return;
        };
        if self.busy
            || self.close_requested
            || self.transaction
            || !self.transaction_known
            || self.has_row_draft()
            || !self.changes.is_empty()
            || !self.namespace.known
            || self.namespace.discovery == Discovery::Loading
        {
            return;
        }
        self.namespace.request = self.namespace.request.wrapping_add(1);
        let request = self.namespace.request;
        self.namespace.discovery = Discovery::Loading;
        let selected = self.namespace.selected.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(15),
                db.discover_namespace(selected.as_deref()),
            )
            .await
            .ok()
            .and_then(Result::ok);
            let _ = tx.send(Event::DatabaseContext(Box::new(
                DatabaseEvent::Discovered { request, result },
            )));
        });
        cx.notify();
    }
    pub(crate) fn database_selection(&self) -> DatabaseSelection {
        self.profile
            .as_ref()
            .map_or(DatabaseSelection::Unsupported, |p| {
                p.engine.descriptor().database_selection
            })
    }
    pub(crate) fn database_choice_exists(&self, name: &str) -> bool {
        match self.database_selection() {
            DatabaseSelection::Reconnect => self
                .namespace
                .databases
                .as_ref()
                .is_some_and(|c| c.databases.iter().any(|n| n == name)),
            DatabaseSelection::InSession => self
                .namespace
                .snapshot
                .as_ref()
                .is_some_and(|c| c.namespaces.iter().any(|n| n == name)),
            DatabaseSelection::Unsupported => false,
        }
    }
    pub(crate) fn show_databases(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.database_selection() != DatabaseSelection::Reconnect
            || !self.namespace_switch_allowed()
            || self.modal_open()
        {
            return;
        }
        self.show_namespaces(w, cx);
        let Some(picker) = self.namespace.picker.as_mut() else {
            return;
        };
        if picker.kind != PickerKind::Namespace {
            return;
        }
        picker.kind = PickerKind::Database;
        picker.cursor = 0;
        self.namespace.databases = None;
        self.namespace.database_request = self.namespace.database_request.wrapping_add(1);
        let request = self.namespace.database_request;
        let db = self.database.clone().unwrap();
        let tx = self.tx.clone();
        self.busy = true;
        self.status = "Loading accessible databases…".into();
        self.runtime.spawn(async move {
            let result = match tokio::time::timeout(
                std::time::Duration::from_secs(15),
                db.database_catalog(),
            )
            .await
            {
                Ok(result) => result.map_err(|e| format!("{e:#}")),
                Err(_) => Err("Database discovery timed out; reconnect required".into()),
            };
            let _ = tx.send(Event::DatabaseContext(Box::new(DatabaseEvent::Catalog {
                request,
                result,
            })));
        });
        cx.notify();
    }
    fn choose_server_database(
        &mut self,
        name: String,
        new_workspace: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.namespace_switch_allowed() || !self.database_choice_exists(&name) {
            return;
        }
        let Some(picker) = &self.namespace.picker else {
            return;
        };
        if picker.kind != PickerKind::Database
            || picker.route != self.tx.route
            || picker.epoch != self.host_epoch
        {
            return;
        }
        if new_workspace && !self.shared.borrow().writable {
            return;
        }
        self.namespace.picker = None;
        w.focus(&self.focus, cx);
        if new_workspace {
            let _ = self
                .shell_tx
                .send(crate::workspace_shell::Command::OpenDatabase {
                    route: self.tx.route,
                    host_epoch: self.host_epoch,
                    database: name,
                });
            cx.notify();
            return;
        }
        if self
            .namespace
            .snapshot
            .as_ref()
            .is_some_and(|c| c.database == name)
        {
            cx.notify();
            return;
        }
        let mut profile = self.profile.clone().unwrap();
        profile.database = name.clone();
        let password = self.session_password.clone();
        let old = self.database.clone().unwrap();
        self.invalidate_completions(cx);
        self.namespace.database_request = self.namespace.database_request.wrapping_add(1);
        let request = self.namespace.database_request;
        self.namespace.pending_database = Some((request, self.host_epoch));
        self.busy = true;
        self.error = None;
        self.status = format!("Connecting to database {name} · current session retained…");
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let transaction = tokio::time::timeout(std::time::Duration::from_secs(5), old.in_transaction()).await.ok().and_then(Result::ok);
            let result = match transaction {
                Some(false) => match tokio::time::timeout(std::time::Duration::from_secs(20), ConnectedData::open(profile, password, true)).await {
                    Ok(Ok(connected)) if connected.catalog.database == name => Ok(connected),
                    Ok(Ok(_)) => Err("The new connection did not reach the selected database".into()),
                    Ok(Err(e)) => Err(format!("{e:#}")),
                    Err(_) => Err("Database connection timed out after 20 seconds".into()),
                },
                Some(true) => Err("Commit or roll back the active transaction before switching databases".into()),
                None => Err("The current session's transaction state could not be verified; reconnect explicitly".into()),
            };
            let _ = tx.send(Event::DatabaseContext(Box::new(DatabaseEvent::Switched { request, transaction, result })));
        });
        cx.notify();
    }
    pub(crate) fn receive_database_context(
        &mut self,
        event: DatabaseEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            DatabaseEvent::Discovered { request, result } => {
                if request != self.namespace.request
                    || self.namespace.discovery != Discovery::Loading
                {
                    return;
                }
                if let Some(snapshot) = result {
                    if !self.namespace.known
                        || self.namespace.snapshot.as_ref().is_none_or(|old| {
                            old.database != snapshot.database
                                || old.current_schema != snapshot.current_schema
                        })
                    {
                        self.namespace.known = false;
                        self.namespace.discovery = Discovery::Failed;
                        cx.notify();
                        return;
                    }
                    self.namespace.request = self.namespace.request.wrapping_add(1);
                    self.accept_namespace(snapshot, None, cx);
                } else {
                    self.namespace.discovery = Discovery::Failed;
                    if self
                        .database
                        .as_ref()
                        .is_some_and(rowboat_core::Database::is_retired)
                    {
                        self.namespace.known = false;
                    }
                }
            }
            DatabaseEvent::Catalog { request, result } => {
                if request != self.namespace.database_request {
                    return;
                }
                self.busy = false;
                let Some(picker) = &mut self.namespace.picker else {
                    return;
                };
                if picker.kind != PickerKind::Database
                    || picker.route != self.tx.route
                    || picker.epoch != self.host_epoch
                {
                    return;
                }
                match result {
                    Ok(catalog) => {
                        picker.cursor = catalog
                            .databases
                            .iter()
                            .position(|n| n == &catalog.database)
                            .unwrap_or(0);
                        self.namespace.databases = Some(catalog);
                        self.status =
                            "Choose a database · schemas remain independently selectable".into();
                    }
                    Err(error) => {
                        picker.error = Some(error);
                        self.namespace.known = false;
                    }
                }
            }
            DatabaseEvent::Switched {
                request,
                transaction,
                result,
            } => {
                let Some((pending, epoch)) = self.namespace.pending_database else {
                    return;
                };
                if pending != request {
                    return;
                }
                self.namespace.pending_database = None;
                self.busy = false;
                self.transaction_known = transaction.is_some();
                self.transaction = transaction.unwrap_or(false);
                if self.close_requested || epoch != self.host_epoch {
                    return;
                }
                match result {
                    Ok(connected) => {
                        let ConnectedData {
                            file_id,
                            database,
                            catalog,
                            profile,
                            endpoint,
                            password,
                            tunnel,
                        } = *connected;
                        self.session_generation = self.session_generation.wrapping_add(1);
                        self.tx.route.generation = self.session_generation;
                        self.results.reset();
                        self.execution = Default::default();
                        self.query_edit = Default::default();
                        self.objects = Default::default();
                        self.advanced.reset_connection();
                        self.explain = None;
                        self.relationships = None;
                        self.table_tabs = Default::default();
                        self.review_details.clear();
                        self.invalidate_completions(cx);
                        self.database = Some(database);
                        self.view_memory.file_id = file_id;
                        self.endpoint = Some(endpoint);
                        self.tunnel = tunnel;
                        self.session_password = password;
                        self.profile = Some(profile);
                        self.namespace.databases = None;
                        self.accept_namespace(catalog, None, cx);
                        self.error = None;
                        self.status =
                            "Database switched · SQL buffers retained; no SQL replayed".into();
                    }
                    Err(error) => self.fail(format!(
                        "Database switch failed; current session retained: {error}"
                    )),
                }
            }
        }
        cx.notify();
    }
    pub(crate) fn namespace_behavior(&self) -> NamespaceBehavior {
        self.profile
            .as_ref()
            .map_or(NamespaceBehavior::Schemas, |p| {
                p.engine.descriptor().namespaces
            })
    }
    pub fn namespace_scope(&self) -> Option<&str> {
        if self.namespace_behavior() == NamespaceBehavior::Databases {
            self.namespace
                .snapshot
                .as_ref()
                .map(|s| s.database.as_str())
        } else {
            self.namespace.selected.as_deref().or_else(|| {
                self.namespace
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.current_schema.as_deref())
            })
        }
    }
    pub fn namespace_label(&self) -> String {
        let scope = self.namespace_scope().unwrap_or("No namespace");
        format!(
            "{}{}",
            scope,
            if self.namespace.snapshot.is_some() && !self.namespace.known {
                " · unverified"
            } else {
                ""
            }
        )
    }
    pub fn namespace_switch_allowed(&self) -> bool {
        self.database.is_some()
            && self.namespace.discovery == Discovery::Ready
            && self.namespace.known
            && !self.busy
            && !self.transaction
            && self.transaction_known
            && !self.has_row_draft()
            && self.changes.is_empty()
            && !self.close_requested
            && !self.shared.borrow().shell_modal_open
            && (!self.modal_open() || self.namespace.picker.is_some())
    }
    pub fn show_namespaces(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.namespace_switch_allowed() || self.modal_open() {
            return;
        }
        let filter = forms::input("", "Search database / schema…", w, cx);
        filter.update(cx, |e, cx| e.focus(w, cx));
        let subscription = cx.subscribe(
            &filter,
            |s, _, event: &gpui_kit::base::input::InputEvent, cx| {
                if matches!(event, gpui_kit::base::input::InputEvent::Change) {
                    if let Some(p) = s.namespace.picker.as_mut() {
                        p.cursor = 0;
                        p.scroll.set_offset(point(px(0.), px(0.)));
                    }
                    cx.notify();
                }
            },
        );
        let cursor = self
            .namespace
            .snapshot
            .as_ref()
            .and_then(|s| {
                s.namespaces
                    .iter()
                    .position(|n| Some(n.as_str()) == self.namespace_scope())
            })
            .unwrap_or(0);
        self.namespace.picker = Some(Picker {
            filter,
            cursor,
            scroll: ScrollHandle::new(),
            route: self.tx.route,
            epoch: self.host_epoch,
            _subscription: subscription,
            kind: PickerKind::Namespace,
            error: None,
        });
        if let Some(p) = &self.namespace.picker {
            p.scroll.scroll_to_item(cursor % 50);
        }
        cx.notify();
    }
    pub fn namespace_choices(&self, cx: &App) -> Vec<String> {
        let filter = self
            .namespace
            .picker
            .as_ref()
            .map(|p| p.filter.read(cx).value().to_lowercase())
            .unwrap_or_default();
        if self
            .namespace
            .picker
            .as_ref()
            .is_some_and(|p| p.kind == PickerKind::Database)
        {
            return self
                .namespace
                .databases
                .as_ref()
                .map(|c| {
                    c.databases
                        .iter()
                        .filter(|n| n.to_lowercase().contains(&filter))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
        }
        self.namespace
            .snapshot
            .as_ref()
            .map(|s| {
                s.namespaces
                    .iter()
                    .filter(|n| n.to_lowercase().contains(&filter))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn namespace_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) {
        let names = self.namespace_choices(cx);
        let Some(p) = self.namespace.picker.as_mut() else {
            return;
        };
        p.cursor = p.cursor.min(names.len().saturating_sub(1));
        match key {
            "up" => p.cursor = p.cursor.saturating_sub(1),
            "down" => p.cursor = (p.cursor + 1).min(names.len().saturating_sub(1)),
            "home" => p.cursor = 0,
            "end" => p.cursor = names.len().saturating_sub(1),
            "enter" => {
                if let Some(name) = names.get(p.cursor) {
                    self.choose_namespace(name.clone(), false, w, cx);
                }
            }
            _ => {}
        }
        if let Some(p) = &self.namespace.picker {
            p.scroll.scroll_to_item(p.cursor % 50);
        }
        cx.notify();
    }
    pub fn choose_namespace(
        &mut self,
        name: String,
        new_workspace: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .namespace
            .picker
            .as_ref()
            .is_some_and(|p| p.kind == PickerKind::Database)
        {
            self.choose_server_database(name, new_workspace, w, cx);
            return;
        }
        if !self.namespace_switch_allowed() {
            return;
        }
        let Some(p) = self.namespace.picker.as_ref() else {
            return;
        };
        if p.route != self.tx.route
            || p.epoch != self.host_epoch
            || !self
                .namespace
                .snapshot
                .as_ref()
                .is_some_and(|s| s.namespaces.contains(&name))
        {
            return;
        }
        let switches_database = self.namespace_behavior() == NamespaceBehavior::Databases;
        if new_workspace {
            if !switches_database || !self.shared.borrow().writable {
                return;
            }
            let _ = self
                .shell_tx
                .send(crate::workspace_shell::Command::OpenDatabase {
                    route: self.tx.route,
                    host_epoch: self.host_epoch,
                    database: name,
                });
            self.namespace.picker = None;
            w.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        self.namespace.picker = None;
        w.focus(&self.focus, cx);
        self.load_namespace(Some(name), switches_database, cx);
    }
    pub fn load_namespace(
        &mut self,
        selected: Option<String>,
        switch: bool,
        cx: &mut Context<Self>,
    ) {
        if switch && !self.namespace_switch_allowed() {
            return;
        }
        let reason = if switch {
            LoadReason::SwitchDatabase
        } else if selected.is_some() {
            LoadReason::Select
        } else {
            LoadReason::Refresh
        };
        self.start_namespace_load(selected, reason, cx);
    }
    pub(crate) fn reload_namespace(&mut self, cx: &mut Context<Self>) {
        self.start_namespace_load(self.namespace.selected.clone(), LoadReason::Refresh, cx);
    }
    /// Required completion work, not a user context change: close freeze must
    /// not suppress the actual-context read or prepared-cache synchronization.
    /// Keep working preserves `busy` until this request's reply is consumed.
    pub(crate) fn sync_terminal_namespace(&mut self, tab: usize, cx: &mut Context<Self>) {
        self.start_namespace_load(self.namespace.selected.clone(), LoadReason::Query(tab), cx);
    }
    pub(crate) fn sync_transaction_namespace(&mut self, cx: &mut Context<Self>) {
        self.start_namespace_load(
            self.namespace.selected.clone(),
            LoadReason::TransactionEnd,
            cx,
        );
    }
    fn start_namespace_load(
        &mut self,
        selected: Option<String>,
        reason: LoadReason,
        cx: &mut Context<Self>,
    ) {
        if !matches!(reason, LoadReason::Query(_) | LoadReason::TransactionEnd)
            && (self.busy || self.close_requested)
        {
            return;
        }
        self.invalidate_completions(cx);
        let Some(db) = self.database.clone() else {
            return;
        };
        self.namespace.request = self.namespace.request.wrapping_add(1);
        let request = self.namespace.request;
        let tx = self.tx.clone();
        let switch = reason == LoadReason::SwitchDatabase;
        let query_tab = match reason {
            LoadReason::Query(tab) => Some(tab),
            _ => None,
        };
        self.namespace.verifying_tab = query_tab;
        // A picker selection must still exist, even if the user reselects
        // a stale entry. Only a refresh may return to the session default.
        let refresh = !matches!(reason, LoadReason::Select | LoadReason::SwitchDatabase);
        let verify_only = query_tab.is_some() && self.namespace.discovery == Discovery::Failed;
        let context_retry = reason == LoadReason::Refresh
            && !self.namespace.known
            && self.namespace.discovery == Discovery::Failed
            && self.transaction_known
            && self.error.is_some();
        if context_retry {
            self.error = None;
            self.status = "Verifying database context…".into();
        }
        if self.namespace.discovery != Discovery::Ready {
            self.namespace.discovery = Discovery::Loading;
        }
        self.busy = true;
        self.namespace.known = false;
        let started = std::time::Instant::now();
        self.runtime.spawn(async move {
            let error = if switch {
                match selected.as_deref() {
                    Some(name) => db
                        .select_database(name)
                        .await
                        .err()
                        .map(|e| format!("Database switch failed: {e:#}")),
                    None => Some("No database selected".into()),
                }
            } else {
                None
            };
            // Read the actual context even after a rejected USE. Never display the
            // requested name optimistically; transport failure makes it unverified.
            let scope = if db.engine().descriptor().namespaces == NamespaceBehavior::Databases {
                None
            } else {
                selected.as_deref()
            };
            // Bound completion even while the close dialog is waiting for busy
            // work. Core's cancellation lease retires uncertain wire state.
            // A failed Explorer has its own retry. Don't repeat an oversized
            // or denied catalog read for every SQL statement.
            let mut result = match tokio::time::timeout(std::time::Duration::from_secs(15), async {
                if verify_only {
                    db.namespace_context().await
                } else if refresh {
                    db.refresh_namespace(scope).await
                } else {
                    db.namespace_catalog(scope).await
                }
            })
            .await
            {
                Ok(result) => result.map_err(|e| format!("{e:#}")),
                Err(_) => Err("Context refresh timed out; reconnect required".into()),
            };
            // A catalog permission or size limit is not a failed SQL batch.
            // Still require the actual context (including MySQL cache reset).
            let mut context_only = verify_only;
            if result.is_err()
                && refresh
                && !verify_only
                && !db.is_retired()
                && let Ok(Ok(snapshot)) =
                    tokio::time::timeout(std::time::Duration::from_secs(5), db.namespace_context())
                        .await
            {
                context_only = true;
                result = Ok(snapshot);
            }
            let _ = tx.send(Event::Namespace(Box::new(Loaded {
                reason,
                context_retry,
                context_only,
                context_ms: started.elapsed().as_millis() as u64,
                request,
                error,
                result,
            })));
        });
        cx.notify();
    }
    pub fn receive_namespace(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        if loaded.request != self.namespace.request {
            return;
        }
        self.busy = false;
        self.namespace.verifying_tab = None;
        match loaded.result {
            Ok(snapshot) => {
                let prior_scope = if loaded.context_only {
                    self.namespace.selected.clone()
                } else {
                    None
                };
                self.accept_namespace(snapshot, prior_scope, cx);
                if loaded.context_only {
                    self.namespace.discovery = Discovery::Failed;
                }
                if loaded.context_retry {
                    self.status = "Database context verified".into();
                }
                if loaded.reason == LoadReason::TransactionEnd
                    && !self.close_requested
                    && self.table.is_some()
                {
                    // A rejected COMMIT can still end the transaction. Fetch
                    // the surviving rows without dismissing the server error.
                    let error = self.error.take();
                    self.refresh_table(cx);
                    self.error = error;
                }
            }
            Err(error) => {
                self.namespace.known = false;
                self.namespace.discovery = Discovery::Failed;
                let detail = format!("Database/schema context could not be verified: {error}");
                if loaded.reason == LoadReason::TransactionEnd {
                    self.fail_refresh(detail);
                } else {
                    self.fail(detail);
                }
            }
        }
        if let Some(error) = loaded.error {
            self.fail(error);
        }
        if let LoadReason::Query(tab) = loaded.reason
            && let Some(tab) = self.tabs.iter_mut().find(|t| t.id == tab)
            && let Some(progress) = tab.query_progress.as_mut()
        {
            progress.unverified = !self.namespace.known || !self.transaction_known;
            if !progress.previous
                && let Some(timing) = &mut progress.timing
            {
                timing.context_ms = Some(loaded.context_ms);
                timing.total_ms = Some(timing.elapsed());
            }
            if progress.unverified {
                self.status =
                    "Session verification failed · check transaction and database context".into();
            } else if tab.error.is_some() {
                let status = progress.failure_summary();
                self.set_document_status(status);
            } else if let Some(status) = progress.finished_status(&tab.results) {
                self.set_document_status(status);
            }
        }
        cx.notify();
    }
    pub fn accept_namespace(
        &mut self,
        snapshot: NamespaceCatalog,
        selected: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.namespace.discovery = Discovery::Ready;
        let switches_database = self.namespace_behavior() == NamespaceBehavior::Databases;
        let scope = if switches_database {
            Some(snapshot.database.clone())
        } else {
            snapshot
                .table_namespace
                .clone()
                .or(selected)
                .or_else(|| snapshot.current_schema.clone())
        };
        let changed = self.namespace_scope() != scope.as_deref()
            || self
                .namespace
                .snapshot
                .as_ref()
                .is_some_and(|s| s.database != snapshot.database);
        if changed {
            // Only explicit clean switching or a completed SQL batch reaches here.
            // Keep SQL buffers/results, but never relabel an old table as new context.
            if !self.has_row_draft() && self.changes.is_empty() {
                self.table = None;
                self.table_result = QueryResult::default();
                self.structure = Structure::default();
                self.filters = Default::default();
                self.table_tabs = Default::default();
                self.selected = None;
                if self.page == Page::Table {
                    self.page = Page::Query;
                }
            }
            self.objects = Default::default();
            self.advanced.reset_connection();
            self.activity_revision = self.activity_revision.wrapping_add(1);
        }
        // These are live connection copies only; saved source profiles are unchanged.
        if let Some(p) = self.profile.as_mut() {
            p.database = snapshot.database.clone();
        }
        if let Some(p) = self.endpoint.as_mut() {
            p.database = snapshot.database.clone();
        }
        self.palette.relations = Default::default();
        self.catalog = snapshot.tables.clone();
        self.namespace.snapshot = Some(snapshot);
        self.namespace.selected = scope;
        self.namespace.known = true;
        self.namespace.collapsed = [false, false];
        self.select_explorer_page(0);
        self.load_next_sidebar_group(cx);
        cx.notify();
    }
    pub fn scope_catalog(&self, mut catalog: Vec<TableInfo>) -> Vec<TableInfo> {
        if let Some(scope) = self.namespace_scope() {
            catalog.retain(|i| i.table.schema == scope);
        } else if self.namespace.snapshot.is_some() {
            catalog.clear();
        }
        catalog
    }
    pub(crate) fn select_explorer_page(&mut self, page: usize) {
        self.explorer_page = page;
        self.explorer_cursor = page * EXPLORER_PAGE_SIZE;
        self.explorer_reveal = false;
        self.explorer_scroll.set_offset(Default::default());
    }
    pub(crate) fn explorer_items(&self, cx: &App) -> Vec<ExplorerItem<'_>> {
        let filter = self.explorer_filter.read(cx).value().to_lowercase();
        let mut items = self
            .catalog
            .iter()
            .filter(|i| {
                !self.namespace.collapsed[usize::from(is_view(i))]
                    && (filter.is_empty()
                        || format!("{}.{}", i.table.schema, i.table.name)
                            .to_lowercase()
                            .contains(&filter))
            })
            .map(ExplorerItem::Relation)
            .collect::<Vec<_>>();
        // Keep the hot path (typing in SQL with a large Explorer) allocation
        // free per relation; sort borrowed names instead of cloning every row.
        items.sort_by(|a, b| match (a, b) {
            (ExplorerItem::Relation(a), ExplorerItem::Relation(b)) => is_view(a)
                .cmp(&is_view(b))
                .then_with(|| a.table.name.cmp(&b.table.name)),
            _ => unreachable!(),
        });
        let relations = items.len();
        for (_, group) in self
            .sidebar_groups()
            .filter(|(_, group)| group.sidebar_expanded)
        {
            if let Some(Ok(objects)) = &group.result {
                items.extend(
                    objects
                        .iter()
                        .filter(|id| {
                            format!("{}.{}", id.schema, crate::objects_ui::identity_label(id))
                                .to_lowercase()
                                .contains(&filter)
                        })
                        .map(ExplorerItem::Object),
                );
            }
        }
        items[relations..].sort_by_cached_key(|item| (item.group(), item.label()));
        items
    }
    pub(crate) fn open_explorer_target(
        &mut self,
        target: ExplorerTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            ExplorerTarget::Relation(table) => self.open_table(table, cx),
            ExplorerTarget::Object(id) => self.inspect_object(id, window, cx),
        }
    }
    pub fn render_namespace_selector(&self, cx: &mut Context<Self>) -> AnyElement {
        let behavior = self.namespace_behavior();
        column()
            .flex_shrink_0()
            .pt(px(18.))
            .px_3()
            .gap_1()
            .mb_2()
            .when(
                self.database_selection() == DatabaseSelection::Reconnect,
                |d| {
                    d.child(label("Database · connection", cx)).child(
                        action(
                            "database-selector",
                            "",
                            false,
                            self.namespace_switch_allowed(),
                            cx,
                            |s, w, cx| s.show_databases(w, cx),
                        )
                        .justify_start()
                        .w_full()
                        .overflow_hidden()
                        .child(icon(ui::IconName::Database).size(px(14.)))
                        .child(
                            div().flex_1().min_w_0().truncate().child(
                                self.namespace
                                    .snapshot
                                    .as_ref()
                                    .map(|c| c.database.clone())
                                    .unwrap_or_else(|| "No database".into()),
                            ),
                        )
                        .child(icon(ui::IconName::ChevronDown).size(px(12.)))
                        .debug_selector(|| "database-selector".into()),
                    )
                },
            )
            .when(behavior != NamespaceBehavior::AttachedDatabases, |d| {
                d.child(label(
                    if behavior == NamespaceBehavior::Schemas {
                        "Schema · explorer only"
                    } else {
                        "Database · SQL context"
                    },
                    cx,
                ))
            })
            .child(
                action(
                    "namespace-selector",
                    "",
                    false,
                    self.namespace_switch_allowed(),
                    cx,
                    |s, w, cx| s.show_namespaces(w, cx),
                )
                .accessibility_label(self.namespace_label())
                .justify_start()
                .px_1()
                .gap(px(11.))
                .child(icon(ui::IconName::Database))
                .child(ui::with_tooltip(
                    div()
                        .id("namespace-name")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.omarchy().foreground)
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(self.namespace_label()),
                    self.namespace_label(),
                ))
                .child(icon(ui::IconName::ChevronDown).size(px(12.)))
                .w_full()
                .overflow_hidden()
                .debug_selector(|| "namespace-selector".into()),
            )
            .into_any_element()
    }
    pub fn render_namespaces(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(p) = &self.namespace.picker else {
            return div().into_any_element();
        };
        let reconnect = p.kind == PickerKind::Database;
        let switches_database =
            reconnect || self.namespace_behavior() == NamespaceBehavior::Databases;
        let names = self.namespace_choices(cx);
        let cursor = p.cursor.min(names.len().saturating_sub(1));
        let selected = names.get(cursor).cloned();
        let mut list = column().gap_1();
        let start = cursor / 50 * 50;
        for (index, name) in names.iter().enumerate().skip(start).take(50) {
            let name = name.clone();
            list = list.child(
                action(
                    ("namespace", index),
                    name,
                    false,
                    self.namespace_switch_allowed(),
                    cx,
                    move |s, _, cx| {
                        if let Some(p) = s.namespace.picker.as_mut() {
                            p.cursor = index;
                        }
                        cx.notify();
                    },
                )
                .selected(index == cursor)
                .flex_shrink_0()
                .justify_start()
                .w_full(),
            );
        }
        let title = if switches_database {
            "Choose database"
        } else if self.namespace_behavior() == NamespaceBehavior::Schemas {
            "Choose explorer schema"
        } else {
            "Choose attached database"
        };
        self.modal("namespace", title, column()
                .w(px(540.))
                .p_4()
                .gap_2()
                .child(label(
                    if reconnect {
                        "Opens a new PostgreSQL session. SQL buffers stay open; the current connection is kept if switching fails."
                    } else if switches_database {
                        "Changes this session's SQL database using USE."
                    } else {
                        "Filters explorer only. SQL name-resolution order stays unchanged."
                    },
                    cx,
                ))
                .when_some(p.error.clone(), |d, error| d.child(label(error, cx)))
                .when(reconnect && self.busy, |d| d.child(label("Loading accessible databases…", cx)))
                .child(
                    div()
                        .key_context("RowboatNamespace")
                        .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                            if matches!(
                                e.keystroke.key.as_str(),
                                "up" | "down" | "home" | "end" | "enter"
                            ) && !e.keystroke.modifiers.modified()
                            {
                                s.namespace_key(&e.keystroke.key, w, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .child(ui::input("namespace-search", &p.filter, w, cx)),
                )
                .child(label(
                    format!(
                        "{} {} · ↑/↓ choose · Enter select · page {}",
                        names.len(),
                        if names.len()==1 {"match"} else {"matches"},
                        cursor / 50 + 1
                    ),
                    cx,
                ))
                .child(
                    div().relative().child(list.id("namespace-list")
                        .track_scroll(&p.scroll)
                        .max_h((w.viewport_size().height - px(400.)).clamp(px(60.), px(210.)))
                        .overflow_y_scroll()).child(ui::thumb("namespace-thumb",&p.scroll,w,cx)),
                )
                .when(names.len() > 50, |d| {
                    d.child(
                        row()
                            .child(action(
                                "namespace-prev",
                                "Previous",
                                false,
                                start > 0,
                                cx,
                                move |s, _, cx| {
                                    if let Some(p) = s.namespace.picker.as_mut() {
                                        p.cursor = start.saturating_sub(50);
                                        p.scroll.set_offset(point(px(0.), px(0.)));
                                    }
                                    cx.notify();
                                },
                            ))
                            .child(action(
                                "namespace-next",
                                "Next",
                                false,
                                start + 50 < names.len(),
                                cx,
                                move |s, _, cx| {
                                    if let Some(p) = s.namespace.picker.as_mut() {
                                        p.cursor = start + 50;
                                        p.scroll.set_offset(point(px(0.), px(0.)));
                                    }
                                    cx.notify();
                                },
                            )),
                    )
                })
                .child(
                    row()
                        .flex_wrap()
                        .child(action(
                            "namespace-apply",
                            if reconnect {
                                "Switch database"
                            } else if switches_database {
                                "Use database"
                            } else {
                                "Show namespace"
                            },
                            true,
                            selected.is_some() && self.namespace_switch_allowed(),
                            cx,
                            {
                                let name = selected.clone();
                                move |s, w, cx| {
                                    if let Some(name) = &name {
                                        s.choose_namespace(name.clone(), false, w, cx);
                                    }
                                }
                            },
                        ))
                        .when(switches_database, |d| {
                            d.child(action(
                                "namespace-new-workspace",
                                "Open database in new workspace",
                                false,
                                selected.is_some()
                                    && self.namespace_switch_allowed()
                                    && self.shared.borrow().writable,
                                cx,
                                move |s, w, cx| {
                                    if let Some(name) = &selected {
                                        s.choose_namespace(name.clone(), true, w, cx);
                                    }
                                },
                            ))
                        }),
                ), cx)
    }
}
