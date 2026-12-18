//! Inspect metadata without navigating the grid, changing its edit proof,
//! executing editor SQL, or replacing a captured plan.
use super::*;
use rowboat_core::Structure;
use rowboat_services::DefinitionReference;
use uuid::Uuid;

pub(crate) struct Inspection {
    request: Uuid,
    tab: usize,
    label: String,
    from_plan: bool,
    search: Entity<InputState>,
    _subscription: Subscription,
    result: Option<Result<(TableRef, Structure), String>>,
}

pub(crate) fn matches(needle: &str, parts: &[&str]) -> bool {
    needle.is_empty() || parts.iter().any(|s| s.to_lowercase().contains(needle))
}

impl Workbench {
    pub(crate) fn definition_heading(&self) -> &'static str {
        if self
            .profile
            .as_ref()
            .is_some_and(|p| p.engine == Engine::Postgres)
        {
            "DEFINITION · RECONSTRUCTED FROM CATALOG · MAY BE INCOMPLETE"
        } else {
            "DEFINITION"
        }
    }

    pub(crate) fn can_inspect_definition(&self) -> bool {
        self.sql_session_ready()
            && !self.busy
            && !self.close_requested
            && !self.transaction
            && self.changes.is_empty()
            && !self.has_row_draft()
            && self.tabs[self.active_tab].connection_id.as_ref()
                == self.profile.as_ref().map(|p| &p.id)
    }

    pub(crate) fn editor_definition(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.sql_composition_active(w, cx) {
            return;
        }
        let Some(db) = self.database.as_ref() else {
            return;
        };
        let editor = self.tabs[self.active_tab].editor.read(cx);
        let sql = editor.value();
        let Ok(range) = self.current_execution_range(cx) else {
            self.fail("Finish the statement before inspecting its definition.".into());
            cx.notify();
            return;
        };
        let offset = editor.cursor().saturating_sub(range.start).min(range.len());
        match rowboat_services::definition_references(db.engine(), &sql[range], Some(offset)) {
            Ok(mut references) => self.inspect_definition(references.remove(0), false, w, cx),
            Err(e) => {
                self.fail(e.to_string());
                cx.notify();
            }
        }
    }

    pub(crate) fn inspect_definition(
        &mut self,
        reference: DefinitionReference,
        from_plan: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_inspect_definition()
            || self.advanced.definition.is_some()
            || self.shared.borrow().shell_modal_open
            || self.page != Page::Query
            || if from_plan {
                !self
                    .explain
                    .as_ref()
                    .is_some_and(|e| e.open && !e.pending && e.route == self.tx.route)
            } else {
                self.modal_open()
            }
        {
            return;
        }
        let Some(db) = self.database.clone() else {
            return;
        };
        let request = Uuid::new_v4();
        let search = forms::input("", "Search columns, keys and indexes…", w, cx);
        let subscription = cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify());
        self.pending_focus = Some(search.read(cx).focus_handle(cx));
        self.advanced.definition = Some(Inspection {
            request,
            label: reference.label(),
            tab: self.tabs[self.active_tab].id,
            from_plan,
            search,
            _subscription: subscription,
            result: None,
        });
        self.dismiss_completions(cx);
        self.busy = true;
        self.status = "Reading structure…".into();
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = reference.load(&db).await.map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::Definition {
                request,
                result: Box::new(result),
            });
        });
        cx.notify();
    }

    pub(crate) fn receive_definition(
        &mut self,
        request: Uuid,
        result: Result<(TableRef, Structure), String>,
    ) {
        if let Some(view) = self
            .advanced
            .definition
            .as_mut()
            .filter(|v| v.request == request)
        {
            self.busy = false;
            self.status = if result.is_ok() {
                "Structure loaded · metadata only"
            } else {
                "Structure unavailable"
            }
            .into();
            view.result = Some(result);
        }
    }

    pub(crate) fn dismiss_definition(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.busy {
            return false;
        }
        let Some(view) = self.advanced.definition.take() else {
            return false;
        };
        if view.from_plan {
            w.focus(&self.modal_focus, cx);
        } else if self.tabs[self.active_tab].id == view.tab {
            self.tabs[self.active_tab]
                .editor
                .update(cx, |e, cx| e.focus(w, cx));
        }
        cx.notify();
        true
    }

    pub(crate) fn render_definition(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let view = self.advanced.definition.as_ref().unwrap();
        let mut body = column().gap_2().p_4();
        let mut title = view.label.clone();
        let mut footer = row()
            .child(
                action(
                    "definition-back",
                    if view.from_plan {
                        "← Back to plan"
                    } else {
                        "← Back to SQL"
                    },
                    false,
                    !self.busy,
                    cx,
                    |s, w, cx| {
                        s.dismiss_definition(w, cx);
                    },
                )
                .debug_selector(|| "definition-back".into()),
            )
            .child(div().flex_1());
        match &view.result {
            None => body = body.child("Reading catalog metadata…"),
            Some(Err(error)) => {
                body = body.child(label(error.clone(), cx).text_color(cx.omarchy().warning))
            }
            Some(Ok((table, info))) => {
                title = format!("{}.{}", table.schema, table.name);
                let needle = view.search.read(cx).value().trim().to_lowercase();
                let lines = info
                    .columns
                    .iter()
                    .map(|col| {
                        format!(
                            "{}   {}   {}{}",
                            col.name,
                            col.data_type,
                            if col.primary_key {
                                "PRIMARY KEY · "
                            } else {
                                ""
                            },
                            if col.nullable { "NULL" } else { "NOT NULL" }
                        )
                    })
                    .chain(info.indexes.iter().map(|i| {
                        format!(
                            "{}INDEX  {}   {}",
                            if i.unique { "UNIQUE " } else { "" },
                            i.name,
                            i.columns
                        )
                    }))
                    .chain(info.foreign_keys.iter().map(|k| {
                        format!(
                            "FOREIGN KEY  {}   {} → {} ({})",
                            k.name, k.columns, k.referenced_table, k.referenced_columns
                        )
                    }));
                let mut count = 0;
                for line in lines.filter(|s| matches(&needle, &[s])).take(501) {
                    count += 1;
                    if count > 500 {
                        body = body.child(label("First 500 matches · narrow the search", cx));
                        break;
                    }
                    body = body.child(
                        div()
                            .font_family(cx.omarchy().mono_font.clone())
                            .py_1()
                            .child(line),
                    );
                }
                if count == 0 {
                    body = body.child("No matching metadata");
                }
                if info.definition.is_empty() {
                    body = body.child(label(
                        "Definition unavailable · metadata may be incomplete",
                        cx,
                    ));
                } else {
                    footer = footer.child(action(
                        "definition-copy",
                        "Copy DDL",
                        false,
                        true,
                        cx,
                        |s, _, cx| {
                            if let Some(Ok((_, info))) = s
                                .advanced
                                .definition
                                .as_ref()
                                .and_then(|v| v.result.as_ref())
                            {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    info.definition.clone(),
                                ));
                            }
                        },
                    ));
                    if needle.is_empty() {
                        body = body.child(section(self.definition_heading(), cx)).child(
                            div().font_family(cx.omarchy().mono_font.clone()).child(
                                crate::sql_editor::preview(
                                    info.definition.chars().take(16384).collect(),
                                    cx.omarchy(),
                                ),
                            ),
                        );
                        if info.definition.chars().nth(16384).is_some() {
                            body =
                                body.child(label("Preview truncated · Copy DDL for full text", cx));
                        }
                    }
                }
            }
        }
        let top = column()
            .gap_2()
            .px_4()
            .pt_3()
            .child(label(
                format!(
                    "{} · Visible metadata only · no table rows",
                    self.target_title()
                ),
                cx,
            ))
            .child(
                ui::input("definition-search", &view.search, w, cx)
                    .debug_selector(|| "definition-search".into()),
            );
        self.modal(
            "table-definition",
            format!("Structure · {title}"),
            column()
                .w(px(740.))
                .min_h_0()
                .child(top)
                .child(ui::form_panel("definition-scroll", body, footer, w, cx)),
            cx,
        )
    }
}
