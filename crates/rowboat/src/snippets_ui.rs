//! Reusable literal templates and native linked multi-selection placeholder editing.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::Workbench,
    forms,
    view::{action, column, label, row},
    workspace_model::Route,
};
use gpui_kit::{
    base::input::{InputState, TextareaState},
    prelude::*,
    *,
};
use rowboat_services::{SnippetTabstop, SnippetTemplate};
use std::{collections::BTreeMap, ops::Range};

pub struct SnippetForm {
    library_scroll: ScrollHandle,
    editor_scroll: ScrollHandle,
    original: Option<String>,
    id: String,
    name: Entity<InputState>,
    trigger: Entity<InputState>,
    body: Entity<TextareaState>,
}
pub struct SnippetSession {
    route: Route,
    tab: usize,
    text: String,
    stops: Vec<SnippetTabstop>,
    index: usize,
    final_caret: usize,
}

// Native multi-caret typing replaces all active ranges together. Accept only an identical
// replacement at every linked occurrence, preserving every byte outside those occurrences.
fn linked_edits(
    old: &str,
    new: &str,
    ranges: &[Range<usize>],
) -> Option<Vec<(Range<usize>, usize)>> {
    if ranges.is_empty() {
        return None;
    }
    let mut ranges = ranges.to_vec();
    ranges.sort_by_key(|r| r.start);
    if ranges.windows(2).any(|w| w[0].end > w[1].start) {
        return None;
    }
    let delta = new.len() as isize - old.len() as isize;
    if delta % ranges.len() as isize != 0 {
        return None;
    }
    let delta = delta / ranges.len() as isize;
    let mut cursor = 0;
    let mut out = 0;
    let mut replacement = None;
    let mut edits = vec![];
    for range in ranges {
        let length = (range.len() as isize + delta).try_into().ok()?;
        let unchanged = old.get(cursor..range.start)?;
        if new.get(out..out + unchanged.len())? != unchanged {
            return None;
        }
        out += unchanged.len();
        let value = new.get(out..out + length)?;
        if replacement.is_some_and(|prior| prior != value) {
            return None;
        }
        replacement = Some(value);
        out += length;
        cursor = range.end;
        edits.push((range, length));
    }
    (old.get(cursor..)? == new.get(out..)?).then_some(edits)
}
fn shifted(offset: usize, edits: &[(Range<usize>, usize)], end: bool) -> usize {
    let mut delta = 0isize;
    for (range, len) in edits {
        if offset < range.start || (offset == range.start && !end) {
            break;
        }
        if offset < range.end || (range.is_empty() && offset == range.start) {
            return (range.start as isize + delta) as usize + if end { *len } else { 0 };
        }
        delta += *len as isize - range.len() as isize;
    }
    (offset as isize + delta) as usize
}
impl Workbench {
    pub fn snippet_active(&self, tab: usize) -> bool {
        self.snippet_session
            .as_ref()
            .is_some_and(|s| s.route == self.tx.route && s.tab == tab)
    }
    pub fn show_snippets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.close_requested || self.has_extension_dialog() {
            return;
        }
        self.edit_snippet(None, window, cx);
    }
    fn edit_snippet(
        &mut self,
        template: Option<SnippetTemplate>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let original = template
            .as_ref()
            .map(|t| serde_json::to_string(t).expect("snippet serializes"));
        let template = template.unwrap_or_else(|| SnippetTemplate {
            id: uuid::Uuid::new_v4().to_string(),
            name: String::new(),
            trigger: String::new(),
            body: "SELECT ${column:*} FROM ${table} WHERE ${column} = ${1:value};${0}".into(),
        });
        self.snippet_form = Some(SnippetForm {
            library_scroll: self
                .snippet_form
                .as_ref()
                .map(|f| f.library_scroll.clone())
                .unwrap_or_default(),
            editor_scroll: ScrollHandle::new(),
            original,
            id: template.id,
            name: forms::input(template.name, "Name", window, cx),
            trigger: forms::input(template.trigger, "ASCII trigger", window, cx),
            body: forms::textarea(template.body, window, cx),
        });
        self.error = None;
        let form = self.snippet_form.as_ref().unwrap();
        form.name.update(cx, |n, cx| n.focus(window, cx));
        cx.notify();
    }
    fn save_snippet(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &self.snippet_form else {
            return;
        };
        let template = SnippetTemplate {
            id: form.id.clone(),
            name: form.name.read(cx).value().to_string(),
            trigger: form.trigger.read(cx).value().to_string(),
            body: form.body.read(cx).value().to_string(),
        };
        let result = (|| {
            anyhow::ensure!(self.shared.borrow().writable, "App data is not writable");
            template.validate()?;
            let existing = &self.shared.borrow().state.snippet_templates;
            anyhow::ensure!(
                existing
                    .iter()
                    .find(|t| t.id == template.id)
                    .map(serde_json::to_string)
                    .transpose()?
                    == form.original,
                "Template changed in another window; reopen it before saving"
            );
            anyhow::ensure!(
                existing
                    .iter()
                    .all(|t| t.id == template.id || t.trigger != template.trigger),
                "Trigger already belongs to another template"
            );
            anyhow::ensure!(
                existing.len() < 256 || existing.iter().any(|t| t.id == template.id),
                "At most 256 templates"
            );
            anyhow::Ok(())
        })();
        match result {
            Ok(()) => {
                let original = serde_json::to_string(&template).expect("snippet serializes");
                self.edit_state(|state| {
                    state.snippet_templates.retain(|t| t.id != template.id);
                    state.snippet_templates.push(template);
                });
                if let Some(form) = &mut self.snippet_form {
                    form.original = Some(original);
                }
                self.error = None;
                self.status = "Reusable snippet template saved".into();
            }
            Err(e) => self.fail(format!("{e:#}")),
        }
        cx.notify();
    }
    pub fn insert_snippet(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.close_requested {
            return;
        }
        let Some(template) = self
            .shared
            .borrow()
            .state
            .snippet_templates
            .iter()
            .find(|t| t.id == id)
            .cloned()
        else {
            return;
        };
        let expansion = match rowboat_services::expand_snippet(&template, &BTreeMap::new()) {
            Ok(e) => e,
            Err(e) => {
                self.fail(format!("{e:#}"));
                return;
            }
        };
        let tab = &self.tabs[self.active_tab];
        let range = tab.editor.read(cx).selected_range();
        let base = range.start;
        let mut stops = expansion.tabstops;
        for stop in &mut stops {
            for r in &mut stop.ranges {
                r.start += base;
                r.end += base;
            }
        }
        let final_caret = base + expansion.final_caret;
        tab.editor.update(cx, |e, cx| {
            crate::sql_editor::replace_range(e, range, expansion.text, window, cx);
            e.focus(window, cx);
        });
        self.snippet_session = Some(SnippetSession {
            route: self.tx.route,
            tab: tab.id,
            text: tab.editor.read(cx).value().to_string(),
            stops,
            index: 0,
            final_caret,
        });
        self.snippet_form = None;
        self.select_snippet_stop(window, cx);
        self.status = "Snippet inserted literally · Tab / Shift+Tab navigate linked placeholders; Esc ends navigation".into();
        cx.notify();
    }
    fn select_snippet_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = &self.snippet_session else {
            return;
        };
        let ranges = session
            .stops
            .get(session.index)
            .map(|s| s.ranges.clone())
            .unwrap_or_else(|| std::iter::once(session.final_caret..session.final_caret).collect());
        self.tabs[self.active_tab].editor.update(cx, |e, cx| {
            if let Some(first) = ranges.first() {
                e.set_selected_range(first.clone(), cx);
                for range in &ranges[1..] {
                    e.add_selection(range.clone(), cx);
                }
            }
            e.focus(window, cx);
        });
        if session.index >= session.stops.len() {
            self.snippet_session = None;
        }
    }
    pub fn advance_snippet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.navigate_snippet(false, window, cx)
    }
    pub fn previous_snippet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.navigate_snippet(true, window, cx)
    }
    pub fn expand_snippet_trigger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.close_requested || self.has_extension_dialog() {
            return;
        }
        let editor = self.tabs[self.active_tab].editor.clone();
        let text = editor.read(cx).value().to_string();
        let mut range = editor.read(cx).selected_range();
        if range.is_empty() {
            let caret = editor.read(cx).cursor();
            let mut start = caret;
            while start > 0
                && (text.as_bytes()[start - 1].is_ascii_alphanumeric()
                    || b"_-.".contains(&text.as_bytes()[start - 1]))
            {
                start -= 1;
            }
            range = start..caret;
        }
        let Some(id) = self
            .shared
            .borrow()
            .state
            .snippet_templates
            .iter()
            .find(|t| Some(t.trigger.as_str()) == text.get(range.clone()))
            .map(|t| t.id.clone())
        else {
            self.status="Select an exact snippet trigger or place the caret immediately after it, then Ctrl+Shift+Space".into();
            cx.notify();
            return;
        };
        editor.update(cx, |e, cx| e.set_selected_range(range, cx));
        self.insert_snippet(&id, window, cx);
    }
    fn navigate_snippet(
        &mut self,
        reverse: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.close_requested || self.busy {
            return false;
        }
        let Some(mut session) = self.snippet_session.take() else {
            return false;
        };
        let tab = &self.tabs[self.active_tab];
        if session.route != self.tx.route || session.tab != tab.id {
            return false;
        }
        let text = tab.editor.read(cx).value().to_string();
        if text != session.text {
            let Some(edits) = session
                .stops
                .get(session.index)
                .and_then(|stop| linked_edits(&session.text, &text, &stop.ranges))
            else {
                self.status =
                    "Snippet navigation ended: editing moved outside the linked placeholder".into();
                return false;
            };
            for stop in &mut session.stops {
                for range in &mut stop.ranges {
                    *range = shifted(range.start, &edits, false)..shifted(range.end, &edits, true);
                }
            }
            session.final_caret = shifted(session.final_caret, &edits, true);
        }
        session.text = text;
        session.index = if reverse {
            session.index.saturating_sub(1)
        } else {
            session.index + 1
        };
        self.snippet_session = Some(session);
        self.select_snippet_stop(window, cx);
        cx.notify();
        true
    }
    pub fn render_snippets(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let form = self.snippet_form.as_ref().unwrap();
        let theme = cx.omarchy().clone();
        let saved = &self.state.snippet_templates;
        let writable = self.shared.borrow().writable;
        let mut library = column().p_2().gap_1();
        if saved.is_empty() {
            library = library.child(
                column()
                    .p_3()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("No templates yet"),
                    )
                    .child(label("Save a template to reuse it in any SQL editor.", cx)),
            );
        }
        for template in saved.iter().take(256) {
            let edit = template.clone();
            let insert = template.id.clone();
            let active = form.id == template.id;
            library = library.child(
                row()
                    .gap_1()
                    .child(
                        action(
                            format!("edit-template-{}", template.id),
                            "",
                            false,
                            true,
                            cx,
                            move |s, w, cx| s.edit_snippet(Some(edit.clone()), w, cx),
                        )
                        .accessibility_label(template.name.clone())
                        .flex_1()
                        .min_w_0()
                        .justify_start()
                        .px_2()
                        .when(active, |b| {
                            b.bg(theme.hover_fill()).text_color(theme.foreground)
                        })
                        .child(
                            column()
                                .flex_1()
                                .gap_1()
                                .child(div().truncate().child(template.name.clone()))
                                .child(
                                    label(template.trigger.clone(), cx)
                                        .font_family(theme.mono_font.clone())
                                        .truncate(),
                                ),
                        ),
                    )
                    .child(crate::view::icon_action(
                        format!("insert-template-{}", template.id),
                        ui::IconName::ArrowRight,
                        "Insert saved template without running it",
                        true,
                        cx,
                        move |s, w, cx| s.insert_snippet(&insert, w, cx),
                    )),
            );
        }
        let rail = column()
            .w(px(218.))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .child(
                row()
                    .pl_4()
                    .pr_2()
                    .pt_3()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Saved"))
                    .child(div().flex_1())
                    .child(
                        action("new-snippet", "New", false, true, cx, |s, w, cx| {
                            s.edit_snippet(None, w, cx)
                        })
                        .child(ui::icon(ui::IconName::Plus).size(px(14.))),
                    ),
            )
            .child(ui::scroll_view(
                "templates-list",
                &form.library_scroll,
                library,
                window,
                cx,
            ));
        let editor = column()
            .gap_4()
            .p_5()
            .child(
                row()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        column()
                            .flex_1()
                            .min_w(px(160.))
                            .gap_1()
                            .child(label("Template name", cx))
                            .child(ui::input("snippet-name", &form.name, window, cx)),
                    )
                    .child(
                        column()
                            .w(px(150.))
                            .gap_1()
                            .child(label("Trigger · ASCII", cx))
                            .child(ui::input("snippet-trigger", &form.trigger, window, cx)),
                    ),
            )
            .child(
                column().gap_1().child(label("SQL template", cx)).child(
                    ui::textarea("snippet-body", &form.body, window, cx)
                        .font_family(theme.mono_font.clone())
                        .h(px(174.)),
                ),
            )
            .child(
                column()
                    .gap_2()
                    .child(div().font_weight(FontWeight::MEDIUM).child("Placeholders"))
                    .children(
                        [
                            ("${name:default}", "Repeat a name to link edits."),
                            ("${1:value}", "Tab moves between numbered fields."),
                            (
                                "${0}   $$",
                                "Final cursor position and a literal dollar sign.",
                            ),
                        ]
                        .into_iter()
                        .map(|(code, hint)| {
                            row()
                                .child(
                                    div()
                                        .w(px(128.))
                                        .flex_shrink_0()
                                        .font_family(theme.mono_font.clone())
                                        .text_color(theme.accent)
                                        .child(code),
                                )
                                .child(label(hint, cx))
                        }),
                    ),
            );
        let footer = row()
            .flex_wrap()
            .flex_shrink_0()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme.border)
            .when_some(form.original.clone(), |r, original| {
                let id = form.id.clone();
                r.child(crate::view::remove_saved(
                    "delete-template",
                    "Delete saved template",
                    writable,
                    cx,
                    move |s, w, cx| {
                        if !s.shared.borrow().writable
                            || s.snippet_form.as_ref().is_none_or(|f| f.id != id)
                        {
                            return;
                        }
                        let current = s
                            .shared
                            .borrow()
                            .state
                            .snippet_templates
                            .iter()
                            .find(|t| t.id == id)
                            .and_then(|t| serde_json::to_string(t).ok());
                        if current.as_deref() != Some(&original) {
                            s.fail(
                                "Template changed in another window; reopen before deleting".into(),
                            );
                            cx.notify();
                            return;
                        }
                        s.edit_state(|state| state.snippet_templates.retain(|t| t.id != id));
                        s.edit_snippet(None, w, cx);
                    },
                ))
            })
            .child(div().flex_1())
            .child(
                action(
                    "save-snippet",
                    if form.original.is_some() {
                        "Save changes"
                    } else {
                        "Save template"
                    },
                    true,
                    writable,
                    cx,
                    |s, _, cx| s.save_snippet(cx),
                )
                .debug_selector(|| "save-snippet".into()),
            );
        let compact = self
            .dialogs
            .size(
                "snippets",
                size(self.viewport.width, self.viewport.height - px(40.)),
            )
            .map_or(self.viewport.width - px(32.), |s| s.width)
            < px(680.);
        self.modal(
            "snippets",
            "SQL templates",
            div()
                .flex()
                .w(px(840.))
                .h(px(508.))
                .min_h_0()
                .when(compact, |d| d.flex_col())
                .child(rail.when(compact, |r| {
                    r.w_full().h(px(104.)).border_r_0().border_b_1()
                }))
                .child(
                    column()
                        .flex_1()
                        .child(ui::scroll_view(
                            "templates-scroll",
                            &form.editor_scroll,
                            editor,
                            window,
                            cx,
                        ))
                        .child(footer),
                ),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{linked_edits, shifted};
    #[test]
    fn snippet_tab_binding_only_overrides_native_editing_in_its_scoped_editor_context() {
        use crate::app::{Dismiss, NextSnippet};
        use gpui_kit::{KeyBinding, KeyContext, Keymap, Keystroke};
        let map = Keymap::new(vec![
            KeyBinding::new("tab", Dismiss, Some("Input")),
            KeyBinding::new("tab", NextSnippet, Some("RowboatSnippet > Input")),
        ]);
        let keys = [Keystroke::parse("tab").unwrap()];
        let plain = [
            KeyContext::parse("Rowboat").unwrap(),
            KeyContext::parse("RowboatSqlEditor").unwrap(),
            KeyContext::parse("Input").unwrap(),
        ];
        let linked = [
            KeyContext::parse("Rowboat").unwrap(),
            KeyContext::parse("RowboatSqlEditor RowboatSnippet").unwrap(),
            KeyContext::parse("Input").unwrap(),
        ];
        let (normal, _) = map.bindings_for_input(&keys, &plain);
        assert!(normal[0].action().as_any().is::<Dismiss>());
        let (snippet, _) = map.bindings_for_input(&keys, &linked);
        assert!(snippet[0].action().as_any().is::<NextSnippet>());
    }
    #[test]
    fn adjacent_tabstops_and_final_caret_remain_after_the_replaced_placeholder() {
        let edits = linked_edits("ab", "longb", std::slice::from_ref(&(0..1))).unwrap();
        assert_eq!(shifted(1, &edits, false), 4);
        assert_eq!(shifted(2, &edits, true), 5);
    }
    #[test]
    fn linked_multicaret_unicode_replacements_rebase_later_tabstops_and_reject_outside_edits() {
        let old = "é foo + foo end";
        let new = "é λλ + λλ end";
        let edits = linked_edits(old, new, &[3..6, 9..12]).unwrap();
        assert_eq!(shifted(13, &edits, false), 15);
        assert_eq!(shifted(6, &edits, true), 7);
        assert!(linked_edits(old, "é foo + bar end", &[3..6, 9..12]).is_none());
        assert!(linked_edits(old, "x foo + foo end", &[3..6, 9..12]).is_none());
        assert!(linked_edits(old, "é foo + foo END", &[3..6, 9..12]).is_none());
    }
}
