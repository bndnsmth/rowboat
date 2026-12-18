//! Selected-principal effective ACLs and immutable, freshness-checked grant reviews.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::{Event, Workbench},
    forms,
    view::{action, column, label, row},
    workspace_model::Route,
};
use gpui_kit::{
    base::input::{InputEvent, InputState},
    prelude::*,
    *,
};
use rowboat_admin::{
    access::Privilege,
    access_matrix::{
        self as api, AccessChange, AccessContext, AccessObject, AccessReport, AccessRequest,
        AccessState, PageRequest, Principal, PrincipalPage,
    },
    ddl::DdlPlan,
};
use rowboat_core::{Database, Engine, TableRef};
use std::collections::BTreeMap;

pub struct AccessDialog {
    id: uuid::Uuid,
    route: Route,
    fields: BTreeMap<&'static str, Entity<InputState>>,
    context: AccessContext,
    grant_option: bool,
    principals: Option<PrincipalPage>,
    report: Option<(AccessRequest, AccessReport)>,
    review: Option<AccessReview>,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}
#[derive(Clone)]
pub struct AccessReview {
    request: AccessRequest,
    change: AccessChange,
    report: String,
    plan: DdlPlan,
}
pub enum AccessEvent {
    Principals {
        id: uuid::Uuid,
        result: Result<PrincipalPage, String>,
    },
    Inspected {
        id: uuid::Uuid,
        request: AccessRequest,
        result: Result<AccessReport, String>,
    },
    Reviewed {
        id: uuid::Uuid,
        result: Result<AccessReview, String>,
    },
    Applied {
        id: uuid::Uuid,
        result: Result<AccessReport, String>,
        transaction: Result<bool, String>,
    },
}
fn fingerprint<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("access structures serialize")
}
fn privilege(value: &str) -> Option<Privilege> {
    Some(match value.to_uppercase().as_str() {
        "SELECT" => Privilege::Select,
        "INSERT" => Privilege::Insert,
        "UPDATE" => Privilege::Update,
        "DELETE" => Privilege::Delete,
        "TRUNCATE" => Privilege::Truncate,
        "MAINTAIN" => Privilege::Maintain,
        "REFERENCES" => Privilege::References,
        "TRIGGER" => Privilege::Trigger,
        "USAGE" => Privilege::Usage,
        "CREATE" => Privilege::Create,
        "ALTER" => Privilege::Alter,
        "DROP" => Privilege::Drop,
        "INDEX" => Privilege::Index,
        "CREATE VIEW" => Privilege::CreateView,
        "SHOW VIEW" => Privilege::ShowView,
        "CREATE ROUTINE" => Privilege::CreateRoutine,
        "ALTER ROUTINE" => Privilege::AlterRoutine,
        "EXECUTE" => Privilege::Execute,
        "EVENT" => Privilege::Event,
        "LOCK TABLES" => Privilege::LockTables,
        "CREATE TEMPORARY TABLES" => Privilege::CreateTemporaryTables,
        _ => return None,
    })
}
fn state_label(state: AccessState) -> &'static str {
    match state {
        AccessState::Granted => "Granted",
        AccessState::Denied => "Denied",
        AccessState::Unknown => "Unknown (not proven)",
    }
}
fn evidence_known(row: &api::AccessRow, grant_option: bool) -> bool {
    row.effective != AccessState::Unknown
        && (!grant_option || row.grantable != AccessState::Unknown)
}
impl AccessDialog {
    fn matches_request(&self, request: &AccessRequest, engine: Engine, cx: &App) -> bool {
        self.request(engine, cx)
            .is_ok_and(|current| fingerprint(&current) == fingerprint(request))
    }
}
fn principal_label(principal: &Principal) -> String {
    match principal {
        Principal::Postgres(name) => format!("{name:?}"),
        Principal::MySql(user) => format!("{:?}@{:?}", user.user, user.host),
    }
}
fn context_label(context: AccessContext) -> &'static str {
    match context {
        AccessContext::Principal => "Principal",
        AccessContext::DefaultRoles => "Default roles",
        AccessContext::CurrentSession => "Current session",
        AccessContext::AvailableRoles => "Available roles (hypothetical)",
    }
}
fn object_label(object: &AccessObject) -> String {
    match object {
        AccessObject::Namespace(name) => format!("Namespace {name:?}"),
        AccessObject::Table(t) => format!("Table {:?}.{:?}", t.schema, t.name),
        AccessObject::Column { table, column } => {
            format!("Column {:?}.{:?}.{column:?}", table.schema, table.name)
        }
    }
}
impl AccessDialog {
    fn request(&self, engine: Engine, cx: &App) -> anyhow::Result<AccessRequest> {
        let value = |key| self.fields[key].read(cx).value().to_string();
        let host = matches!(
            engine.descriptor().tools.administration,
            rowboat_core::ToolSupport::Supported(rowboat_core::ToolProvider::MySql)
        )
        .then(|| value("host"));
        let principal = api::principal(engine, value("principal"), host)?;
        let schema = value("schema");
        let name = value("table");
        let column = value("column");
        let mut objects = vec![AccessObject::Namespace(schema.clone())];
        if !name.is_empty() {
            let table = TableRef { schema, name };
            objects.push(if column.is_empty() {
                AccessObject::Table(table)
            } else {
                AccessObject::Column { table, column }
            });
        }
        Ok(AccessRequest {
            principal,
            objects,
            context: self.context,
        })
    }
}
async fn apply_access(db: &Database, review: &AccessReview) -> anyhow::Result<AccessReport> {
    anyhow::ensure!(
        !db.in_transaction().await?,
        "Finish the transaction before applying permissions"
    );
    let semantics = review.plan.execution_semantics(
        db.engine(),
        rowboat_admin::providers::Operation::AccessManagement,
    )?;
    let transactional = semantics.atomicity == rowboat_admin::providers::Atomicity::Transactional;
    if transactional {
        db.begin().await?;
    }
    let result = async {
        let report = api::inspect_access(db, &review.request).await?;
        anyhow::ensure!(
            fingerprint(&report) == review.report,
            "Effective access/provenance changed; inspect and review again"
        );
        let plan = api::preview_change(db, &review.request, &review.change).await?;
        anyhow::ensure!(
            plan.sql() == review.plan.sql(),
            "Grant plan/settings changed; review again"
        );
        anyhow::ensure!(!plan.is_empty(), "Empty permission plan");
        use anyhow::Context as _;
        db.query(&plan.sql(), 0).await.context("Permission statement stopped; inspect access before retrying")?;
        if transactional {
            db.commit().await.context("Commit unconfirmed; inspect access before retrying")?;
        }
        api::inspect_access(db, &review.request).await.context("Permission change applied, but refreshing evidence failed. Inspect again before any further changes")
    }
    .await;
    if transactional && result.is_err() && db.in_transaction().await.unwrap_or(false) {
        db.rollback().await?;
    }
    result
}
impl Workbench {
    pub fn show_access_matrix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.require_admin(rowboat_admin::providers::Operation::AccessManagement, cx) {
            return;
        }
        if !self.can_leave() || self.close_requested {
            return;
        }
        let Some(profile) = &self.profile else {
            return;
        };
        let mut fields = BTreeMap::new();
        for (key, value) in [
            ("principal", profile.username.clone()),
            ("host", "%".into()),
            (
                "schema",
                self.table
                    .as_ref()
                    .map(|t| t.schema.clone())
                    .unwrap_or_else(|| profile.database.clone()),
            ),
            (
                "table",
                self.table
                    .as_ref()
                    .map(|t| t.name.clone())
                    .unwrap_or_default(),
            ),
            ("column", String::new()),
        ] {
            fields.insert(key, forms::input(value, key, window, cx));
        }
        self.access_matrix = Some(AccessDialog {
            _subscriptions: fields
                .values()
                .map(|f| cx.subscribe(f, |_, _, _: &InputEvent, cx| cx.notify()))
                .collect(),
            id: uuid::Uuid::new_v4(),
            route: self.tx.route,
            fields,
            context: AccessContext::DefaultRoles,
            grant_option: false,
            principals: None,
            report: None,
            review: None,
            error: None,
        });
        self.load_principals(0, cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }
    fn load_principals(&mut self, offset: u32, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let (Some(db), Some(dialog)) = (self.database.clone(), self.access_matrix.as_ref()) else {
            return;
        };
        let id = dialog.id;
        let tx = self.tx.clone();
        self.busy = true;
        self.runtime.spawn(async move {
            let result = api::list_principals(&db, PageRequest { offset, limit: 50 })
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Access(Box::new(AccessEvent::Principals {
                id,
                result,
            })));
        });
        cx.notify();
    }
    fn inspect_access(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.close_requested {
            return;
        }
        let (Some(db), Some(dialog)) = (self.database.clone(), self.access_matrix.as_ref()) else {
            return;
        };
        let request = match dialog.request(db.engine(), cx) {
            Ok(request) => request,
            Err(e) => {
                self.fail(e.to_string());
                cx.notify();
                return;
            }
        };
        let id = dialog.id;
        let tx = self.tx.clone();
        self.access_matrix.as_mut().unwrap().review = None;
        self.busy = true;
        self.runtime.spawn(async move {
            let result = api::inspect_access(&db, &request)
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Access(Box::new(AccessEvent::Inspected {
                id,
                request,
                result,
            })));
        });
        cx.notify();
    }
    fn review_access(&mut self, index: usize, revoke: bool, cx: &mut Context<Self>) {
        if self.busy
            || self.close_requested
            || self.profile.as_ref().is_none_or(|p| p.read_only)
            || self.transaction
            || !self.transaction_known
        {
            return;
        }
        let (Some(db), Some(dialog)) = (self.database.clone(), self.access_matrix.as_ref()) else {
            return;
        };
        let Some((request, report)) = &dialog.report else {
            return;
        };
        if dialog.route != self.tx.route || !dialog.matches_request(request, db.engine(), cx) {
            self.fail("Selection changed; inspect again before reviewing".into());
            return;
        }
        let Some(row) = report.rows.get(index) else {
            return;
        };
        if !evidence_known(row, dialog.grant_option) {
            self.fail(
                "Access is unknown. Inspect with sufficient catalog visibility before changing it."
                    .into(),
            );
            cx.notify();
            return;
        }
        let Some(privilege) = privilege(&row.privilege) else {
            return;
        };
        let change = AccessChange {
            object: row.object.clone(),
            privileges: vec![privilege],
            revoke,
            grant_option: dialog.grant_option,
        };
        let request = request.clone();
        let report = fingerprint(report);
        let id = dialog.id;
        let tx = self.tx.clone();
        self.busy = true;
        self.runtime.spawn(async move {
            let result = api::preview_change(&db, &request, &change)
                .await
                .map(|plan| AccessReview {
                    request,
                    change,
                    report,
                    plan,
                })
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Access(Box::new(AccessEvent::Reviewed {
                id,
                result,
            })));
        });
        cx.notify();
    }
    fn apply_access_review(&mut self, cx: &mut Context<Self>) {
        if self.busy
            || self.close_requested
            || self.profile.as_ref().is_none_or(|p| p.read_only)
            || self.transaction
            || !self.transaction_known
        {
            return;
        }
        let (Some(db), Some(dialog)) = (self.database.clone(), self.access_matrix.as_ref()) else {
            return;
        };
        let Some(review) = dialog.review.clone() else {
            return;
        };
        if dialog.route != self.tx.route
            || !dialog.matches_request(&review.request, db.engine(), cx)
            || review.change.grant_option != dialog.grant_option
        {
            self.fail("Permission draft changed; inspect and review again".into());
            return;
        }
        let id = dialog.id;
        let tx = self.tx.clone();
        self.busy = true;
        self.access_matrix.as_mut().unwrap().review = None;
        self.runtime.spawn(async move {
            let note = crate::provider_ui::plan_note(
                &review.plan,
                db.engine(),
                rowboat_admin::providers::Operation::AccessManagement,
            );
            let result = apply_access(&db, &review)
                .await
                .map_err(|e| format!("{e:#}; {note}"));
            let transaction = db.in_transaction().await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Access(Box::new(AccessEvent::Applied {
                id,
                result,
                transaction,
            })));
        });
        cx.notify();
    }
    pub fn receive_access(&mut self, event: AccessEvent, cx: &mut Context<Self>) {
        let id = match &event {
            AccessEvent::Principals { id, .. }
            | AccessEvent::Inspected { id, .. }
            | AccessEvent::Reviewed { id, .. }
            | AccessEvent::Applied { id, .. } => *id,
        };
        let Some(dialog) = &mut self.access_matrix else {
            return;
        };
        if dialog.id != id || dialog.route != self.tx.route {
            return;
        }
        self.busy = false;
        self.pending_focus = Some(self.focus.clone());
        dialog.error = None;
        match event {
            AccessEvent::Principals { result, .. } => match result {
                Ok(page) => dialog.principals = Some(page),
                Err(e) => dialog.error = Some(e),
            },
            AccessEvent::Inspected {
                request, result, ..
            } => match result {
                Ok(report) => dialog.report = Some((request, report)),
                Err(e) => {
                    dialog.report = None;
                    dialog.error = Some(e);
                }
            },
            AccessEvent::Reviewed { result, .. } => match result {
                Ok(review)
                    if self
                        .profile
                        .as_ref()
                        .is_some_and(|p| dialog.matches_request(&review.request, p.engine, cx))
                        && review.change.grant_option == dialog.grant_option =>
                {
                    dialog.review = Some(review)
                }
                Ok(_) => {
                    dialog.error = Some("Selection changed while reviewing. Inspect again.".into())
                }
                Err(e) => dialog.error = Some(e),
            },
            AccessEvent::Applied {
                result,
                transaction,
                ..
            } => {
                match result {
                    Ok(report) => {
                        if let Some((_, old)) = &mut dialog.report {
                            *old = report;
                        }
                        self.status =
                            "Permission change applied; effective matrix refreshed".into();
                    }
                    Err(e) => {
                        dialog.report = None;
                        dialog.error = Some(e);
                    }
                }
                match transaction {
                    Ok(active) => {
                        self.transaction = active;
                        self.transaction_known = true;
                    }
                    Err(e) => {
                        self.transaction_known = false;
                        let outcome = dialog.error.take().unwrap_or_else(|| {
                            "Permission change applied; effective matrix refreshed".into()
                        });
                        dialog.error =
                            Some(format!("{outcome}. Transaction state unconfirmed: {e}"));
                    }
                }
            }
        }
        cx.notify();
    }
    pub fn render_access_matrix(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let dialog = self.access_matrix.as_ref().unwrap();
        let writable = !self.busy
            && !self.close_requested
            && !self.transaction
            && self.transaction_known
            && self.profile.as_ref().is_some_and(|p| !p.read_only);
        let theme = cx.omarchy().clone();
        let target = self.connection_label(self.owner.as_deref());
        if let Some(review) = &dialog.review {
            let mut body = column()
                .p_5()
                .gap_3()
                .child(div().font_weight(FontWeight::MEDIUM).child(format!(
                    "{} · {}",
                    principal_label(&review.request.principal),
                    object_label(&review.change.object)
                )))
                .child(
                    div()
                        .p_3()
                        .bg(theme.inset)
                        .rounded(px(7.))
                        .font_family(theme.mono_font.clone())
                        .child(crate::sql_editor::preview(review.plan.sql(), &theme)),
                );
            if let Some((_, report)) = &dialog.report {
                for entry in report.rows.iter().filter(|entry| {
                    entry.object == review.change.object
                        && privilege(&entry.privilege)
                            .is_some_and(|p| review.change.privileges.contains(&p))
                }) {
                    body = body.child(label(
                        format!(
                            "{} · {} · effective: {} · grantable: {} · {} evidence sources",
                            context_label(report.context),
                            entry.privilege,
                            state_label(entry.effective),
                            state_label(entry.grantable),
                            entry.provenance.len()
                        ),
                        cx,
                    ));
                }
                for warning in &report.warnings {
                    body = body.child(label(warning.clone(), cx).text_color(theme.warning));
                }
            }
            if let Some(profile) = &self.profile {
                body = body.child(label(
                    crate::provider_ui::plan_note(
                        &review.plan,
                        profile.engine,
                        rowboat_admin::providers::Operation::AccessManagement,
                    ),
                    cx,
                ));
            }
            for warning in &review.plan.warnings {
                body = body.child(label(warning.clone(), cx).text_color(theme.warning));
            }
            let hint = "Apply rechecks effective access and the exact SQL. Revoking a direct grant may leave access through roles, PUBLIC or ownership. Concurrent external changes are not locked.";
            let actions = row()
                .child(action(
                    "back-to-access",
                    "← Permissions",
                    false,
                    !self.busy,
                    cx,
                    |s, _, cx| {
                        if let Some(d) = &mut s.access_matrix {
                            d.review = None;
                        }
                        cx.notify();
                    },
                ))
                .child(div().flex_1())
                .child(action(
                    "apply-access-review",
                    "Apply reviewed permission change",
                    true,
                    writable,
                    cx,
                    |s, _, cx| s.apply_access_review(cx),
                ));
            return self.modal(
                "access-review",
                format!("Review permission change · {target}"),
                ui::form_panel(
                    "access-review-scroll",
                    body.child(label(hint, cx)),
                    actions,
                    window,
                    cx,
                )
                .w(px(760.)),
                cx,
            );
        }
        let hint = "Schema access, row security, definer rights and login rules can still restrict execution. Inactive roles are evidence only. Unknown does not mean denied.";
        let mut body = column()
            .p_5()
            .gap_3()
            .when(dialog.report.is_none(), |d| d.child(label(hint, cx)));
        let mut fields = row().flex_wrap().gap_3();
        for (key, title) in [
            ("principal", "Principal"),
            ("host", "Account host"),
            ("schema", "Namespace"),
            ("table", "Table · optional"),
            ("column", "Column · optional"),
        ] {
            let input = &dialog.fields[key];
            if key == "host"
                && !self.profile.as_ref().is_some_and(|p| {
                    matches!(
                        p.engine.descriptor().tools.administration,
                        rowboat_core::ToolSupport::Supported(rowboat_core::ToolProvider::MySql)
                    )
                })
            {
                continue;
            }
            fields = fields.child(
                column()
                    .flex_1()
                    .min_w(px(155.))
                    .gap_1()
                    .child(label(title, cx))
                    .child(ui::input(format!("access-{key}"), input, window, cx).aria_label(title)),
            );
        }
        body = body.child(fields);
        let mut contexts = row().flex_wrap().gap_1();
        for (index, context) in [
            AccessContext::Principal,
            AccessContext::DefaultRoles,
            AccessContext::CurrentSession,
            AccessContext::AvailableRoles,
        ]
        .into_iter()
        .enumerate()
        {
            contexts = contexts.child(
                action(
                    ("access-context", index),
                    context_label(context),
                    false,
                    !self.busy,
                    cx,
                    move |s, _, cx| {
                        if let Some(d) = &mut s.access_matrix {
                            d.context = context;
                            d.review = None;
                        }
                        cx.notify();
                    },
                )
                .when(context == dialog.context, |b| {
                    b.bg(theme.hover_fill()).text_color(theme.foreground)
                }),
            );
        }
        if let Some(page) = &dialog.principals {
            let principals = page.principals.clone();
            let mut options: Vec<_> = principals
                .iter()
                .map(|p| ui::MenuItem::new(principal_label(p)))
                .collect();
            let next = page.next_offset;
            options.push(ui::MenuItem::new("Reload from first page").separator_before());
            if next.is_some() {
                options.push(ui::MenuItem::new("Next page"));
            }
            let owner = cx.weak_entity();
            let dialog_id = dialog.id;
            let picker = ui::menu(
                "matrix-principals",
                ui::menu_button("matrix-principal-list", "Principal", "Choose principal", cx)
                    .disabled(self.busy),
                options,
                move |i, w, cx| {
                    let _ = owner.update(cx, |s, cx| {
                        if s.busy || s.access_matrix.as_ref().is_none_or(|d| d.id != dialog_id) {
                            return;
                        }
                        if i >= principals.len() {
                            let offset = if i == principals.len() {
                                0
                            } else {
                                next.unwrap_or_default()
                            };
                            s.load_principals(offset, cx);
                            return;
                        }
                        let (name, host) = match &principals[i] {
                            Principal::Postgres(name) => (name.clone(), String::new()),
                            Principal::MySql(a) => (a.user.clone(), a.host.clone()),
                        };
                        if let Some(d) = &mut s.access_matrix {
                            d.fields["principal"].update(cx, |v, cx| v.set_value(name, w, cx));
                            d.fields["host"].update(cx, |v, cx| v.set_value(host, w, cx));
                            d.review = None;
                        }
                        cx.notify();
                    });
                },
            );
            contexts = contexts.child(div().flex_1()).child(picker);
        }
        body = body.child(contexts);
        if let Some(page) = &dialog.principals {
            for warning in &page.warnings {
                body = body.child(label(warning.clone(), cx));
            }
        }

        let mut footer = row()
            .child(action(
                "matrix-grant-option",
                if dialog.grant_option {
                    "☑ With grant option"
                } else {
                    "☐ With grant option"
                },
                false,
                !self.busy,
                cx,
                |s, _, cx| {
                    if let Some(d) = &mut s.access_matrix {
                        d.grant_option = !d.grant_option;
                        d.review = None;
                    }
                    cx.notify();
                },
            ))
            .child(div().flex_1())
            .child(action(
                "inspect-access",
                if self.busy {
                    "Working…"
                } else {
                    "Inspect permissions"
                },
                true,
                !self.busy,
                cx,
                |s, _, cx| s.inspect_access(cx),
            ));
        if let Some((request, report)) = &dialog.report {
            let current = dialog.route == self.tx.route
                && self
                    .profile
                    .as_ref()
                    .is_some_and(|p| dialog.matches_request(request, p.engine, cx));
            if !current {
                body = body.child(label("Selection changed · showing previous evidence. Inspect again to review changes.",cx).text_color(theme.warning));
            }
            let unknown = report
                .rows
                .iter()
                .filter(|r| !evidence_known(r, dialog.grant_option))
                .count();
            if unknown > 0 {
                body = body.child(label(format!("{unknown} unverified privileges · unknown does not mean denied. Review requires visible evidence."),cx).text_color(theme.warning));
            }
            body = body.child(label(
                format!(
                    "Inspected: {} · {} · {}",
                    principal_label(&request.principal),
                    context_label(request.context),
                    request
                        .objects
                        .iter()
                        .map(object_label)
                        .collect::<Vec<_>>()
                        .join(" · ")
                ),
                cx,
            ));
            for warning in &report.warnings {
                body = body.child(label(warning.clone(), cx));
            }
            for (i, entry) in report.rows.iter().enumerate() {
                let reviewable = writable
                    && current
                    && evidence_known(entry, dialog.grant_option)
                    && privilege(&entry.privilege).is_some();
                body = body.child(
                    row()
                        .flex_wrap()
                        .pt_2()
                        .border_t_1()
                        .border_color(theme.border)
                        .child(
                            label(
                                format!(
                                    "{} · {} · effective: {} · grantable: {}",
                                    object_label(&entry.object),
                                    entry.privilege,
                                    state_label(entry.effective),
                                    state_label(entry.grantable)
                                ),
                                cx,
                            )
                            .flex_1()
                            .min_w(px(200.))
                            .text_color(theme.foreground),
                        )
                        .child(
                            action(
                                ("matrix-grant", i),
                                "Review grant",
                                false,
                                reviewable,
                                cx,
                                move |s, _, cx| s.review_access(i, false, cx),
                            )
                            .accessibility_label(format!(
                                "Review grant {} on {}",
                                entry.privilege,
                                object_label(&entry.object)
                            )),
                        )
                        .child(
                            action(
                                ("matrix-revoke", i),
                                "Review revoke",
                                false,
                                reviewable,
                                cx,
                                move |s, _, cx| s.review_access(i, true, cx),
                            )
                            .accessibility_label(format!(
                                "Review revoke {} on {}",
                                entry.privilege,
                                object_label(&entry.object)
                            )),
                        ),
                );
                for evidence in &entry.provenance {
                    body = body.child(label(
                        format!(
                            "{:?} · {} · {} · {} · grant option: {}",
                            evidence.kind,
                            evidence
                                .principal
                                .as_ref()
                                .map(principal_label)
                                .unwrap_or_else(|| "No principal listed".into()),
                            evidence.scope,
                            if evidence.active {
                                "Active"
                            } else {
                                "Inactive evidence only"
                            },
                            if evidence.grantable { "Yes" } else { "No" }
                        ),
                        cx,
                    ));
                }
            }
            for role in &report.roles {
                body = body.child(label(
                    format!(
                        "Role {} · inherited {} · SET ROLE {} · default {} · active {}",
                        principal_label(&role.principal),
                        state_label(role.inherited),
                        state_label(role.can_set_role),
                        state_label(role.default_role),
                        state_label(role.active)
                    ),
                    cx,
                ));
            }
        }
        if let Some(error) = &dialog.error {
            footer = footer.child(
                div()
                    .id("access-error")
                    .w_full()
                    .max_h(px(68.))
                    .overflow_y_scroll()
                    .child(
                        label(
                            format!("Inspection or change failed (not a denial): {error}"),
                            cx,
                        )
                        .text_color(theme.danger),
                    ),
            );
        }
        self.modal(
            "access",
            format!("Effective permissions · {target}"),
            ui::form_panel("matrix-scroll", body, footer, window, cx).w(px(960.)),
            cx,
        )
    }
    pub fn dismiss_access(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.access_matrix.is_none() || self.busy {
            return false;
        }
        self.access_matrix = None;
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    async fn live_access(engine: rowboat_core::Engine) -> anyhow::Result<()> {
        use crate::pass5_tests::{cleanup, fixture, table};
        use rowboat_admin::{
            access::{MySqlAccount, Privilege},
            access_matrix::{
                self as api, AccessChange, AccessContext, AccessObject, AccessRequest, AccessState,
                Principal,
            },
        };
        use rowboat_core::{
            Engine,
            sql::{qualified_table, quote_ident},
        };
        let (db, _, schema) = fixture(engine).await?;
        let role = format!("{schema}_role");
        let account = if engine == Engine::Postgres {
            quote_ident(engine, &role)
        } else {
            format!("'{role}'@'%'")
        };
        let result = async {
            db.query(
                &format!(
                    "CREATE {} {account}",
                    if engine == Engine::Postgres {
                        "ROLE"
                    } else {
                        "USER"
                    }
                ),
                0,
            )
            .await?;
            let table = table(&schema, "acl_rows");
            db.query(
                &format!("CREATE TABLE {}(id INT)", qualified_table(engine, &table)),
                0,
            )
            .await?;
            let request = AccessRequest {
                principal: if engine == Engine::Postgres {
                    Principal::Postgres(role.clone())
                } else {
                    Principal::MySql(MySqlAccount {
                        user: role.clone(),
                        host: "%".into(),
                    })
                },
                objects: vec![AccessObject::Table(table.clone())],
                context: AccessContext::DefaultRoles,
            };
            let report = api::inspect_access(&db, &request).await?;
            let change = AccessChange {
                object: AccessObject::Table(table),
                privileges: vec![Privilege::Select],
                revoke: false,
                grant_option: false,
            };
            let review = super::AccessReview {
                request: request.clone(),
                change: change.clone(),
                report: super::fingerprint(&report),
                plan: api::preview_change(&db, &request, &change).await?,
            };
            let report = super::apply_access(&db, &review).await?;
            anyhow::ensure!(
                report
                    .rows
                    .iter()
                    .any(|r| r.privilege == "SELECT" && r.effective == AccessState::Granted)
            );
            anyhow::ensure!(
                super::apply_access(&db, &review).await.is_err(),
                "Stale grant report was replayed"
            );
            let change = AccessChange {
                revoke: true,
                ..change
            };
            let plan = api::preview_change(&db, &request, &change).await?;
            let review = super::AccessReview {
                request,
                change,
                report: super::fingerprint(&report),
                plan,
            };
            db.begin().await?;
            anyhow::ensure!(super::apply_access(&db, &review).await.is_err());
            db.rollback().await?;
            let report = super::apply_access(&db, &review).await?;
            anyhow::ensure!(
                report
                    .rows
                    .iter()
                    .any(|r| r.privilege == "SELECT" && r.effective == AccessState::Denied)
            );
            anyhow::Ok(())
        }
        .await;
        cleanup(&db, &schema).await?;
        db.query(
            &format!(
                "DROP {} IF EXISTS {account}",
                if engine == Engine::Postgres {
                    "ROLE"
                } else {
                    "USER"
                }
            ),
            0,
        )
        .await?;
        result
    }
    #[tokio::test]
    #[ignore = "Requires disposable PostgreSQL on 15435"]
    async fn gui_pass5_access_postgres_review_staleness_and_apply() -> anyhow::Result<()> {
        live_access(rowboat_core::Engine::Postgres).await
    }
    #[tokio::test]
    #[ignore = "Requires disposable MySQL on 13309"]
    async fn gui_pass5_access_mysql_review_staleness_and_apply() -> anyhow::Result<()> {
        live_access(rowboat_core::Engine::MySql).await
    }
    use super::{api, evidence_known, fingerprint, state_label};
    use rowboat_admin::access_matrix::{
        AccessContext, AccessObject, AccessRequest, AccessState, Principal,
    };
    #[test]
    fn unknown_is_not_denied_and_review_identity_includes_principal_object_and_role_context() {
        let mut row = api::AccessRow {
            object: AccessObject::Namespace("public".into()),
            privilege: "USAGE".into(),
            effective: AccessState::Unknown,
            grantable: AccessState::Unknown,
            provenance: vec![],
        };
        assert!(!evidence_known(&row, false));
        row.effective = AccessState::Denied;
        assert!(evidence_known(&row, false));
        assert!(!evidence_known(&row, true));
        assert_ne!(
            state_label(AccessState::Unknown),
            state_label(AccessState::Denied)
        );
        let request = AccessRequest {
            principal: Principal::Postgres("alice".into()),
            objects: vec![AccessObject::Namespace("public".into())],
            context: AccessContext::DefaultRoles,
        };
        let mut changed = request.clone();
        changed.principal = Principal::Postgres("bob".into());
        assert_ne!(fingerprint(&request), fingerprint(&changed));
        changed = request.clone();
        changed.context = AccessContext::CurrentSession;
        assert_ne!(fingerprint(&request), fingerprint(&changed));
        changed = request.clone();
        changed.objects = vec![AccessObject::Namespace("other".into())];
        assert_ne!(fingerprint(&request), fingerprint(&changed));
    }
}
