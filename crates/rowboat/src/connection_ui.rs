//! Explicit connection trials and recovery. Never replay SQL or rebind staged edits.
use crate::{
    app::{Event, Workbench},
    recovery_ui::RecoveryPhase,
};
use gpui_kit::*;
use rowboat_core::{Database, SqliteOpenMode};
use rowboat_services::{ConnectionIssue, Tunnel};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Remedy {
    Locate,
    Password,
    Retry,
    Settings,
}
impl Remedy {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Locate => "Locate file…",
            Self::Password => "Enter password…",
            Self::Retry => "Retry",
            Self::Settings => "Review settings…",
        }
    }
}

#[derive(Default)]
pub struct State {
    pub(crate) issue: Option<ConnectionIssue>,
    pub(crate) initiator: Option<(u64, usize)>,
    pub reconnecting: bool,
    pub replacement: Option<uuid::Uuid>,
    pub replaced_unknown: bool,
    draft: Option<(uuid::Uuid, String)>,
    checkpoint: Option<tokio::sync::oneshot::Receiver<Result<(), String>>>,
    reconnect_probe: Option<(uuid::Uuid, uuid::Uuid, String)>,
}
pub enum ConnectionEvent {
    Tested {
        request: uuid::Uuid,
        instance: uuid::Uuid,
        fingerprint: String,
        success: bool,
        message: String,
    },
    Probed {
        request: uuid::Uuid,
        active: Option<bool>,
    },
    ReconnectProbed {
        request: uuid::Uuid,
        active: Option<bool>,
    },
}

impl Workbench {
    pub(crate) fn fail_connection(&mut self, issue: ConnectionIssue) {
        self.fail(issue.to_string());
        self.connection_flow.issue = Some(issue);
        self.status = "Connection needs attention".into();
    }

    pub(crate) fn recovery_action(&self) -> Option<Remedy> {
        self.error.as_ref()?;
        Some(match self.connection_flow.issue? {
            ConnectionIssue::File => Remedy::Locate,
            ConnectionIssue::Authentication | ConnectionIssue::Keyring => Remedy::Password,
            ConnectionIssue::Refused
            | ConnectionIssue::Dns
            | ConnectionIssue::Timeout
            | ConnectionIssue::Unknown
            | ConnectionIssue::Catalog => Remedy::Retry,
            _ => Remedy::Settings,
        })
    }

