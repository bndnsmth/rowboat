//! Session-local activity. Never derive a diagnostics export from user-visible
//! status text: it may contain SQL, client stderr, profile names or file paths.
use super::*;
use rowboat_services::{BackupControl, BackupProgress};
use std::{collections::VecDeque, time::Instant};

#[derive(Default)]
pub(crate) struct Jobs {
    recent: VecDeque<Job>,
    backup: Option<Backup>,
}

struct Job {
    generation: u64,
    operation: &'static str,
    outcome: &'static str,
    elapsed_ms: u64,
}
struct Backup {
    restore: bool,
    control: BackupControl,
    started: Instant,
    displayed: (BackupProgress, u64),
}

impl Workbench {
    pub(crate) fn record_job(
        &mut self,
        operation: &'static str,
        outcome: &'static str,
        elapsed_ms: u64,
    ) {
        self.jobs.recent.push_front(Job {
            generation: self.tx.route.generation,
            operation,
            outcome,
            elapsed_ms,
        });
        self.jobs.recent.truncate(12);
    }

    pub(super) fn begin_backup(
        &mut self,
        restore: bool,
        reviewed: Option<RestoreInput>,
    ) -> BackupControl {
        let control = BackupControl::reviewed(self.view_memory.file_id, reviewed);
        self.jobs.backup = Some(Backup {
            restore,
            control: control.clone(),
            started: Instant::now(),
            displayed: (control.progress(), 0),
        });
        control
    }
    pub(crate) fn backup_control(&self) -> Option<BackupControl> {
        self.jobs.backup.as_ref().map(|job| job.control.clone())
    }
    pub(crate) fn poll_backup(&mut self, cx: &mut Context<Self>) {
        if let Some(job) = &mut self.jobs.backup {
            let current = (job.control.progress(), job.started.elapsed().as_secs());
            if job.displayed != current {
                job.displayed = current;
                cx.notify();
            }
        }
    }
    pub(crate) fn finish_backup(&mut self, success: bool) {
        if let Some(job) = self.jobs.backup.take() {
            self.record_job(
                if job.restore { "Restore" } else { "Backup" },
                if success {
                    "Completed"
                } else if job.control.cancellation_requested() {
                    "Stopped after cancel request"
                } else {
                    "Failed"
                },
                job.started.elapsed().as_millis() as u64,
            );
        }
    }

    pub(crate) fn backup_progress(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let job = self.jobs.backup.as_ref().unwrap();
        let cancel = job.control.cancellation_requested();
        let phase = match job.control.progress() {
            BackupProgress::Checking => "Checking target and transaction state…".into(),
            BackupProgress::ValidatingSnapshot => "Checking SQLite snapshot integrity…".into(),
            BackupProgress::CopyingPages { copied, total } => {
                format!("Copying snapshot · {copied} / {total} pages")
            }
            BackupProgress::ClientBytes(n) if job.restore => {
                format!("SQL client · {n} bytes read from file")
            }
            BackupProgress::ClientBytes(n) => {
                format!("SQL client · {n} bytes written to temporary file")
            }
            BackupProgress::Publishing => "Syncing and publishing backup…".into(),
        };
        let operation = if job.restore { "Restore" } else { "Backup" };
        let control = job.control.clone();
        let note = if job.restore {
            "Wait for completion to confirm the outcome. Cancellation does not undo committed changes."
        } else {
            "The new file is published after copying. Wait for cleanup before closing."
        };
        let button = action(
            "cancel-backup",
            if cancel {
                "Waiting for cleanup…".to_owned()
            } else {
                format!("Cancel {}", operation.to_lowercase())
            },
            false,
            !cancel,
            cx,
            move |_, _, cx| {
                control.cancel();
                cx.notify();
            },
        )
        .debug_selector(|| "cancel-backup".into());
        column()
            .p_5()
            .gap_3()
            .w(px(620.))
            .max_w_full()
            .child(format!(
                "{operation} · {} · session {}",
                self.target_title(),
                self.tx.route.generation
            ))
            .child(crate::loading_ui::rail(window, cx))
            .child(
                div()
                    .id("backup-phase")
                    .role(Role::Status)
                    .aria_label(format!("{operation} · {phase}"))
                    .child(format!("{phase} · {} s", job.started.elapsed().as_secs())),
            )
            .child(label(note, cx).whitespace_normal())
            .child(row().child(div().flex_1()).child(button))
    }

    fn job_state(&self) -> &'static str {
        if let Some(backup) = &self.jobs.backup {
            if backup.restore { "Restore" } else { "Backup" }
        } else if self.query_stream.is_some() {
            self.query_wait_label().unwrap_or("Running SQL")
        } else if self.transfer_running {
            "File transfer"
        } else if self.busy {
            "Working"
        } else {
            "Idle"
        }
    }

    pub(crate) fn diagnostics(&self) -> String {
        let engine = self
            .profile
            .as_ref()
            .map_or("unassigned", |p| p.engine.descriptor().name);
        let transaction = if !self.transaction_known {
            "unknown"
        } else if self.transaction {
            "open"
        } else {
            "idle"
        };
        let mut text = format!(
            "Rowboat {} · {} {}\nEngine: {engine} · connected: {} · transaction: {transaction}\nSession: {} · {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.database.as_ref().is_some_and(|db| !db.is_retired()),
            self.tx.route.generation,
            self.job_state()
        );
        for j in &self.jobs.recent {
            text.push_str(&format!(
                "\nSession {} · {} · {} · {} ms",
                j.generation, j.operation, j.outcome, j.elapsed_ms
            ));
        }
        text
    }
    pub(crate) fn render_jobs(&self, cx: &mut Context<Self>) -> Div {
        let header = row()
            .flex_wrap()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!(
                        "Jobs · session {} · {}",
                        self.tx.route.generation,
                        self.job_state()
                    )),
            )
            .when(self.query_stream.is_some(), |r| {
                r.child(action(
                    "tools-cancel-query",
                    "Cancel query",
                    false,
                    self.query_wait_label().is_none(),
                    cx,
                    |s, _, cx| s.cancel(cx),
                ))
            })
            .child(
                action(
                    "copy-diagnostics",
                    "Copy diagnostics",
                    false,
                    true,
                    cx,
                    |s, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(s.diagnostics()));
                        s.status = "Redacted diagnostics copied".into();
                        cx.notify();
                    },
                )
                .debug_selector(|| "copy-diagnostics".into()),
            );
        let notice = "Includes version, platform, engine, session state and recent job timings. Excludes names, paths, SQL, values and error text.";
        let mut body = column()
            .gap_2()
            .p_3()
            .border_1()
            .rounded(px(7.))
            .border_color(cx.omarchy().border)
            .child(header)
            .child(label(notice, cx).whitespace_normal());
        for tab in &self.tabs {
            if self.query_running_for(tab.id) {
                let label = tab
                    .query_progress
                    .as_ref()
                    .map(|p| p.loading_label(&tab.results))
                    .unwrap_or("Running SQL");
                body = body.child(format!("{} · {label}", tab.title));
            }
        }
        for j in self.jobs.recent.iter().take(3) {
            body = body.child(label(
                format!(
                    "Session {} · {} · {} · {} ms",
                    j.generation, j.operation, j.outcome, j.elapsed_ms
                ),
                cx,
            ));
        }
        let isolation = "CLI and agent calls use independent sessions. They cannot join this transaction or see session-local objects.";
        body.child(label(isolation, cx).whitespace_normal())
    }
}
