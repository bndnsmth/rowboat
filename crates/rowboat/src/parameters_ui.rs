//! A private draft. Only Done or an explicit, scope-checked Run updates the tab.
use super::*;
use crate::workspace_model::Route;
use gpui_kit::base::input::TextareaState;
use rowboat_core::execution::{RunScope, execution_range};
use serde_json::{Map, Value};
use std::ops::Range;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Number,
    Boolean,
    Empty,
    Null,
}
const KINDS: [(Kind, &str); 5] = [
    (Kind::Text, "Text"),
    (Kind::Number, "Number"),
    (Kind::Boolean, "Boolean"),
    (Kind::Empty, "Empty text"),
    (Kind::Null, "SQL NULL"),
];
struct Field {
    name: String,
    kind: Kind,
    input: Entity<InputState>,
}
impl Field {
    fn value(&self, cx: &App, switching: bool) -> anyhow::Result<Option<Value>> {
        let text = self.input.read(cx).value();
        let name = &self.name;
        Ok(Some(match self.kind {
            Kind::Null => Value::Null,
            Kind::Empty => Value::String(String::new()),
            Kind::Text if switching && text.is_empty() => return Ok(None),
            Kind::Text => {
                anyhow::ensure!(
                    !text.is_empty(),
                    "Enter :{name} or choose Empty text or SQL NULL."
                );
                Value::String(text.to_string())
            }
            Kind::Number => Value::Number(
                text.parse()
                    .map_err(|_| anyhow::anyhow!(":{name} needs a JSON number."))?,
            ),
            Kind::Boolean => Value::Bool(
                text.parse()
                    .map_err(|_| anyhow::anyhow!(":{name} needs true or false."))?,
            ),
        }))
    }
}

pub(super) struct Draft {
    tab: usize,
    route: Route,
    scope: RunScope,
    editing: bool,
    sql: SharedString,
    range: Option<Range<usize>>,
    names: Vec<String>,
    original: SharedString,
    raw: Option<Entity<TextareaState>>,
    fields: Vec<Field>,
    subscriptions: Vec<Subscription>,
    error: Option<String>,
}

fn object(text: &str) -> anyhow::Result<Map<String, Value>> {
    forms::parameters(text)?;
    Ok(if text.trim().is_empty() {
        Map::new()
    } else {
        serde_json::from_str(text)?
    })
}

impl Draft {
    fn edit(&mut self, text: String, raw: bool, w: &mut Window, cx: &mut Context<Workbench>) {
        self.subscriptions.clear();
        self.fields.clear();
        self.raw = None;
        let values = object(&text);
        if raw || self.names.is_empty() || values.is_err() {
            let input = forms::textarea(text, w, cx);
            self.subscriptions
                .push(cx.subscribe(&input, Workbench::parameter_changed));
            input.update(cx, |e, cx| e.focus(w, cx));
            self.raw = Some(input);
            return;
        }
        let values = values.unwrap();
        for name in &self.names {
            let (kind, value) = match values.get(name) {
                Some(Value::Null) => (Kind::Null, String::new()),
                Some(Value::String(v)) if v.is_empty() => (Kind::Empty, String::new()),
                Some(Value::String(v)) if v.contains(['\r', '\n']) => {
                    // Never normalize an existing multiline value into a single line.
                    self.edit(text, true, w, cx);
                    return;
                }
                Some(Value::String(v)) => (Kind::Text, v.clone()),
                Some(Value::Number(v)) => (Kind::Number, v.to_string()),
                Some(Value::Bool(v)) => (Kind::Boolean, v.to_string()),
                _ => (Kind::Text, String::new()),
            };
            let input = forms::input(value, format!("Value for :{name}"), w, cx);
            self.subscriptions
                .push(cx.subscribe(&input, Workbench::parameter_changed));
            self.fields.push(Field {
                name: name.clone(),
                kind,
                input,
            });
        }
        if let Some(field) = self
            .fields
            .iter()
            .find(|f| !values.contains_key(&f.name))
            .or_else(|| {
                self.fields
                    .iter()
                    .find(|f| !matches!(f.kind, Kind::Empty | Kind::Null))
            })
        {
            field.input.update(cx, |e, cx| e.focus(w, cx));
        }
    }

    fn text(&self, switching: bool, w: &mut Window, cx: &mut App) -> anyhow::Result<String> {
        if let Some(raw) = &self.raw {
            let text = raw.read(cx).value().to_string();
            if let Err(error) = forms::parameters(&text) {
                raw.update(cx, |e, cx| e.focus(w, cx));
                return Err(error);
            }
            return Ok(text);
        }
        let mut values = object(&self.original)?;
        for field in &self.fields {
            match field.value(cx, switching) {
                Ok(Some(value)) => {
                    values.insert(field.name.clone(), value);
                }
                Ok(None) => {
                    values.remove(&field.name);
                }
                Err(error) => {
                    field.input.update(cx, |e, cx| e.focus(w, cx));
                    return Err(error);
                }
            }
        }
        Ok(serde_json::to_string_pretty(&values)?)
    }
}