    pub(crate) fn recover_connection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(issue) = self.connection_flow.issue else {
            return;
        };
        if self.busy || self.close_requested || self.error.is_none() {
            return;
        }
        self.startup.autorun = false;
        let password = matches!(
            issue,
            ConnectionIssue::Keyring | ConnectionIssue::Authentication
        );
        if self.form.is_none() {
            if !self.reconnect_available() || self.database.is_some() || !self.transaction_known {
                return;
            }
            let Some(mut profile) = self
                .profile
                .clone()
                .filter(|p| Some(&p.id) == self.owner.as_ref())
            else {
                return;
            };
            if let Some(file) = &mut profile.file {
                file.mode = SqliteOpenMode::OpenExisting;
            }
            if self.recovery_action() == Some(Remedy::Retry) {
                let supplied = self.passwords.get(&profile.id).cloned();
                self.connect_profile(profile, supplied, cx);
                return;
            }
            // Keep the attempted target and its read-only policy. Manual
            // password entry must not launch a second failing keyring read.
            self.open_connection_form(Some(profile), !password, w, cx);
            self.connection_flow.reconnecting = true;
        }
        let Some(form) = &mut self.form else { return };
        if password && !form.is_file() {
            form.credential_request = None;
            form.keyring_loading = false;
            if issue == ConnectionIssue::Authentication || !form.password_dirty {
                form.set_password(String::new(), w, cx);
                form.draft_changed();
            }
            form.reveal_field = Some("connection-password");
            form.password.update(cx, |p, cx| p.focus(w, cx));
        } else if issue == ConnectionIssue::File && form.is_file() {
            form.file_mode = SqliteOpenMode::OpenExisting;
            form.draft_changed();
            self.choose_database_file(w, cx);
        } else if !form.is_file() {
            form.advanced = true;
            let key = if form.ssh {
                "ssh_host"
            } else if issue == ConnectionIssue::Tls {
                "ssl_mode"
            } else {
                "database"
            };
            form.reveal_field = Some(key);
            form.fields[key].update(cx, |i, cx| i.focus(w, cx));
        }
        self.error = None;
        self.connection_flow.issue = None;
        cx.notify();
    }

    pub(crate) fn reconnect_available(&self) -> bool {
        !self.busy
            && !self.close_requested
            && self.session_ready
            && self.owner.is_some()
            && !self.shared.borrow().shell_modal_open
            && (!self.modal_open() || self.quick_open)
            && !self.library.file_pending
            && !self.has_row_draft()
            && (self.database.as_ref().is_some_and(Database::is_retired)
                || !self.transaction_known
                || !self.transaction && self.changes.is_empty())
    }

    pub(crate) fn reconnect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.reconnect_available() {
            return;
        }
        if self.database.as_ref().is_some_and(Database::is_retired) {
            // The last observed transaction bit is not proof of a closed
            // session's outcome. Use the existing explicit replacement flow.
            self.transaction_known = false;
            self.namespace.known = false;
        }
        let mut profile = self.profile.clone().or_else(|| {
            self.owner
                .as_ref()
                .and_then(|id| self.state.connections.iter().find(|p| &p.id == id))
                .cloned()
        });
        if let Some(file) = profile.as_mut().and_then(|p| p.file.as_mut()) {
            file.mode = SqliteOpenMode::OpenExisting;
        }
        let password = self.session_password.clone();
        let had_session = self.database.is_some();
        // Use the active database and original credentials, not a saved default
        // database. Opening this form neither saves settings nor replays SQL.
        self.open_connection_form(profile, !had_session, window, cx);
        if let Some(form) = &mut self.form {
            self.connection_flow.reconnecting = true;
            if !form.is_file() && had_session {
                form.credential_request = None;
                form.keyring_loading = false;
                form.set_password(password, window, cx);
            }
        }
    }

    pub(crate) fn probe_reconnect(&mut self, cx: &mut Context<Self>) {
        let (Some(db), Some(form)) = (self.database.clone(), &self.form) else {
            return;
        };
        let request = uuid::Uuid::new_v4();
        self.connection_flow.reconnect_probe = Some((request, form.instance, form.fingerprint(cx)));
        self.busy = true;
        self.status = "Verifying the old session before reconnecting…".into();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let active = tokio::time::timeout(Duration::from_secs(5), db.in_transaction())
                .await
                .ok()
                .and_then(Result::ok);
            let _ = tx.send(Event::Connection(Box::new(
                ConnectionEvent::ReconnectProbed { request, active },
            )));
        });
        cx.notify();
    }

    pub(crate) fn prepare_connection_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.fill_connection_from_url(window, cx) {
            return false;
        }
        let Some(form) = &mut self.form else {
            return false;
        };
        form.validation_attempted = true;
        if let Some((field, _)) = form.validation_errors(cx).first().copied() {
            form.cancel_test();
            if field.starts_with("ssl_") || field.starts_with("ssh_") {
                form.advanced = true;
            }
            form.reveal_field = Some(field);
            if field == "url" {
                form.scroll.set_offset(point(px(0.), px(0.)));
                form.url.update(cx, |i, cx| i.focus(window, cx));
            } else {
                form.fields[field].update(cx, |i, cx| i.focus(window, cx));
            }
            cx.notify();
            return false;
        }
        self.error = None;
        true
    }
    pub(crate) fn connection_settings_enabled(&self) -> bool {
        !self.busy
            && !self.close_requested
            && self.session_ready
            && !self.shared.borrow().shell_modal_open
            && !self.has_row_draft()
            && !self.has_extension_dialog()
            && self.url_input.is_none()
            && self.management.is_none()
            && self.transfer.is_none()
            && self.advanced.designer.is_none()
            && self.owner.is_some()
            && (!self.transaction_known || (!self.transaction && self.changes.is_empty()))
    }

    pub(crate) fn connection_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.connection_settings_enabled() {
            return;
        }
        let profile = self
            .owner
            .as_ref()
            .and_then(|id| self.state.connections.iter().find(|p| &p.id == id))
            .cloned()
            .or_else(|| self.profile.clone());
        self.edit_connection(profile, window, cx);
    }

    pub(crate) fn test_connection(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.close_requested {
            return;
        }
        let Some(form) = &mut self.form else {
            return;
        };
        form.validation_attempted = true;
        if form.test_request.is_some() || form.keyring_loading || form.file_request.is_some() {
            return;
        }
        let mut profile = match form.profile(cx) {
            Ok(profile) => profile,
            Err(error) => {
                self.fail(error.to_string());
                cx.notify();
                return;
            }
        };
        let fingerprint = form.fingerprint(cx);
        let instance = form.instance;
        let request = uuid::Uuid::new_v4();
        form.test_request = Some(request);
        form.test_result = None;
        form.test_succeeded = false;
        form.test_stale = false;
        let is_file = form.is_file();
        let password = if is_file {
            String::new()
        } else {
            form.password_value(cx)
        };
        // A trial never creates a database, including when the draft says Create.
        if let Some(file) = &mut profile.file {
            file.mode = SqliteOpenMode::OpenExisting;
        }
        let tx = self.tx.clone();
        let task = self.runtime.spawn(async move {
            let result = tokio::time::timeout(Duration::from_secs(20), async {
                let (tunnel, endpoint) = if is_file {
                    (None, profile)
                } else {
                    let (tunnel, endpoint) = Tunnel::open(&profile).await.map_err(|e| rowboat_services::connection_issue(rowboat_services::ConnectionStage::Ssh, &e))?;
                    (Some(tunnel), endpoint)
                };
                let stage = if is_file { rowboat_services::ConnectionStage::File } else { rowboat_services::ConnectionStage::Database };
                let db = Database::connect(&endpoint, &password).await.map_err(|e| rowboat_services::connection_issue(stage, &e))?;
                drop(db);
                drop(tunnel);
                Ok::<_, anyhow::Error>(())
            }).await;
            let success = matches!(&result, Ok(Ok(())));
            let message = match result {
                Ok(Ok(())) => "Connection test succeeded · nothing saved; workspace unchanged".into(),
                Ok(Err(error)) => format!("Connection test failed: {error} · nothing saved; workspace unchanged{}", if is_file { " · Test opens existing files only; no database was created." } else { "" }),
                Err(_) => "Connection test timed out after 20 seconds · nothing saved; check reachability/TLS/SSH settings".into(),
            };
            let _ = tx.send(Event::Connection(Box::new(ConnectionEvent::Tested { request, instance, fingerprint, success, message })));
        });
        form.test_task = Some(task.abort_handle());
        cx.notify();
    }

    pub(crate) fn replace_unknown_session(&mut self, cx: &mut Context<Self>) {
        if !self.connection_settings_enabled()
            || self.transaction_known
            || !self.shared.borrow().writable
        {
            return;
        }
        let Some(form) = &self.form else {
            return;
        };
        if !form.confirm_replace || form.keyring_loading || form.file_request.is_some() {
            return;
        }
        if let Err(error) = form.profile(cx) {
            self.fail(error.to_string());
            cx.notify();
            return;
        }
        let request = uuid::Uuid::new_v4();
        self.connection_flow.draft = Some((form.instance, form.fingerprint(cx)));
        self.connection_flow.replacement = Some(request);
        self.busy = true;
        self.error = None;
        self.status = "Checking old session and preserving recovery before replacement…".into();
        let db = self.database.clone();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let active = match db {
                Some(db) => {
                    match tokio::time::timeout(Duration::from_secs(5), db.in_transaction()).await {
                        Ok(Ok(active)) => Some(active),
                        _ => None,
                    }
                }
                None => None,
            };
            let _ = tx.send(Event::Connection(Box::new(ConnectionEvent::Probed {
                request,
                active,
            })));
        });
        cx.notify();
    }

    fn replacement_draft_current(&self, cx: &App) -> bool {
        !self.close_requested
            && self
                .connection_flow
                .draft
                .as_ref()
                .is_some_and(|(instance, fingerprint)| {
                    self.form.as_ref().is_some_and(|f| {
                        f.instance == *instance
                            && f.confirm_replace
                            && f.fingerprint(cx) == *fingerprint
                    })
                })
    }

    fn stop_replacement(&mut self, error: String, cx: &mut Context<Self>) {
        self.connection_flow.replacement = None;
        self.connection_flow.draft = None;
        self.connection_flow.checkpoint = None;
        self.busy = false;
        self.fail(format!("Session was not replaced: {error}"));
        cx.notify();
    }

    pub(crate) fn receive_connection(&mut self, event: ConnectionEvent, cx: &mut Context<Self>) {
        match event {
            ConnectionEvent::ReconnectProbed { request, active } => {
                let Some((pending, instance, fingerprint)) = &self.connection_flow.reconnect_probe
                else {
                    return;
                };
                if *pending != request {
                    return;
                }
                let current = self.connection_flow.reconnecting
                    && !self.close_requested
                    && self.form.as_ref().is_some_and(|form| {
                        form.instance == *instance && form.fingerprint(cx) == *fingerprint
                    });
                self.connection_flow.reconnect_probe = None;
                self.busy = false;
                // Keep physical-session evidence even if the form changed or a
                // close was requested while the probe was in flight.
                self.transaction_known = active.is_some();
                if let Some(active) = active {
                    self.transaction = active;
                } else {
                    self.namespace.known = false;
                }
                if !current {
                    self.fail("Connection draft changed; review and reconnect again. The old session was retained.".into());
                } else if active == Some(false) {
                    let form = self.form.as_ref().unwrap();
                    match form.profile(cx) {
                        Ok(profile) => {
                            let password = if form.is_file() {
                                String::new()
                            } else {
                                form.password_value(cx)
                            };
                            self.connect_profile(profile, password, cx);
                        }
                        Err(error) => self.fail(error.to_string()),
                    }
                } else if active == Some(true) {
                    self.fail("Session was not replaced: Commit or roll back the active transaction before reconnecting.".into());
                } else {
                    self.form.as_mut().unwrap().confirm_replace = false;
                    self.fail("The old session could not be verified. Review the unconfirmed-outcome warning and confirm replacement to reconnect; nothing was replayed.".into());
                }
            }
            ConnectionEvent::Tested {
                request,
                instance,
                fingerprint,
                success,
                message,
            } => {
                if self.close_requested {
                    return;
                }
                let Some(form) = self
                    .form
                    .as_mut()
                    .filter(|f| f.instance == instance && f.test_request == Some(request))
                else {
                    return;
                };
                form.test_request = None;
                form.test_task = None;
                if form.fingerprint(cx) == fingerprint {
                    form.test_result = Some((fingerprint, message));
                    form.test_succeeded = success;
                }
            }
            ConnectionEvent::Probed { request, active } => {
                if self.connection_flow.replacement != Some(request) {
                    return;
                }
                let result = (|| {
                    anyhow::ensure!(
                        self.replacement_draft_current(cx),
                        "Connection draft changed; review and confirm again"
                    );
                    if active == Some(true) {
                        self.transaction = true;
                        self.transaction_known = true;
                        anyhow::bail!(
                            "The old session has an active transaction. Close this form and Commit or Rollback before reconnecting."
                        );
                    }
                    // Capture against the OLD physical session and execution proof.
                    if !self.changes.is_empty() {
                        self.capture_recovery();
                        if let Some(error) = &self.recovery.error {
                            anyhow::bail!("Staged evidence cannot be preserved: {error}");
                        }
                        let old_len = self.recovery.detached.len();
                        self.finish_apply_marker(false);
                        for batch in &mut self.recovery.detached[old_len..] {
                            if batch.phase == RecoveryPhase::Staged {
                                batch.phase = RecoveryPhase::Stale;
                            }
                        }
                    }
                    let (ack, persisted) = tokio::sync::oneshot::channel();
                    self.shell_tx
                        .send(crate::workspace_shell::Command::PersistConnectionRecovery {
                            route: self.tx.route,
                            request,
                            ack,
                        })
                        .map_err(|_| anyhow::anyhow!("Recovery coordinator unavailable"))?;
                    self.connection_flow.checkpoint = Some(persisted);
                    Ok::<_, anyhow::Error>(())
                })();
                if let Err(error) = result {
                    self.stop_replacement(format!("{error:#}"), cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn poll_connection_checkpoint(&mut self, cx: &mut Context<Self>) {
        let Some(checkpoint) = &mut self.connection_flow.checkpoint else {
            return;
        };
        let result = match checkpoint.try_recv() {
            Ok(result) => result,
            Err(tokio::sync::oneshot::error::TryRecvError::Empty) => return,
            Err(_) => Err("Recovery coordinator unavailable".into()),
        };
        self.connection_flow.checkpoint = None;
        if let Err(error) = result {
            self.stop_replacement(format!("recovery checkpoint failed: {error}"), cx);
        } else if !self.shared.borrow().writable {
            self.stop_replacement("Profile storage is unavailable; restore local storage before saving and reconnecting".into(), cx);
        } else if !self.replacement_draft_current(cx) {
            self.stop_replacement(
                "Connection draft changed; review and confirm again".into(),
                cx,
            );
        } else {
            self.connection_flow.replacement = None;
            self.connection_flow.draft = None;
            self.busy = false;
            self.retire_unknown_connection(cx);
            self.transaction = false;
            self.transaction_known = true;
            self.startup.autorun = false;
            self.connection_flow.replaced_unknown = true;
            self.save_connection(true, cx);
        }
        cx.notify();
    }
}
