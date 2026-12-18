//! Window shell: retained workspace entities, one shared state/recovery writer.
#[path = "connection_manager_ui.rs"]
mod connection_manager_ui;
#[path = "live_diff_ui.rs"]
mod live_diff_ui;
#[path = "restore_coordinator.rs"]
mod restore_coordinator;
use crate::ui::{self, ActiveTheme};
use crate::{
    app::{Startup, Workbench},
    session::{SessionState, TabBuffer, WorkspaceBuffer},
    workspace_model::CloseState,
    workspace_shared::{Shared, SharedState},
    workspace_storage::{Event, Write, Writers},
};
use gpui_kit::{prelude::*, *};
use rowboat_core::ConnectionProfile;
use rowboat_services::AppState;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

pub struct WorkspaceInit {
    pub id: u64,
    pub owner: Option<String>,
    pub shared: Shared,
    pub shell_tx: mpsc::Sender<Command>,
}
pub(crate) fn satellite_min_size() -> Size<Pixels> {
    // The workspace split requires 190px of sidebar and 600px of content.
    // Keep the host wide enough that right-aligned toolbar menus remain reachable.
    size(px(800.), px(480.))
}
pub enum Command {
    Activate {
        route: crate::workspace_model::Route,
        host_epoch: u64,
        target: u64,
    },
    Connections {
        new_connection: bool,
    },
    ProfileRemoved {
        request: uuid::Uuid,
        result: Result<(), String>,
    },
    RestoreFile {
        route: crate::workspace_model::Route,
        endpoint: Box<ConnectionProfile>,
        path: std::path::PathBuf,
    },
    RestoreCompleted {
        id: uuid::Uuid,
        attempted: bool,
        result: Result<String, String>,
    },
    PersistConnectionRecovery {
        route: crate::workspace_model::Route,
        request: uuid::Uuid,
        ack: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
    OpenDatabase {
        route: crate::workspace_model::Route,
        host_epoch: u64,
        database: String,
    },
    PersistApply {
        route: crate::workspace_model::Route,
        marker: String,
        ack: tokio::sync::oneshot::Sender<Result<(), String>>,
    },
    SaveProfile {
        route: crate::workspace_model::Route,
        save: Box<crate::app::ProfileSave>,
    },
    OpenWindow {
        profile: Box<ConnectionProfile>,
    },
    CloseWindowWorkspace {
        id: u64,
        host_epoch: u64,
    },
    Move {
        route: crate::workspace_model::Route,
        host_epoch: u64,
    },
    Open {
        profile: Option<Box<ConnectionProfile>>,
        password: Option<String>,
    },
    OpenQuery {
        owner: Option<String>,
        sql: String,
        title: String,
    },
}
struct Workspace {
    id: u64,
    entity: Entity<Workbench>,
    _observer: Subscription,
    host: Option<AnyWindowHandle>,
}
impl Workspace {
    fn update_in<R>(
        &self,
        window: &mut Window,
        cx: &mut App,
        f: impl FnOnce(&mut Workbench, &mut Window, &mut Context<Workbench>) -> R,
    ) -> Option<R> {
        if let Some(host) = self.host {
            host.update(cx, |_, w, cx| self.entity.update(cx, |s, cx| f(s, w, cx)))
                .ok()
        } else {
            Some(self.entity.update(cx, |s, cx| f(s, window, cx)))
        }
    }
}
struct Archived {
    owner: Option<String>,
    tabs: Vec<TabBuffer>,
    layout: WorkspaceBuffer,
}
struct PendingApply {
    revision: u64,
    route: crate::workspace_model::Route,
    marker: Checkpoint,
    ack: tokio::sync::oneshot::Sender<Result<(), String>>,
}
enum Checkpoint {
    Apply(String),
    Connection(uuid::Uuid),
}
impl Checkpoint {
    fn matches(&self, workspace: &Workbench) -> bool {
        match self {
            Self::Apply(marker) => workspace.has_apply_marker(marker),
            Self::Connection(request) => workspace.connection_flow.replacement == Some(*request),
        }
    }
}
#[derive(Clone, Copy)]
enum Closing {
    Window,
    Workspace(u64),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum CloseChoice {
    Keep,
    Discard,
    WithoutRecovery,
}
pub struct WorkspaceShell {
    connection_manager: Option<connection_manager_ui::Manager>,
    restore: Option<restore_coordinator::RestoreLease>,
    live_diff: Option<live_diff_ui::LiveDiffDialog>,
    runtime: tokio::runtime::Handle,
    shared: Shared,
    shortcut_bindings: BTreeMap<String, String>,
    workspaces: Vec<Workspace>,
    ownership: crate::workspace_model::WindowOwnership,
    archived: Vec<Archived>,
    active: u64,
    next_workspace: u64,
    commands: mpsc::Receiver<Command>,
    command_tx: mpsc::Sender<Command>,
    events: mpsc::Receiver<Event>,
    recovery_tx: tokio::sync::mpsc::UnboundedSender<Write<SessionState>>,
    shutting_down: bool,
    writers_stopped: usize,
    recovery_writable: bool,
    recovery_revision: u64,
    recovery_saved: u64,
    pending_applies: Vec<PendingApply>,
    last_snapshot: Option<SessionState>,
    shutdown_snapshot: Option<SessionState>,
    last_save: Instant,
    storage_access: crate::workspace_shared::StorageReadiness,
    recovery_loaded: Option<SessionState>,
    initialized: bool,
    startup: Option<Startup>,
    closing: Option<Closing>,
    closing_after_save: bool,
    closing_silent: bool,
    close_choice: Option<CloseChoice>,
    close_authorized: Option<CloseState>,
    close_discard_evidence: Option<Vec<(u64, String)>>,
    pending_close_checkpoint: bool,
    error: Option<String>,
    focus: FocusHandle,
    modal_focus: FocusHandle,
    dialogs: crate::dialog::DialogLayout,
    _poll: Task<()>,
}
impl WorkspaceShell {
    fn open_window_workspace(
        &mut self,
        profile: ConnectionProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !crate::workspace_model::workspace_commands_allowed(
            self.initialized,
            self.closing.is_some()
                || self.restore.is_some()
                || self.connection_manager_blocks_workspaces(),
        ) {
            return;
        }
        // A profile already hosted anywhere is activated, never connected a second time.
        if let Some(existing) = self.ownership.find(&Some(profile.id.clone())) {
            self.activate(existing, window, cx);
            return;
        }
        let id = self.next_workspace;
        self.next_workspace += 1;
        let owner = Some(profile.id.clone());
        let archive = self.archived.iter().find(|a| a.owner == owner);
        let tabs = archive.map(|a| a.tabs.clone()).unwrap_or_default();
        let layout = archive.map(|a| a.layout.clone());
        let init = WorkspaceInit {
            id,
            owner: owner.clone(),
            shared: self.shared.clone(),
            shell_tx: self.command_tx.clone(),
        };
        let runtime = self.runtime.clone();
        let close_tx = self.command_tx.clone();
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some(format!("Rowboat — {}", profile.name).into()),
                ..Default::default()
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1280.), px(860.)),
                cx,
            ))),
            window_min_size: Some(size(px(960.), px(640.))),
            ..Default::default()
        };
        match gpui_kit::open_window(options, cx, move |w, cx| {
            let entity = cx.new(|cx| Workbench::new(runtime, Startup::default(), init, w, cx));
            entity.update(cx, |s, cx| {
                s.profile = Some(profile.clone());
                s.restore_buffers(tabs, layout, w, cx);
                s.edit_connection(Some(profile), w, cx);
            });
            w.on_window_should_close(cx, move |_, _| {
                let _ = close_tx.send(Command::CloseWindowWorkspace { id, host_epoch: 0 });
                false
            });
            entity
        }) {
            Ok((host, entity)) => {
                self.ownership.claim(owner.clone(), id);
                self.archived.retain(|a| a.owner != owner);
                let observer = cx.observe(&entity, |_, _, cx| cx.notify());
                self.workspaces.push(Workspace {
                    id,
                    entity,
                    host: Some(host),
                    _observer: observer,
                });
                self.shared.borrow_mut().active_workspace = id;
            }
            Err(error) => self.error = Some(format!("Could not open workspace window: {error:#}")),
        }
        cx.notify();
    }
    pub fn new(
        runtime: tokio::runtime::Handle,
        startup: Startup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let writers = Writers::spawn(&runtime);
        Self::with_writers(runtime, startup, writers, window, cx)
    }
    pub(crate) fn with_writers(
        runtime: tokio::runtime::Handle,
        startup: Startup,
        writers: Writers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (command_tx, commands) = mpsc::channel();
        crate::theme_controller::ensure(cx);
        cx.observe_window_appearance(window, |_, window, cx| {
            crate::theme_controller::appearance_changed(window.appearance(), cx);
        })
        .detach();
        let Writers {
            state: save,
            recovery: recovery_tx,
            events,
        } = writers;
        let shared = Rc::new(RefCell::new(SharedState {
            state: AppState::default(),
            writable: false,
            revision: 0,
            saved_revision: 0,
            next_tab: 0,
            active_workspace: 0,
            palette: Default::default(),
            shell_modal_open: false,
            save,
        }));
        let poll = cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
                let Some(this) = this.upgrade() else {
                    break;
                };
                let _ = this.update_in(cx, |this, w, cx| this.poll(w, cx));
            }
        });
        let focus = cx.focus_handle();
        let entity = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = entity.update(cx, |s, cx| s.request_close(Closing::Window, window, cx));
            false
        });
        Self {
            connection_manager: None,
            restore: None,
            live_diff: None,
            runtime,
            shared,
            shortcut_bindings: rowboat_services::default_shortcuts(),
            workspaces: vec![],
            ownership: Default::default(),
            archived: vec![],
            active: 0,
            next_workspace: 1,
            commands,
            command_tx,
            events,
            recovery_tx,
            shutting_down: false,
            writers_stopped: 0,
            recovery_writable: false,
            recovery_revision: 0,
            recovery_saved: 0,
            pending_applies: Vec::new(),
            last_snapshot: None,
            shutdown_snapshot: None,
            last_save: Instant::now(),
            storage_access: Default::default(),
            recovery_loaded: None,
            initialized: false,
            startup: Some(startup),
            closing: None,
            closing_after_save: false,
            closing_silent: false,
            close_choice: None,
            close_authorized: None,
            close_discard_evidence: None,
            pending_close_checkpoint: false,
            error: None,
            focus,
            modal_focus: cx.focus_handle(),
            dialogs: Default::default(),
            _poll: poll,
        }
    }
    fn create_workspace(
        &mut self,
        owner: Option<String>,
        tabs: Vec<TabBuffer>,
        layout: Option<WorkspaceBuffer>,
        startup: Startup,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        if let Some(existing) = self.ownership.find(&owner) {
            return existing;
        }
        if !self.connection_manager_blocks_workspaces() {
            self.connection_manager = None;
        }
        let id = self.next_workspace;
        self.next_workspace += 1;
        let init = WorkspaceInit {
            id,
            owner: owner.clone(),
            shared: self.shared.clone(),
            shell_tx: self.command_tx.clone(),
        };
        let entity = cx.new(|cx| Workbench::new(self.runtime.clone(), startup, init, window, cx));
        let profile = owner.as_ref().and_then(|id| {
            self.shared
                .borrow()
                .state
                .connections
                .iter()
                .find(|p| &p.id == id)
                .cloned()
        });
        entity.update(cx, |s, cx| {
            s.in_shell = true;
            s.profile = profile;
            s.restore_buffers(tabs, layout, window, cx);
        });
        let observer = cx.observe(&entity, |_, _, cx| cx.notify());
        self.workspaces.push(Workspace {
            id,
            entity,
            _observer: observer,
            host: None,
        });
        self.ownership.claim(owner, id);
        id
    }
    #[cfg(test)]
    #[allow(dead_code)] // Called by the isolated actual-GPUI harness.
    pub(crate) fn test_tick(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Entity<Workbench>> {
        self.poll(w, cx);
        self.workspaces.iter().map(|w| w.entity.clone()).collect()
    }
    #[cfg(test)]
    #[allow(dead_code)] // Real close request, exposed to the isolated GPUI harness.
    pub(crate) fn test_close_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.request_close(Closing::Window, w, cx);
    }
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn test_close_workspace(&mut self, id: u64, w: &mut Window, cx: &mut Context<Self>) {
        self.request_close(Closing::Workspace(id), w, cx);
    }
    #[cfg(test)]
    #[allow(dead_code)]
    pub(crate) fn test_defer_autosave(&mut self) {
        self.last_save = Instant::now() + Duration::from_secs(3600);
    }
    fn initialize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.initialized || !self.storage_access.complete() || self.recovery_loaded.is_none() {
            return;
        }
        self.initialized = true;
        let recovery = self.recovery_loaded.take().unwrap();
        self.recovery_writable = self.storage_access.writable();
        self.shared.borrow_mut().writable = self.storage_access.writable();
        self.shared.borrow_mut().next_tab = recovery
            .tabs
            .iter()
            .map(|t| t.id)
            .max()
            .map_or(0, |id| id + 1);
        let mut startup = self.startup.take().unwrap_or_default();
        let startup_owner = startup.connection.as_ref().and_then(|name| {
            self.shared
                .borrow()
                .state
                .connections
                .iter()
                .find(|p| &p.id == name || &p.name == name)
                .map(|p| p.id.clone())
        });
        let has_startup = startup.sql.is_some() || startup.connection.is_some();
        let active_owner = recovery
            .tabs
            .iter()
            .find(|t| t.id == recovery.active_tab)
            .and_then(|t| t.connection_id.clone());
        // Preserve the strip order recorded by snapshot(), including unassigned
        // drafts; a profile's UUID is unrelated to where its tab belongs.
        let mut groups: BTreeMap<Option<String>, Vec<TabBuffer>> = BTreeMap::new();
        for tab in recovery.tabs {
            groups
                .entry(tab.connection_id.clone())
                .or_default()
                .push(tab);
        }
        if has_startup {
            groups.entry(startup_owner.clone()).or_default();
        }
        let mut ordered = Vec::new();
        for layout in &recovery.workspaces {
            if let Some(group) = groups.remove_entry(&layout.connection_id) {
                ordered.push(group);
            }
        }
        ordered.extend(groups);
        for (owner, tabs) in ordered {
            let layout = recovery
                .workspaces
                .iter()
                .find(|w| w.connection_id == owner)
                .cloned();
            let selected_startup = has_startup && owner == startup_owner;
            if layout.as_ref().is_some_and(|l| !l.open) && !selected_startup {
                self.archived.push(Archived {
                    owner,
                    tabs,
                    layout: layout.unwrap(),
                });
                continue;
            }
            let config = if selected_startup {
                std::mem::take(&mut startup)
            } else {
                Startup::default()
            };
            let id = self.create_workspace(owner.clone(), tabs, layout, config, window, cx);
            if (has_startup && owner == startup_owner) || (!has_startup && owner == active_owner) {
                self.active = id;
            }
        }
        if self.workspaces.is_empty() {
            self.active = 0;
            self.ensure_connection_manager(window, cx);
            cx.notify();
            return;
        }
        if !self.workspaces.iter().any(|w| w.id == self.active) {
            self.active = self.workspaces[0].id;
        }
        self.activate(self.active, window, cx);
    }
    fn activate(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some() || self.connection_manager_blocks_workspaces() {
            return;
        }
        if let Some(workspace) = self.workspaces.iter().find(|w| w.id == id) {
            if let Some(host) = workspace.host {
                let entity = workspace.entity.clone();
                self.shared.borrow_mut().active_workspace = id;
                let _ = host.update(cx, |_, w, cx| {
                    w.activate_window();
                    let focus = entity.read(cx).focus.clone();
                    w.focus(&focus, cx);
                });
                return;
            }
            if self.connection_manager.take().is_some() {
                self.shared.borrow_mut().shell_modal_open = false;
            }
            self.active = id;
            self.shared.borrow_mut().active_workspace = id;
            workspace
                .entity
                .update(cx, |s, cx| window.focus(&s.focus, cx));
            cx.notify();
        }
    }
    fn open(
        &mut self,
        profile: Option<ConnectionProfile>,
        password: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !crate::workspace_model::workspace_commands_allowed(
            self.initialized,
            self.closing.is_some()
                || self.restore.is_some()
                || self.connection_manager_blocks_workspaces(),
        ) {
            return;
        }
        let owner = profile.as_ref().map(|p| p.id.clone());
        let existing = self.ownership.find(&owner);
        let id = existing.unwrap_or_else(|| {
            let archive = self
                .archived
                .iter()
                .position(|a| a.owner == owner)
                .map(|i| self.archived.remove(i));
            let (tabs, layout) = archive
                .map(|a| (a.tabs, Some(a.layout)))
                .unwrap_or_default();
            self.create_workspace(owner, tabs, layout, Startup::default(), window, cx)
        });
        self.activate(id, window, cx);
        let workspace = self.workspaces.iter().find(|w| w.id == id).unwrap();
        workspace.update_in(window, cx, |s, window, cx| {
            if !s.transaction_known && !s.busy && s.form.is_none() {
                s.connection_settings(window, cx);
                return;
            }
            if s.database.is_some() || s.busy || s.form.is_some() {
                return;
            }
            if let (Some(p), Some(password)) = (&profile, password) {
                s.passwords.insert(p.id.clone(), password);
            }
            s.edit_connection(profile, window, cx);
        });
    }
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shared.borrow_mut().shell_modal_open = self.live_diff.is_some()
            || self.closing.is_some()
            || self.restore.is_some()
            || self.connection_manager_blocks_workspaces();
        let preferences = self.shared.borrow().state.preferences.clone();
        match crate::preferences_ui::bind_shortcuts(&self.shortcut_bindings, &preferences, cx) {
            Ok(bindings) => self.shortcut_bindings = bindings,
            Err(e) => self.error = Some(format!("Unable to apply keyboard preferences: {e:#}")),
        }
        self.poll_live_diff(window, cx);
        for event in self.events.try_iter().collect::<Vec<_>>() {
            match event {
                Event::WriterStopped => {
                    self.writers_stopped += 1;
                    if !self.shutting_down {
                        self.recovery_writable = false;
                        self.shared.borrow_mut().writable = false;
                        self.pause_close(cx);
                        self.error =
                            Some("Recovery writer stopped before closing completed".into());
                    }
                }
                Event::StateLoaded(result) => {
                    self.storage_access.state = Some(result.is_ok());
                    match result {
                        Ok(state) => {
                            let mut shared = self.shared.borrow_mut();
                            shared.state = *state;
                            shared.writable = false;
                        }
                        Err(e) => {
                            self.error = Some(format!(
                                "Application state unavailable: {e}. Profile/history and SQL recovery writes are disabled; existing files are preserved."
                            ))
                        }
                    }
                }
                Event::RecoveryLoaded(result) => match result {
                    Ok(state) => {
                        self.recovery_loaded = Some(state);
                        self.storage_access.locked_recovery = Some(true);
                    }
                    Err(e) => {
                        self.recovery_loaded = Some(SessionState::default());
                        self.storage_access.locked_recovery = Some(false);
                        self.error = Some(format!(
                            "Exclusive SQL recovery unavailable: {e}. Profile/history and SQL recovery writes are disabled; existing files are preserved."
                        ));
                    }
                },
                Event::StateSaved(revision, result) => match result {
                    Ok(()) => self.shared.borrow_mut().saved_revision = revision,
                    Err(e) => {
                        self.shared.borrow_mut().writable = false;
                        if !self.shutting_down {
                            self.pause_close(cx);
                        }
                        self.error = Some(format!("Application state save failed: {e}"));
                    }
                },
                Event::RecoverySaved(revision, result) => match result {
                    Ok(()) => self.recovery_saved = revision,
                    Err(e) => {
                        self.recovery_writable = false;
                        self.shared.borrow_mut().writable = false;
                        if !self.shutting_down {
                            self.pause_close(cx);
                        }
                        self.error = Some(format!("SQL recovery save failed: {e}"));
                    }
                },
            }
            cx.notify();
        }
        crate::theme_controller::sync(&self.shared.borrow().state.preferences, cx);
        self.initialize(window, cx);
        for command in self.commands.try_iter().collect::<Vec<_>>() {
            if self.reject_during_restore(&command, cx) {
                match command {
                    Command::PersistApply { ack, .. }
                    | Command::PersistConnectionRecovery { ack, .. } => {
                        let _ = ack.send(Err("Wait for SQLite restore to finish".into()));
                    }
                    Command::SaveProfile { route, .. } => {
                        if let Some(w) = self
                            .workspaces
                            .iter()
                            .find(|w| w.entity.read(cx).tx.route == route)
                        {
                            w.entity.update(cx, |s, cx| {
                                s.busy = false;
                                s.fail("Wait for SQLite restore to finish".into());
                                cx.notify();
                            });
                        }
                    }
                    Command::RestoreFile { route, .. } => {
                        self.reject_restore(route, "Another restore is already running".into(), cx)
                    }
                    _ => {}
                }
                continue;
            }
            match command {
                Command::Connections { new_connection } => {
                    self.show_connection_manager(window, cx);
                    if new_connection {
                        self.manager_edit(None, window, cx);
                    }
                }
                Command::ProfileRemoved { request, result } => {
                    self.manager_removed(request, result, window, cx)
                }
                Command::RestoreFile {
                    route,
                    endpoint,
                    path,
                } => {
                    self.begin_file_restore(route, *endpoint, path, window, cx);
                }
                Command::RestoreCompleted {
                    id,
                    attempted,
                    result,
                } => {
                    self.finish_file_restore(id, attempted, result, window, cx);
                }
                Command::PersistConnectionRecovery {
                    route,
                    request,
                    ack,
                } => {
                    let marker = Checkpoint::Connection(request);
                    if !self.recovery_writable
                        || self.closing.is_some()
                        || !self.workspaces.iter().any(|w| {
                            let s = w.entity.read(cx);
                            s.tx.route == route && marker.matches(s)
                        })
                    {
                        let _ = ack.send(Err(
                            "Recovery storage unavailable, closing, or replacement owner changed"
                                .into(),
                        ));
                    } else {
                        self.save_recovery(cx);
                        self.pending_applies.push(PendingApply {
                            revision: self.recovery_revision,
                            route,
                            marker,
                            ack,
                        });
                    }
                }
                Command::PersistApply { route, marker, ack } => {
                    if !self.recovery_writable
                        || self.closing.is_some()
                        || !self.workspaces.iter().any(|w| {
                            w.entity.read(cx).tx.route == route
                                && w.entity.read(cx).has_apply_marker(&marker)
                        })
                    {
                        let _ = ack.send(Err(
                            "Recovery storage unavailable, closing, or Apply owner changed".into(),
                        ));
                    } else {
                        self.save_recovery(cx);
                        self.pending_applies.push(PendingApply {
                            revision: self.recovery_revision,
                            route,
                            marker: Checkpoint::Apply(marker),
                            ack,
                        });
                    }
                }
                Command::SaveProfile { route, save } => {
                    if self.manager_save(route, &save, cx) {
                        continue;
                    }
                    if let Some(workspace) =
                        self.workspaces.iter().find(|w| w.id == route.workspace)
                    {
                        let state = workspace.entity.read(cx);
                        if state.tx.route != route {
                            continue;
                        }
                        let previous = state.owner.clone();
                        let assigned = Some(save.profile.id.clone());
                        let result = if self.closing.is_some()
                            || self.connection_manager_blocks_workspaces()
                            || !self.shared.borrow().writable
                        {
                            Err("Profile save blocked while closing or storage unavailable".into())
                        } else if previous.is_some() && previous != assigned {
                            Err("A retained workspace cannot change to another profile".into())
                        } else if previous != assigned
                            && self.archived.iter().any(|a| a.owner == assigned)
                        {
                            Err("Reopen the existing saved workspace instead of assigning its profile to a draft".into())
                        } else {
                            self.ownership.reassign(workspace.id, &previous, assigned)
                        };
                        workspace.entity.update(cx, |s, cx| match result {
                            Ok(()) => s.commit_profile_save(*save, cx),
                            Err(error) => {
                                s.busy = false;
                                s.fail(error);
                                cx.notify();
                            }
                        });
                    }
                }
                Command::OpenDatabase {
                    route,
                    host_epoch,
                    database,
                } => self.open_database_workspace(route, host_epoch, database, window, cx),
                Command::OpenWindow { profile } => self.open_window_workspace(*profile, window, cx),
                Command::Activate {
                    route,
                    host_epoch,
                    target,
                } => {
                    // Only focus retained sessions. Never reopen a closed profile
                    // or create a second session in response to a stale choice.
                    if !self.initialized
                        || self.closing.is_some()
                        || self.restore.is_some()
                        || self.live_diff.is_some()
                        || self.connection_manager_blocks_workspaces()
                        || !self.workspaces.iter().any(|w| {
                            let s = w.entity.read(cx);
                            (w.host.is_some() || self.active == w.id)
                                && s.tx.route == route
                                && s.host_epoch == host_epoch
                        })
                    {
                        continue;
                    }
                    if let Some(destination) = self.workspaces.iter().find(|w| w.id == target) {
                        if destination.host.is_none() {
                            window.activate_window();
                        }
                        self.activate(target, window, cx);
                    }
                }
                Command::Move { route, host_epoch } => {
                    if self.workspaces.iter().any(|w| {
                        w.id == route.workspace
                            && w.entity.read(cx).tx.route == route
                            && w.entity.read(cx).host_epoch == host_epoch
                    }) {
                        self.move_workspace(route.workspace, window, cx);
                    }
                }
                Command::CloseWindowWorkspace { id, host_epoch } => {
                    if self.workspaces.iter().any(|w| {
                        w.id == id && w.host.is_some() && w.entity.read(cx).host_epoch == host_epoch
                    }) {
                        window.activate_window();
                        self.request_close(Closing::Workspace(id), window, cx);
                    }
                }
                Command::Open { profile, password } => {
                    self.open(profile.map(|p| *p), password, window, cx)
                }
                Command::OpenQuery { owner, sql, title } => {
                    if !crate::workspace_model::workspace_commands_allowed(
                        self.initialized,
                        self.closing.is_some() || self.connection_manager_blocks_workspaces(),
                    ) {
                        continue;
                    }
                    let id = if let Some(id) = self.ownership.find(&owner) {
                        id
                    } else {
                        let archive = self
                            .archived
                            .iter()
                            .position(|a| a.owner == owner)
                            .map(|i| self.archived.remove(i));
                        let (tabs, layout) = archive
                            .map(|a| (a.tabs, Some(a.layout)))
                            .unwrap_or_default();
                        self.create_workspace(owner, tabs, layout, Startup::default(), window, cx)
                    };
                    self.activate(id, window, cx);
                    self.workspaces
                        .iter()
                        .find(|w| w.id == id)
                        .unwrap()
                        .update_in(window, cx, |s, window, cx| {
                            let count = s.tabs.len();
                            s.new_query(Some(sql), window, cx);
                            if s.tabs.len() > count {
                                s.tabs[s.active_tab].title = title;
                            }
                        });
                }
            }
        }
        self.poll_connection_manager(window, cx);
        let mut waiting = Vec::new();
        for PendingApply {
            revision,
            route,
            marker,
            ack,
        } in self.pending_applies.drain(..)
        {
            if !self.recovery_writable
                || self.closing.is_some()
                || !self.workspaces.iter().any(|w| {
                    w.entity.read(cx).tx.route == route && marker.matches(w.entity.read(cx))
                })
            {
                let _ = ack.send(Err(
                    "Apply intent was not acknowledged for the current workspace".into(),
                ));
            } else if self.recovery_saved >= revision {
                let _ = ack.send(Ok(()));
            } else {
                waiting.push(PendingApply {
                    revision,
                    route,
                    marker,
                    ack,
                });
            }
        }
        self.pending_applies = waiting;
        if self.initialized
            && !self.shutting_down
            && (self.closing_after_save || self.last_save.elapsed() > Duration::from_millis(600))
        {
            for workspace in &self.workspaces {
                workspace.entity.update(cx, |s, _| s.capture_recovery());
            }
            self.save_recovery(cx);
            self.last_save = Instant::now();
        }
        if self.closing_after_save {
            // Finishing work, late errors, or newly pending edits revoke the
            // previous choice. Never turn a previously clean close into consent.
            if !self.shutting_down
                && (!self.close_authorization_matches(cx)
                    || (self.close_choice != Some(CloseChoice::WithoutRecovery)
                        && !self.close_storage_ready()))
            {
                self.pause_close(cx);
                cx.notify();
            } else if self.saved(cx) {
                self.finish_close(window, cx);
            }
        }
        self.ensure_connection_manager(window, cx);
    }
    fn snapshot(&self, cx: &App) -> SessionState {
        let mut state = SessionState {
            version: crate::session::FORMAT_VERSION,
            ..Default::default()
        };
        for workspace in &self.workspaces {
            let mut snapshot = workspace.entity.read(cx).session_snapshot(cx);
            if self.close_choice == Some(CloseChoice::Discard) && self.close_affects(workspace.id) {
                for layout in &mut snapshot.workspaces {
                    layout.staged.clear();
                }
            }
            if workspace.id == self.active {
                state.active_tab = snapshot.active_tab;
            }
            state.tabs.extend(snapshot.tabs);
            state.workspaces.extend(snapshot.workspaces);
        }
        for archive in &self.archived {
            state.tabs.extend(archive.tabs.clone());
            state.workspaces.push(archive.layout.clone());
        }
        if !self.workspaces.iter().any(|w| w.id == self.active) {
            state.active_tab = state.tabs.first().map_or(0, |t| t.id);
        }
        if let Some(Closing::Workspace(id)) = self.closing.filter(|_| self.closing_after_save)
            && let Some(workspace) = self.workspaces.iter().find(|w| w.id == id)
            && let Some(layout) = state
                .workspaces
                .iter_mut()
                .find(|l| l.connection_id == workspace.entity.read(cx).owner)
        {
            layout.open = false;
        }
        state
    }
    fn save_recovery(&mut self, cx: &App) {
        if !self.recovery_writable {
            return;
        }
        let state = self.snapshot(cx);
        if self.last_snapshot.as_ref() == Some(&state) {
            if !self.closing_after_save {
                // The last successfully queued checkpoint already represents
                // the live, unfiltered workspaces; no compensation is needed.
                self.pending_close_checkpoint = false;
            }
            return;
        }
        self.recovery_revision += 1;
        if self
            .recovery_tx
            .send(Write::Save(self.recovery_revision, state.clone()))
            .is_err()
        {
            self.recovery_writable = false;
            self.pause_close(cx);
            self.error = Some("SQL recovery writer stopped".into());
        } else {
            self.last_snapshot = Some(state);
            // Keep this independent of authorization: a failed state write can
            // revoke Discard while its filtered recovery write is still queued.
            self.pending_close_checkpoint = self.closing_after_save;
        }
    }
    fn saved(&self, cx: &App) -> bool {
        if self.shutting_down {
            return self.shutdown_snapshot.as_ref() == Some(&self.snapshot(cx));
        }
        if self.close_choice == Some(CloseChoice::WithoutRecovery) {
            return true;
        }
        let shared = self.shared.borrow();
        self.close_storage_ready()
            && crate::workspace_model::checkpoint_acknowledged(
                self.recovery_saved,
                self.recovery_revision,
                self.last_snapshot.as_ref(),
                &self.snapshot(cx),
            )
            && shared.saved_revision >= shared.revision
    }
    fn close_affects(&self, id: u64) -> bool {
        match self.closing {
            Some(Closing::Workspace(target)) => id == target,
            Some(Closing::Window) => true,
            None => false,
        }
    }
    fn close_storage_ready(&self) -> bool {
        let shared = self.shared.borrow();
        self.recovery_writable
            && shared.writable
            && !self.recovery_tx.is_closed()
            && !shared.save.is_closed()
    }
    fn pause_close(&mut self, cx: &App) {
        self.closing_after_save = false;
        self.closing_silent = false;
        self.close_choice = None;
        self.close_authorized = None;
        self.close_discard_evidence = None;
        if self.pending_close_checkpoint {
            // FIFO compensation must precede any subsequent Cancel or explicit
            // fallback shutdown. A healthy recovery worker remains usable even
            // when the independent application-state writer has failed.
            // save_recovery clears this flag only after successfully enqueueing
            // the unfiltered snapshot (or finding it already queued).
            self.save_recovery(cx);
        }
    }
    fn discard_evidence(&self, cx: &App) -> Result<Vec<(u64, String)>, serde_json::Error> {
        self.workspaces
            .iter()
            .filter(|w| self.close_affects(w.id))
            .map(|w| {
                let s = w.entity.read(cx);
                serde_json::to_string(&(&s.changes, s.recovery_batches()))
                    .map(|edits| (w.id, edits))
            })
            .collect()
    }
    fn close_authorization_matches(&self, cx: &App) -> bool {
        self.close_authorized == Some(self.close_state(cx))
            && (self.close_choice != Some(CloseChoice::Discard)
                || self.discard_evidence(cx).ok().as_ref() == self.close_discard_evidence.as_ref())
    }
    fn close_state(&self, cx: &App) -> CloseState {
        let mut state = CloseState::aggregate(
            self.workspaces
                .iter()
                .filter(|w| self.close_affects(w.id))
                .map(|w| w.entity.read(cx).close_state()),
        );
        state.error |= self.error.is_some();
        state.drafts |= self.live_diff.is_some();
        state.busy |= self.live_diff.as_ref().is_some_and(|d| d.busy());
        state
    }
    fn request_close(&mut self, closing: Closing, window: &mut Window, cx: &mut Context<Self>) {
        if self.shutting_down || self.closing.is_some() || self.restore.is_some() {
            return;
        }
        if let Some(manager) = &self.connection_manager {
            if self.manager_busy(cx) {
                return;
            }
            if manager.has_pending_dialog() {
                // Back out of an idle profile form/confirmation first; never
                // abandon an in-flight save, import or keyring removal.
                self.dismiss_connection_manager(window, cx);
                return;
            }
            self.connection_manager = None;
        }
        self.closing = Some(closing);
        self.pause_close(cx);
        self.shared.borrow_mut().shell_modal_open = true;
        for w in self.workspaces.iter().filter(|w| self.close_affects(w.id)) {
            w.update_in(window, cx, |s, window, cx| {
                s.close_requested = true;
                s.invalidate_completions(cx);
                for tab in &s.tabs {
                    crate::sql_editor::set_frozen(&tab.editor, true, cx);
                }
                s.capture_recovery();
                window.focus(&s.focus, cx);
                cx.notify();
            });
        }
        window.focus(&self.focus, cx);
        if self.initialized && self.close_state(cx).is_clean() && self.close_storage_ready() {
            self.closing_silent = true;
            self.confirm_close(CloseChoice::Keep, window, cx);
        }
        cx.notify();
    }
    fn cancel_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shutting_down {
            return;
        }
        self.pause_close(cx);
        self.shared.borrow_mut().shell_modal_open = self.live_diff.is_some();
        for w in self.workspaces.iter().filter(|w| self.close_affects(w.id)) {
            w.entity.update(cx, |s, cx| {
                s.close_requested = false;
                for tab in &s.tabs {
                    crate::sql_editor::set_frozen(&tab.editor, false, cx);
                }
                cx.notify();
            });
        }
        self.closing = None;
        self.activate(self.active, window, cx);
        self.ensure_connection_manager(window, cx);
        cx.notify();
    }
    fn confirm_close(&mut self, choice: CloseChoice, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_none()
            || !self.initialized
            || self.close_state(cx).busy
            || self.shutting_down
        {
            return;
        }
        for workspace in self.workspaces.iter().filter(|w| self.close_affects(w.id)) {
            workspace.entity.update(cx, |s, _| s.capture_recovery());
        }
        if (choice != CloseChoice::WithoutRecovery && !self.close_storage_ready())
            || (choice == CloseChoice::Keep && self.capture_failed(cx))
        {
            self.pause_close(cx);
            cx.notify();
            return;
        }
        // WithoutRecovery is an explicit loss acknowledgement, never a fallback
        // for a failed save or a way to claim that old staged recovery was deleted.
        if choice == CloseChoice::WithoutRecovery && self.close_storage_ready() {
            return;
        }
        self.close_choice = Some(choice);
        if choice == CloseChoice::Discard {
            match self.discard_evidence(cx) {
                Ok(evidence) => self.close_discard_evidence = Some(evidence),
                Err(_) => {
                    self.pause_close(cx);
                    self.error = Some("Could not verify the edits selected for discard".into());
                    cx.notify();
                    return;
                }
            }
        }
        self.close_authorized = Some(self.close_state(cx));
        self.closing_after_save = true;
        if choice != CloseChoice::WithoutRecovery {
            self.save_recovery(cx);
        }
        if self.closing_after_save && self.saved(cx) {
            self.finish_close(window, cx);
        }
        cx.notify();
    }
    fn finish_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_state(cx).busy || !self.saved(cx) {
            return;
        }
        if !self.shutting_down && !self.close_authorization_matches(cx) {
            self.pause_close(cx);
            cx.notify();
            return;
        }
        // The authorized checkpoint has been acknowledged and closing is now
        // committed. It must not be compensated while archiving the workspace.
        self.pending_close_checkpoint = false;
        if self.close_choice == Some(CloseChoice::Discard) {
            for workspace in self.workspaces.iter().filter(|w| self.close_affects(w.id)) {
                workspace
                    .entity
                    .update(cx, |s, _| s.discard_recovery_on_close());
            }
        }
        if matches!(self.closing, Some(Closing::Window)) {
            if !self.shutting_down {
                self.shutdown_snapshot = Some(self.snapshot(cx));
            }
            self.stop_writers();
            // Acknowledgements arrive only after both workers release their
            // lock guards. Keep pumping the UI instead of joining here.
            if self.writers_stopped < 2 {
                return;
            }
        }
        match self.closing.take() {
            Some(Closing::Window) => {
                for workspace in &self.workspaces {
                    if let Some(host) = workspace.host {
                        let _ = host.update(cx, |_, w, _| w.remove_window());
                    }
                }
                self.workspaces.clear();
                window.remove_window();
            }
            Some(Closing::Workspace(id)) => {
                if let Some(index) = self.workspaces.iter().position(|w| w.id == id) {
                    let workspace = self.workspaces.remove(index);
                    self.ownership.release(id);
                    let snapshot = workspace.entity.read(cx).session_snapshot(cx);
                    let mut layout = snapshot.workspaces.into_iter().next().unwrap();
                    if self.close_choice == Some(CloseChoice::Discard) {
                        layout.staged.clear();
                    }
                    layout.open = false;
                    self.archived.push(Archived {
                        owner: layout.connection_id.clone(),
                        tabs: snapshot.tabs,
                        layout,
                    });
                    if let Some(host) = workspace.host {
                        let _ = host.update(cx, |_, w, _| w.remove_window());
                    }
                }
                self.closing_after_save = false;
                if self.workspaces.iter().all(|w| w.host.is_some()) {
                    self.active = 0;
                } else if self.active == id {
                    self.active = self
                        .workspaces
                        .iter()
                        .find(|w| w.host.is_none())
                        .unwrap()
                        .id;
                }
                self.cancel_close(window, cx);
            }
            None => {}
        }
    }
    fn capture_failed(&self, cx: &App) -> bool {
        self.workspaces
            .iter()
            .filter(|w| self.close_affects(w.id))
            .any(|w| {
                w.entity.read(cx).recovery.error.is_some() && !w.entity.read(cx).changes.is_empty()
            })
    }
    fn stop_writers(&mut self) {
        if self.shutting_down {
            return;
        }
        self.shutting_down = true;
        let mut shared = self.shared.borrow_mut();
        shared.writable = false;
        self.recovery_writable = false;
        let _ = shared.save.send(Write::Shutdown);
        let _ = self.recovery_tx.send(Write::Shutdown);
    }
    fn open_database_workspace(
        &mut self,
        route: crate::workspace_model::Route,
        epoch: u64,
        database: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.initialized
            || self.closing.is_some()
            || self.restore.is_some()
            || self.live_diff.is_some()
            || self.connection_manager_blocks_workspaces()
            || !self.shared.borrow().writable
        {
            return;
        }
        let Some(source) = self.workspaces.iter().find(|w| w.id == route.workspace) else {
            return;
        };
        let state = source.entity.read(cx);
        if state.tx.route != route
            || state.host_epoch != epoch
            || !state.namespace_switch_allowed()
            || !state.database_choice_exists(&database)
        {
            return;
        }
        let Some(mut profile) = state.profile.clone().filter(|p| {
            p.engine.descriptor().database_selection != rowboat_core::DatabaseSelection::Unsupported
        }) else {
            return;
        };
        let password = state.session_password.clone();
        profile.id = uuid::Uuid::new_v4().to_string();
        profile.name = format!("{} · {}", profile.name, database);
        profile.database = database;
        let id = self.create_workspace(
            Some(profile.id.clone()),
            vec![],
            None,
            Startup::default(),
            window,
            cx,
        );
        self.activate(id, window, cx);
        if let Some(workspace) = self.workspaces.iter().find(|w| w.id == id) {
            workspace.update_in(window, cx, |s, _, cx| {
                s.commit_profile_save(
                    crate::app::ProfileSave {
                        profile,
                        password,
                        connect: true,
                        remember: false,
                        exists: false,
                    },
                    cx,
                )
            });
        }
        cx.notify();
    }
    fn move_workspace(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some()
            || self.connection_manager_blocks_workspaces()
            || self.live_diff.is_some()
            || self.restore.is_some()
            || !self.initialized
        {
            return;
        }
        let Some(index) = self.workspaces.iter().position(|w| w.id == id) else {
            return;
        };
        let workspace = &self.workspaces[index];
        if workspace.entity.read(cx).modal_open() || workspace.entity.read(cx).library.file_pending
        {
            self.error = Some("Close the workspace's dialog before moving its live session".into());
            return;
        }
        let entity = workspace.entity.clone();
        if let Some(old) = workspace.host {
            self.connection_manager = None;
            self.shared.borrow_mut().shell_modal_open = false;
            entity.update(cx, |s, cx| {
                s.in_shell = true;
                s.rehost(window, cx)
            });
            self.workspaces[index].host = None;
            self.active = id;
            let _ = old.update(cx, |_, w, _| w.remove_window());
        } else {
            let epoch = entity.read(cx).host_epoch.wrapping_add(1);
            let tx = self.command_tx.clone();
            let content = entity.clone();
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("Rowboat — live workspace".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1100.), px(740.)),
                    cx,
                ))),
                window_min_size: Some(satellite_min_size()),
                ..Default::default()
            };
            match gpui_kit::open_window(options, cx, move |w, cx| {
                w.on_window_should_close(cx, move |_, _| {
                    let _ = tx.send(Command::CloseWindowWorkspace {
                        id,
                        host_epoch: epoch,
                    });
                    false
                });
                content
            }) {
                Ok((host, _)) => {
                    if host
                        .update(cx, |_, w, cx| {
                            entity.update(cx, |s, cx| {
                                s.in_shell = false;
                                s.rehost(w, cx)
                            })
                        })
                        .is_ok()
                    {
                        self.workspaces[index].host = Some(host);
                        if self.active == id {
                            self.active = self
                                .workspaces
                                .iter()
                                .find(|w| w.host.is_none())
                                .map_or(0, |w| w.id);
                        }
                    } else {
                        let _ = host.update(cx, |_, w, _| w.remove_window());
                        self.error = Some("Could not attach workspace to its new host".into());
                    }
                }
                Err(error) => self.error = Some(format!("Could not move workspace: {error:#}")),
            }
        }
        self.shared.borrow_mut().active_workspace = id;
        self.ensure_connection_manager(window, cx);
        cx.notify();
    }
}
impl Drop for WorkspaceShell {
    fn drop(&mut self) {
        self.stop_writers();
    }
}