impl Workbench {
    fn parameter_changed<T: 'static>(
        &mut self,
        _: Entity<T>,
        event: &InputEvent,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change)
            && let Some(draft) = &mut self.advanced.parameters
            && draft.error.take().is_some()
        {
            cx.notify();
        }
    }

    pub(crate) fn open_parameters(
        &mut self,
        intent: Option<(RunScope, bool)>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let tab = &self.tabs[self.active_tab];
        let engine = self.execution_engine();
        let editor = tab.editor.read(cx);
        let sql = editor.value();
        let selected = editor.selected_range();
        let (scope, editing) = intent.unwrap_or({
            (
                if selected.is_empty() {
                    RunScope::Current
                } else {
                    RunScope::Selection
                },
                false,
            )
        });
        let range = execution_range(engine, &sql, selected, editor.cursor(), scope).ok();
        let names = range
            .as_ref()
            .and_then(|r| rowboat_admin::query::named_parameters(engine, &sql[r.clone()]).ok())
            .filter(|names| names.len() <= 64)
            .unwrap_or_default()
            .into_iter()
            .map(str::to_owned)
            .collect();
        self.advanced.parameters = Some(Draft {
            tab: tab.id,
            route: self.tx.route,
            scope,
            editing,
            sql,
            range,
            names,
            original: tab.parameters.read(cx).value(),
            raw: None,
            fields: vec![],
            subscriptions: vec![],
            error,
        });
        self.tabs[self.active_tab].show_parameters = true;
        cx.notify();
    }

    pub(crate) fn dismiss_parameters(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let tab = &mut self.tabs[self.active_tab];
        tab.show_parameters = false;
        tab.editor.update(cx, |e, cx| e.focus(w, cx));
        self.advanced.parameters = None;
        cx.notify();
    }

    fn finish_parameters(&mut self, run: bool, w: &mut Window, cx: &mut Context<Self>) {
        let engine = self.execution_engine();
        let Some(draft) = self.advanced.parameters.as_mut() else {
            return;
        };
        let tab = &self.tabs[self.active_tab];
        if !tab.show_parameters
            || tab.id != draft.tab
            || draft.route != self.tx.route
            || self.close_requested
        {
            return;
        }
        let result = draft.text(false, w, cx).and_then(|text| {
            if run {
                let editor = tab.editor.read(cx);
                let range = execution_range(
                    engine,
                    &editor.value(),
                    editor.selected_range(),
                    editor.cursor(),
                    draft.scope,
                )?;
                anyhow::ensure!(
                    editor.value() == draft.sql && Some(&range) == draft.range.as_ref(),
                    "SQL or selection changed. Close and review the new scope."
                );
                let values = forms::parameters(&text)?;
                for name in rowboat_admin::query::named_parameters(engine, &draft.sql[range])? {
                    anyhow::ensure!(values.contains_key(name), "Missing named parameter :{name}");
                }
            }
            Ok(text)
        });
        let text = match result {
            Ok(text) => text,
            Err(error) => {
                draft.error = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        let (scope, editing) = (draft.scope, draft.editing);
        if object(&tab.parameters.read(cx).value()).ok() != object(&text).ok() {
            tab.parameters.update(cx, |e, cx| e.set_value(text, w, cx));
        }
        self.dismiss_parameters(w, cx);
        if run {
            self.run_query_scope(scope, editing, cx);
        }
        cx.notify();
    }

    pub(crate) fn render_parameters(
        &mut self,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.advanced.parameters.is_none() {
            self.open_parameters(None, None, cx);
        }
        let draft = self.advanced.parameters.as_mut().unwrap();
        if draft.raw.is_none() && draft.fields.is_empty() {
            // A draft containing only NULL/empty fields has no mounted text input.
            w.focus(&self.modal_focus, cx);
            draft.edit(draft.original.to_string(), false, w, cx);
        }
        let mut body = column().p_4().gap_2().child(
            label(
                "Numbers and booleans are validated. Non-NULL values use escaped text literals.",
                cx,
            )
            .whitespace_normal(),
        );
        if let Some(raw) = &draft.raw {
            body = body
                .child(label("JSON object · e.g. {\"id\": 42, \"name\": null}", cx))
                .child(
                    ui::textarea("parameter-json", raw, w, cx)
                        .accessibility_label("Query parameters · JSON object")
                        .font_family(cx.omarchy().mono_font.clone())
                        .h(px(196.)),
                );
        }
        for (index, field) in draft.fields.iter().enumerate() {
            let name = format!(":{}", field.name);
            let weak = cx.weak_entity();
            let kind = field.kind;
            let title = KINDS.iter().find(|k| k.0 == kind).unwrap().1;
            let picker = ui::menu(
                ("parameter-kind", index),
                ui::menu_button(("parameter-type", index), name.clone(), title, cx)
                    .debug_selector(move || format!("parameter-type-{index}")),
                KINDS
                    .iter()
                    .map(|(k, label)| ui::MenuItem::new(*label).checked(*k == kind))
                    .collect(),
                move |i, w, cx| {
                    let _ = weak.update(cx, |s, cx| {
                        if let Some(draft) = &mut s.advanced.parameters
                            && let Some(f) = draft.fields.get_mut(index)
                        {
                            draft.error = None;
                            f.kind = KINDS[i].0;
                            if !matches!(f.kind, Kind::Empty | Kind::Null) {
                                f.input.update(cx, |e, cx| e.focus(w, cx));
                            } else {
                                w.focus(&s.modal_focus, cx);
                            }
                            cx.notify();
                        }
                    });
                },
            );
            let mut line = row()
                .child(ui::with_tooltip(
                    div()
                        .id(("parameter-label", index))
                        .w(px(138.))
                        .truncate()
                        .font_family(cx.omarchy().mono_font.clone())
                        .child(name.clone()),
                    name,
                ))
                .child(picker);
            if !matches!(kind, Kind::Empty | Kind::Null) {
                line = line.child(div().flex_1().min_w_0().child(ui::input(
                    ("parameter-value", index),
                    &field.input,
                    w,
                    cx,
                )));
            }
            body = body.child(line);
        }
        let raw = draft.raw.is_some();
        let show_fields = !draft.names.is_empty();
        let scope = match draft.scope {
            RunScope::Current => "Run current",
            RunScope::Selection => "Run selection",
            _ => "Run all",
        };
        let title = if draft.editing {
            format!("{scope} for editing")
        } else {
            scope.into()
        };
        let can_run = draft.range.is_some()
            && self.tabs[self.active_tab].connection_id.as_ref()
                == self.profile.as_ref().map(|p| &p.id);
        let mut footer = column().gap_2();
        if let Some(error) = &draft.error {
            footer = footer.child(
                label(error.clone(), cx)
                    .id("parameter-error")
                    .role(Role::Alert)
                    .aria_label(error.clone())
                    .debug_selector(|| "parameter-error".into())
                    .text_color(cx.omarchy().warning)
                    .whitespace_normal(),
            );
        } else {
            footer = footer.child(
                label(
                    "Values stay in this tab. History keeps only the SQL template.",
                    cx,
                )
                .whitespace_normal(),
            );
        }
        let buttons = row()
            .flex_wrap()
            .when(show_fields, |r| {
                r.child(
                    action(
                        "parameter-mode",
                        if raw { "Named fields" } else { "Raw JSON" },
                        false,
                        true,
                        cx,
                        move |s, w, cx| {
                            if let Some(draft) = &mut s.advanced.parameters {
                                match draft.text(true, w, cx) {
                                    Ok(text) => {
                                        draft.error = None;
                                        if raw {
                                            draft.original = text.clone().into();
                                        }
                                        w.focus(&s.modal_focus, cx);
                                        draft.edit(text, !raw, w, cx);
                                        if raw && draft.raw.is_some() {
                                            draft.error =
                                                Some("Use raw JSON for multiline values.".into());
                                        }
                                    }
                                    Err(error) => draft.error = Some(error.to_string()),
                                }
                                cx.notify();
                            }
                        },
                    )
                    .debug_selector(|| "parameter-mode".into()),
                )
            })
            .child(div().flex_1())
            .child(
                action("apply-parameters", "Done", false, true, cx, |s, w, cx| {
                    s.finish_parameters(false, w, cx)
                })
                .debug_selector(|| "apply-parameters".into()),
            )
            .child(
                action(
                    "run-parameters",
                    title,
                    true,
                    can_run && !self.busy && self.sql_session_ready() && self.changes.is_empty(),
                    cx,
                    |s, w, cx| s.finish_parameters(true, w, cx),
                )
                .debug_selector(|| "run-parameters".into()),
            );
        self.modal(
            "query-parameters",
            "Query parameters",
            ui::form_panel("parameter-scroll", body, footer.child(buttons), w, cx).w(px(600.)),
            cx,
        )
    }
}