impl WorkspaceShell {
    fn open_search(&mut self, commands: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.connection_manager.is_none()
            && self.closing.is_none()
            && self.live_diff.is_none()
            && let Some(workspace) = self
                .workspaces
                .iter()
                .find(|workspace| workspace.id == self.active && workspace.host.is_none())
        {
            workspace.update_in(w, cx, |s, w, cx| {
                if commands {
                    s.show_commands(w, cx);
                } else {
                    s.show_palette(w, cx);
                }
            });
        }
    }
    fn window_strip(
        &self,
        available: bool,
        ai_available: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = cx.omarchy().clone();
        let current = self
            .workspaces
            .iter()
            .find(|w| w.id == self.active && w.host.is_none());
        let can_compare = current.is_some_and(|w| {
            w.entity
                .read(cx)
                .admin_supported(rowboat_admin::providers::Operation::SchemaComparison)
        });
        let mut items = vec![
            ui::MenuItem::new("New workspace…").disabled(!available),
            ui::MenuItem::new("Compare schemas…").disabled(!available || !can_compare),
            ui::MenuItem::new("Move workspace to new window")
                .disabled(!available || current.is_none()),
            ui::MenuItem::new("Close workspace").disabled(!available || current.is_none()),
        ];
        let mut ids = Vec::new();
        let mut attention = false;
        let mut open = Vec::with_capacity(self.workspaces.len());
        for w in &self.workspaces {
            let s = w.entity.read(cx);
            let name = s.target_title();
            let mut status = Vec::new();
            if w.host.is_some() {
                status.push("separate window".to_owned());
            }
            if s.busy {
                status.push("running".to_owned());
            }
            if s.database.is_none() {
                status.push("offline".to_owned());
            }
            if !s.transaction_known {
                status.push("TX unknown".to_owned());
            } else if s.transaction {
                status.push("TX open".to_owned());
            }
            if !s.changes.is_empty() {
                status.push(format!("{} edits", s.changes.len()));
            }
            if s.error.is_some() {
                status.push("error".to_owned());
            }
            let status = status.join(" · ");
            let title = if status.is_empty() {
                name.clone()
            } else {
                format!("{name} · {status}")
            };
            open.push(crate::palette::WorkspaceEntry {
                id: w.id,
                name,
                status,
            });
            let active = w.id == self.active && w.host.is_none();
            attention |= !active
                && (s.busy
                    || s.transaction
                    || !s.transaction_known
                    || !s.changes.is_empty()
                    || s.error.is_some());
            items.push(
                ui::MenuItem::new(title)
                    .checked(active)
                    .disabled(!available),
            );
            ids.push((w.id, false));
            if w.host.is_some() {
                items.push(
                    ui::MenuItem::new(format!("Move {} here", s.target_title()))
                        .disabled(!available),
                );
                ids.push((w.id, true));
            }
        }
        self.shared.borrow_mut().palette.workspaces = open;
        let weak = cx.weak_entity();
        let active = self.active;
        let count = self.workspaces.len();
        let mut hint = match count {
            0 => "Workspaces and windows".to_owned(),
            1 => "1 open workspace · Workspaces and windows".to_owned(),
            _ => format!("{count} open workspaces · Switch or manage windows"),
        };
        if attention {
            hint.push_str(" · Check activity in another workspace");
        }
        let menu = ui::menu(
            "workspace-menu",
            ui::with_tooltip(
                ui::button(
                    "workspace-menu-trigger",
                    "",
                    ui::ButtonVariant::Secondary,
                    cx,
                )
                .h(px(30.))
                .min_w(px(30.))
                .px_1()
                .gap_1()
                .accessibility_label(hint.clone())
                .debug_selector(|| "workspace-menu-trigger".into())
                .when(count > 1, |button| {
                    button.child(
                        div()
                            .text_size(crate::theme_controller::interface_size(cx))
                            .text_color(if attention { t.warning } else { t.secondary })
                            .child(if attention {
                                format!("{count} !")
                            } else {
                                count.to_string()
                            }),
                    )
                })
                .child(ui::icon(ui::IconName::Ellipsis).text_color(if attention {
                    t.warning
                } else {
                    t.secondary
                })),
                hint,
            ),
            items,
            move |index, w, cx| {
                let _ = weak.update(cx, |s, cx| {
                    if !s.initialized
                        || s.closing.is_some()
                        || s.restore.is_some()
                        || s.live_diff.is_some()
                        || s.connection_manager.is_some()
                        || s.active != active
                    {
                        return;
                    }
                    match index {
                        0 => s.show_connection_manager(w, cx),
                        1 => s.show_live_diff(w, cx),
                        2 => s.move_workspace(active, w, cx),
                        3 => s.request_close(Closing::Workspace(active), w, cx),
                        i => {
                            if let Some(&(id, move_here)) = ids.get(i - 4) {
                                if move_here {
                                    s.move_workspace(id, w, cx)
                                } else {
                                    s.activate(id, w, cx)
                                }
                            }
                        }
                    }
                });
            },
        );
        let documents =
            current.map(|workspace| workspace.entity.update(cx, |s, cx| s.document_strip(cx)));
        let target = current.map(|w| w.entity.read(cx));
        let (title, profile_end) = target.map_or_else(
            || ("Connections".into(), "Connections".len()),
            Workbench::target_caption,
        );
        let detail = target.map_or_else(
            || "Manage connections".into(),
            Workbench::connection_context_label,
        );
        let online = target.is_some_and(|s| s.database.as_ref().is_some_and(|db| !db.is_retired()));
        let compact = target.is_some_and(|s| s.viewport.width < px(1050.));
        crate::view::row()
            .gap_1()
            .h(px(44.))
            .flex_shrink_0()
            .px(px(10.))
            .bg(t.inset)
            .child(ui::with_tooltip(
                ui::button("new-workspace", "", ui::ButtonVariant::Secondary, cx)
                    .size(px(30.))
                    .p_0()
                    .accessibility_label("New workspace")
                    .debug_selector(|| "new-workspace".into())
                    .disabled(!available)
                    .child(
                        svg()
                            .path(crate::brand::LOGO_PATH)
                            .size(px(25.))
                            .text_color(t.foreground),
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.show_connection_manager(w, cx))),
                "New workspace",
            ))
            .child(ui::with_tooltip(
                ui::button("manage-connections", "", ui::ButtonVariant::Secondary, cx)
                    .h(px(30.))
                    .min_w_0()
                    .max_w(px(if compact { 148. } else { 230. }))
                    .px_1()
                    .gap_2()
                    .text_size(crate::theme_controller::interface_size(cx))
                    .font_weight(FontWeight::MEDIUM)
                    .accessibility_label(format!("Connections · {title}"))
                    .debug_selector(|| "manage-connections".into())
                    .disabled(!available)
                    .child(
                        div()
                            .size(px(7.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(if online { t.success } else { t.secondary }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .debug_selector(|| "active-connection-context".into())
                            .text_color(t.secondary)
                            .child(StyledText::new(title).with_highlights([(
                                0..profile_end,
                                HighlightStyle {
                                    color: Some(t.foreground),
                                    font_weight: Some(FontWeight::SEMIBOLD),
                                    ..Default::default()
                                },
                            )])),
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.show_connection_manager(w, cx))),
                detail,
            ))
            .when(documents.is_none(), |d| d.child(div().flex_1()))
            .children(documents)
            .child(self.global_ai_button(ai_available, cx))
            .child(menu)
            .into_any_element()
    }
    fn global_ai_button(&self, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.omarchy().clone();
        ui::with_tooltip(
            ui::button("global-ai", "", ui::ButtonVariant::Secondary, cx)
                .accessibility_label("Open AI assistant")
                .debug_selector(|| "global-ai".into())
                .h(px(30.))
                .w(px(32.))
                .p_0()
                .text_color(theme.secondary)
                .child(ui::icon(ui::IconName::Sparkles).size(px(17.)))
                .disabled(!enabled)
                .on_click(cx.listener(|s, _, w, cx| {
                    if s.closing.is_some()
                        || s.restore.is_some()
                        || s.live_diff.is_some()
                        || s.connection_manager.is_some()
                    {
                        return;
                    }
                    if let Some(entity) = s
                        .workspaces
                        .iter()
                        .find(|workspace| workspace.id == s.active && workspace.host.is_none())
                        .map(|workspace| workspace.entity.clone())
                    {
                        entity.update(cx, |s, cx| s.open_ai_assistant(w, cx));
                    }
                })),
            if enabled {
                "Toggle workspace AI · context is shared only on Send"
            } else {
                "Open a workspace to use AI"
            },
        )
        .into_any_element()
    }
}
impl Workbench {
    pub fn close_state(&self) -> CloseState {
        CloseState {
            busy: self.busy || self.library.file_pending || self.diagram.is_loading(),
            transaction: self.transaction,
            unknown_transaction: !self.transaction_known,
            staged: self.changes.len(),
            recovered: if self.changes.is_empty() {
                self.recovery_batches().len()
            } else {
                self.recovery.detached.len()
            },
            error: self.error.is_some()
                || self.recovery.error.is_some()
                || self.tabs.iter().any(|t| t.error.is_some()),
            drafts: self.has_row_draft()
                || self.grid.paste.is_some()
                || self.tabs.iter().any(|tab| tab.show_parameters)
                || self.library.form.is_some()
                || self.diagram.open
                || self.namespace.picker.is_some()
                || self.custom_metrics.editor.is_some()
                || self.snippet_form.is_some()
                || self.access_matrix.is_some()
                || self.column_form.is_some()
                || self.preferences_form.is_some()
                || self.filters.editor.is_some()
                || self.relationships.is_some()
                || self.objects.dialog.is_some()
                || self.data_transfer.is_some()
                || self.dashboards.editor.is_some()
                || self.explain.as_ref().is_some_and(|e| e.open)
                || self.form.is_some()
                || self.management.is_some()
                || self.url_input.is_some()
                || self.transfer.is_some()
                || self.advanced.designer.is_some(),
        }
    }
}
impl Render for WorkspaceShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.closing.is_none() && self.live_diff.is_none() && self.connection_manager.is_none() {
            self.dialogs.stop_drag();
        }
        if (self.closing.is_some() || self.live_diff.is_some() || self.connection_manager.is_some())
            && (self.focus.is_focused(window) || window.focused(cx).is_none())
        {
            window.focus(&self.modal_focus, cx);
        }
        let theme = cx.omarchy().clone();
        let ai_available = self.initialized
            && self.closing.is_none()
            && self.restore.is_none()
            && self.live_diff.is_none()
            && self.connection_manager.is_none()
            && self
                .workspaces
                .iter()
                .find(|workspace| workspace.id == self.active && workspace.host.is_none())
                .is_some_and(|workspace| workspace.entity.read(cx).ai_entry_enabled());
        let available = self.initialized
            && self.closing.is_none()
            && self.live_diff.is_none()
            && self.restore.is_none()
            && self.connection_manager.is_none();
        let header = self.window_strip(available, ai_available, cx);
        let mut root = div()
            .relative()
            .key_context("Rowboat")
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font.clone())
            .text_size(crate::theme_controller::interface_size(cx))
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|s, _: &crate::app::QuickOpen, w, cx| s.open_search(false, w, cx)),
            )
            .on_action(
                cx.listener(|s, _: &crate::app::CommandPalette, w, cx| s.open_search(true, w, cx)),
            )
            .on_action(cx.listener(|s, _: &crate::app::NewConnection, w, cx| {
                s.show_connection_manager(w, cx);
                s.manager_edit(None, w, cx);
            }))
            .on_action(cx.listener(|s, _: &crate::app::ModalNext, w, cx| {
                crate::keyboard_ui::modal_focus(false, &s.modal_focus, w, cx)
            }))
            .on_action(cx.listener(|s, _: &crate::app::ModalPrevious, w, cx| {
                crate::keyboard_ui::modal_focus(true, &s.modal_focus, w, cx)
            }))
            .on_action(cx.listener(|s, _: &crate::app::Dismiss, w, cx| {
                if s.connection_manager.is_some() {
                    s.dismiss_connection_manager(w, cx);
                } else if s.closing.is_some() && !s.shutting_down {
                    s.cancel_close(w, cx);
                } else if s.live_diff.as_ref().is_some_and(|d| !d.busy()) {
                    s.live_diff = None;
                    s.shared.borrow_mut().shell_modal_open = false;
                    s.activate(s.active, w, cx);
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(|s, event: &KeyDownEvent, w, cx| {
                if s.closing.is_none() && s.live_diff.is_none() && s.connection_manager.is_none() {
                    return;
                }
                if event.keystroke.key == "escape" {
                    if s.connection_manager.is_some() {
                        s.dismiss_connection_manager(w, cx);
                    } else if s.closing.is_some() {
                        if !s.shutting_down {
                            s.cancel_close(w, cx);
                        }
                    } else if s.live_diff.as_ref().is_some_and(|d| !d.busy()) {
                        s.live_diff = None;
                        s.shared.borrow_mut().shell_modal_open = false;
                        s.activate(s.active, w, cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                } else if event.keystroke.key == "tab" {
                    for _ in 0..256 {
                        if event.keystroke.modifiers.shift {
                            w.focus_prev(cx);
                        } else {
                            w.focus_next(cx);
                        }
                        if s.modal_focus.contains_focused(w, cx) {
                            break;
                        }
                    }
                    if !s.modal_focus.contains_focused(w, cx) {
                        w.focus(&s.modal_focus, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(header);
        if let Some(workspace) = self
            .workspaces
            .iter()
            .find(|w| w.id == self.active && w.host.is_none())
        {
            root = root.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(workspace.entity.clone()),
            );
        } else if !self.initialized {
            let welcome = div()
                .p_6()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Opening Rowboat"),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme.secondary)
                        .child("Loading profiles and SQL recovery…"),
                );
            root = root.child(welcome);
        }
        if let Some(error) = &self.error {
            root = root.child(div().p_2().text_color(theme.danger).child(error.clone()));
        }
        if self.restore.is_some() {
            root = root.child(div().p_3().child("Restoring SQLite snapshot · workspace actions are paused until the operation finishes"));
        }
        if self.live_diff.is_some() {
            root = root.child(self.render_live_diff(window, cx));
        }
        if self.connection_manager.is_some() {
            root = root.child(self.render_connection_manager(window, cx));
        }
        if self.closing.is_some() && !self.closing_silent {
            let state = self.close_state(cx);
            let has_edits = state.staged > 0 || state.recovered > 0;
            let storage_ready = self.close_storage_ready() || self.shutting_down;
            let capture_failed = self.capture_failed(cx);
            let waiting = self.closing_after_save;
            let blocked = !self.initialized || state.busy || waiting;
            let mut details = div()
                .flex()
                .flex_col()
                .gap_2()
                .text_size(px(13.))
                .text_color(theme.secondary);
            if !self.initialized {
                details = details.child("Wait for session recovery to finish loading.");
            }
            if state.busy {
                details = details.child(
                    "An operation is still running. Wait for it to finish, or cancel this close.",
                );
            }
            if state.staged > 0 {
                details = details.child(format!(
                    "{} pending row {}.",
                    state.staged,
                    if state.staged == 1 { "edit" } else { "edits" }
                ));
            }
            if state.recovered > 0 {
                details = details.child(format!(
                    "{} saved edit {}.",
                    state.recovered,
                    if state.recovered == 1 {
                        "draft"
                    } else {
                        "drafts"
                    }
                ));
            }
            if self
                .workspaces
                .iter()
                .filter(|w| self.close_affects(w.id))
                .any(|w| {
                    w.entity.read(cx).recovery_batches().iter().any(|batch| {
                        matches!(
                            batch.phase,
                            crate::recovery_ui::RecoveryPhase::ApplyStarted
                                | crate::recovery_ui::RecoveryPhase::InTransaction
                        )
                    })
                })
            {
                details = details.child(
                    "Some saved edits may already have been applied. Closing will not undo them.",
                );
            }
            if state.transaction {
                details = details
                    .child("Open transactions will be rolled back, even if you keep drafts.");
            } else if state.unknown_transaction {
                details = details.child("Transaction state is unknown. Closing disconnects the session; it does not commit.");
            }
            if has_edits {
                details = details.child("Keep drafts saves these locally, without applying them.");
            }
            if state.drafts {
                details = details.child("Unstaged form input and parameters will be discarded.");
            }
            if !storage_ready {
                details = details.child(div().text_color(theme.danger).child("Recovery is unavailable. Closing without saving may lose recent SQL and edits; older recovery remains."));
            } else if capture_failed {
                details = details.child(div().text_color(theme.danger).child("Latest edits could not be captured. Cancel to inspect them, or discard them to close."));
            } else if state.error {
                details =
                    details.child("An error needs attention. Cancel to inspect it, or close.");
            } else if state.is_clean() {
                details = details.child("Ready to close. SQL buffers reopen automatically.");
            }
            let buttons = div()
                .flex()
                .flex_shrink_0()
                .flex_wrap()
                .justify_end()
                .gap_2()
                .px_5()
                .py_3()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    ui::button(
                        "keep-workspaces",
                        "Cancel",
                        ui::ButtonVariant::Secondary,
                        cx,
                    )
                    .disabled(self.shutting_down)
                    .debug_selector(|| "keep-workspaces".into())
                    .on_click(cx.listener(|s, _, w, cx| s.cancel_close(w, cx))),
                )
                .when(storage_ready && (has_edits || state.drafts), |buttons| {
                    buttons.child(
                        ui::button(
                            "discard-workspace-close",
                            "Discard edits & close",
                            ui::ButtonVariant::Danger,
                            cx,
                        )
                        .debug_selector(|| "discard-workspace-close".into())
                        .disabled(blocked)
                        .on_click(
                            cx.listener(|s, _, w, cx| s.confirm_close(CloseChoice::Discard, w, cx)),
                        ),
                    )
                })
                .when(!storage_ready || has_edits || !state.drafts, |buttons| {
                    buttons.child(
                        ui::button(
                            "confirm-workspace-close",
                            if waiting {
                                "Closing…"
                            } else if !storage_ready {
                                "Close without saving"
                            } else if has_edits {
                                "Keep drafts & close"
                            } else if state.transaction {
                                "Roll back & close"
                            } else {
                                "Close"
                            },
                            ui::ButtonVariant::Primary,
                            cx,
                        )
                        .bg(theme.foreground)
                        .text_color(theme.background)
                        .hover(|style| style.bg(theme.foreground.opacity(0.9)))
                        .focus_visible(|style| {
                            style.bg(theme.foreground).border_color(theme.accent)
                        })
                        .active(|style| style.bg(theme.foreground.opacity(0.8)))
                        .debug_selector(|| "confirm-workspace-close".into())
                        .disabled(blocked || (storage_ready && capture_failed))
                        .on_click(cx.listener(move |s, _, w, cx| {
                            s.confirm_close(
                                if storage_ready {
                                    CloseChoice::Keep
                                } else {
                                    CloseChoice::WithoutRecovery
                                },
                                w,
                                cx,
                            )
                        })),
                    )
                });
            let title = if matches!(self.closing, Some(Closing::Window)) {
                "Close Rowboat?"
            } else {
                "Close workspace?"
            };
            let surface = div()
                .id("workspace-close-guard")
                .debug_selector(|| "workspace-close-guard".into())
                .w(px(480.).min(window.viewport_size().width - px(32.)))
                .max_h(window.viewport_size().height - px(60.))
                .min_h_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .h(px(48.))
                        .pl_5()
                        .pr_3()
                        .border_b_1()
                        .border_color(theme.border)
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title)
                        .child(self.dialogs.maximize_button("close-workspace", cx)),
                )
                .child(ui::scroll_panel("close-details", details.p_5(), window, cx))
                .child(buttons);
            root = root.child(self.dialogs.overlay(
                "close-workspace",
                title,
                window.viewport_size(),
                &self.modal_focus,
                surface,
                cx,
            ));
        }
        root
    }
}
