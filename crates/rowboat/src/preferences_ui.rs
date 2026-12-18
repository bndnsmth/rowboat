//! App-data-only preferences and scoped keymap replacement; native editing keys stay owned by inputs.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::*,
    forms,
    theme_controller::{self as themes, INTERFACE, MONOSPACE},
    view::{action, column, label, row},
};
use gpui_kit::{
    base::input::{InputEvent, InputState},
    prelude::*,
    *,
};
use rowboat_services::Preferences as AppPreferences;
use std::collections::BTreeMap;

pub struct PreferencesForm {
    original: AppPreferences,
    scroll: ScrollHandle,
    theme: Entity<ui::ChoiceState>,
    interface: Entity<ui::ChoiceState>,
    mono: Entity<ui::ChoiceState>,
    installed: Vec<String>,
    fields: BTreeMap<&'static str, Entity<InputState>>,
    shortcuts: BTreeMap<String, Entity<InputState>>,
    shortcut_filter: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
    pub(crate) section: PreferenceSection,
    ai: rowboat_services::ai::AiPreferences,
    probe: Option<(uuid::Uuid, rowboat_services::ai::AgentControl)>,
    probe_result: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreferenceSection {
    Appearance,
    Editor,
    Shortcuts,
    Ai,
}

pub(crate) fn theme_choices() -> Vec<ui::ChoiceItem> {
    let mut items = vec![
        ui::ChoiceItem::new("system", "Rowboat · follow light / dark"),
        ui::ChoiceItem::new("dark", "Rowboat Dark"),
        ui::ChoiceItem::new("light", "Rowboat Light"),
        ui::ChoiceItem::new("omarchy", "Follow Omarchy palette"),
    ];
    items.extend(
        crate::theme_controller::PALETTES
            .iter()
            .map(|p| ui::ChoiceItem::new(p.id, p.name)),
    );
    items
}

fn font_picker(
    installed: &[String],
    saved: &str,
    mono: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ui::ChoiceState> {
    let (label, default) = if mono {
        ("Monospace font", "JetBrains Mono · bundled")
    } else {
        ("Interface font", "Inter · bundled")
    };
    let mut items = vec![ui::ChoiceItem::new("", default)];
    if !mono {
        items.push(ui::ChoiceItem::new(".SystemUIFont", "System interface"));
    }
    items.extend(
        installed
            .iter()
            .filter(|f| !matches!(f.as_str(), INTERFACE | MONOSPACE | ".SystemUIFont"))
            .map(|f| ui::ChoiceItem::new(f.clone(), f.clone())),
    );
    let selected = items
        .iter()
        .position(|item| item.value.as_ref() == saved)
        .unwrap_or_else(|| {
            items.push(ui::ChoiceItem::new(
                saved.to_string(),
                format!("{saved} · missing, using bundled"),
            ));
            items.len() - 1
        });
    cx.new(|cx| {
        ui::ChoiceState::new(items, window, cx)
            .label(label)
            .default_selected(selected)
    })
}

fn selected_font<'a>(picker: &'a Entity<ui::ChoiceState>, cx: &'a App) -> &'a str {
    picker
        .read(cx)
        .selected()
        .map_or("", |item| item.value.as_ref())
}

// GPUI exposes family names, but no fixed-pitch flag. Measure only the chosen
// face, rather than loading every system font when the dialog opens.
fn fixed_pitch(family: &SharedString, cx: &App) -> bool {
    if family == MONOSPACE {
        return true;
    }
    let system = cx.text_system();
    let id = system.resolve_font(&font(family.clone()));
    let width = |ch| system.advance(id, px(16.), ch).ok().map(|s| s.width);
    width('0')
        .is_some_and(|w| w > px(0.) && ['i', 'W', ' '].into_iter().all(|c| width(c) == Some(w)))
}

impl PreferencesForm {
    fn reset_typography(&self, window: &mut Window, cx: &mut App) {
        for picker in [&self.interface, &self.mono] {
            picker.update(cx, |s, cx| s.set_selected(Some(0), cx));
        }
        let defaults = AppPreferences::default();
        for (id, size) in [
            ("interface_font_size", defaults.interface_font_size),
            ("editor_font_size", defaults.editor_font_size),
            ("grid_font_size", defaults.grid_font_size),
            ("grid_row_height", defaults.grid_row_height),
        ] {
            self.fields[id].update(cx, |s, cx| s.set_value(size.to_string(), window, cx));
        }
    }

    fn typography(
        &self,
        preview: &gpui_omarchy::Theme,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) -> Div {
        let t = cx.omarchy().clone();
        let ui_font = themes::family(
            selected_font(&self.interface, cx),
            INTERFACE,
            &self.installed,
        );
        let mono = themes::family(selected_font(&self.mono, cx), MONOSPACE, &self.installed);
        let size = |id, min, max, fallback| {
            self.fields[id]
                .read(cx)
                .value()
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| (min..=max).contains(v))
                .unwrap_or(fallback)
        };
        let ui_size = size("interface_font_size", 11., 16., 13.);
        let sql_size = size("editor_font_size", 10., 32., 15.);
        let grid_size = size("grid_font_size", 10., 32., 13.);
        let height = size("grid_row_height", 20., 64., 27.).max(grid_size * 1.5 + 2.);
        let mut families = row().gap_3();
        for (id, title, picker) in [
            ("interface-font", "Interface font", &self.interface),
            ("mono-font", "Monospace font", &self.mono),
        ] {
            families = families.child(
                column().flex_1().gap_1().child(label(title, cx)).child(
                    div()
                        .w_full()
                        .debug_selector(move || id.into())
                        .child(ui::combobox(id, picker, window, cx)),
                ),
            );
        }
        let mut sizes = row().gap_3().flex_wrap();
        for (id, title) in [
            ("interface_font_size", "Interface · 11–16 px"),
            ("editor_font_size", "SQL editor · 10–32 px"),
            ("grid_font_size", "Grid · 10–32 px"),
            ("grid_row_height", "Row height · 20–64 px"),
        ] {
            sizes = sizes.child(
                column()
                    .flex_1()
                    .min_w(px(108.))
                    .gap_1()
                    .child(label(title, cx))
                    .child(
                        div()
                            .debug_selector(move || id.into())
                            .child(ui::input(id, &self.fields[id], window, cx).aria_label(title)),
                    ),
            );
        }
        column()
            .gap_3()
            .pt_3()
            .border_t_1()
            .border_color(t.border)
            .child(
                row()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Typography"))
                    .child(div().flex_1())
                    .child(
                        action("reset-typography", "Reset", false, true, cx, |s, w, cx| {
                            if let Some(form) = &s.preferences_form {
                                form.reset_typography(w, cx);
                            }
                            cx.notify();
                        })
                        .debug_selector(|| "reset-typography".into()),
                    ),
            )
            .child(families)
            .child(sizes)
            .when(!fixed_pitch(&mono, cx), |d| {
                d.child(
                    label("Choose a fixed-width font for SQL and grid values.", cx)
                        .text_color(t.warning),
                )
            })
            .child(
                column()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .border_1()
                    .border_color(t.border)
                    .bg(preview.background)
                    .text_color(preview.foreground)
                    .child(
                        row()
                            .font_family(ui_font)
                            .px_3()
                            .py_2()
                            .bg(preview.surface)
                            .rounded_t(px(8.))
                            .text_size(px(ui_size))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child("Preview"))
                            .child(
                                div()
                                    .text_color(preview.secondary)
                                    .child("Invoices  /  Results"),
                            ),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_2()
                            .font_family(mono.clone())
                            .text_size(px(sql_size))
                            .truncate()
                            .text_color(preview.accent)
                            .child("SELECT id, status, total FROM invoices;"),
                    )
                    .child(
                        row()
                            .border_t_1()
                            .border_color(preview.border)
                            .h(px(height))
                            .px_3()
                            .font_family(mono)
                            .text_size(px(grid_size))
                            .gap_4()
                            .child("1024")
                            .child(div().text_color(preview.success).child("Paid"))
                            .child("109.95"),
                    ),
            )
    }

    fn ai_settings(&self, cx: &App) -> anyhow::Result<rowboat_services::ai::AiPreferences> {
        let mut settings = self.ai.clone();
        settings.executable = self.fields["ai_executable"]
            .read(cx)
            .value()
            .trim()
            .to_string();
        settings.model = self.fields["ai_model"].read(cx).value().trim().to_string();
        settings.timeout_secs = self.fields["ai_timeout"].read(cx).value().trim().parse()?;
        settings.validate()?;
        Ok(settings)
    }
    fn invalidate_probe(&mut self) {
        if let Some((_, control)) = self.probe.take() {
            control.cancel();
        }
        self.probe_result = None;
    }
}
impl Drop for PreferencesForm {
    fn drop(&mut self) {
        self.invalidate_probe();
    }
}
pub struct AgentChecked {
    request: uuid::Uuid,
    result: Result<String, String>,
}
fn action_for(id: &str) -> Option<Box<dyn Action>> {
    Some(match id {
        "run_query" => Box::new(RunQuery),
        "new_query" => Box::new(NewQuery),
        "format_query" => Box::new(FormatQuery),
        "toggle_comment" => Box::new(ToggleSqlComment),
        "go_to_definition" => Box::new(GoToDefinition),
        "quick_open" => Box::new(QuickOpen),
        "new_connection" => Box::new(NewConnection),
        "copy_cell" => Box::new(CopyCell),
        "complete_sql" => Box::new(CompleteSql),
        "close_query" => Box::new(CloseQuery),
        "reopen_tab" => Box::new(ReopenTab),
        "command_palette" => Box::new(CommandPalette),
        "preferences" => Box::new(ShowPreferences),
        _ => return None,
    })
}
fn shortcut_bindings(
    previous: &BTreeMap<String, String>,
    next: &BTreeMap<String, String>,
) -> anyhow::Result<Vec<KeyBinding>> {
    let mut bindings = vec![];
    for context in ["Rowboat", "Rowboat > Input", "RowboatSqlEditor > Input"] {
        let predicate = Some(std::rc::Rc::new(KeyBindingContextPredicate::parse(
            context,
        )?));
        for (id, chord) in previous {
            let action =
                action_for(id).ok_or_else(|| anyhow::anyhow!("Unknown shortcut action: {id}"))?;
            bindings.push(KeyBinding::load(
                chord,
                Box::new(Unbind(action.name().into())),
                predicate.clone(),
                false,
                None,
                &DummyKeyboardMapper,
            )?);
        }
        for (id, chord) in next {
            let action =
                action_for(id).ok_or_else(|| anyhow::anyhow!("Unknown shortcut action: {id}"))?;
            bindings.push(KeyBinding::load(
                chord,
                action,
                predicate.clone(),
                false,
                None,
                &DummyKeyboardMapper,
            )?);
        }
    }
    Ok(bindings)
}
pub fn bind_shortcuts(
    previous: &BTreeMap<String, String>,
    preferences: &AppPreferences,
    cx: &mut App,
) -> anyhow::Result<BTreeMap<String, String>> {
    preferences.validate()?;
    let next = preferences.effective_shortcuts()?;
    if previous != &next {
        cx.bind_keys(shortcut_bindings(previous, &next)?);
        // GPUI resolves bindings at equal input depth by installation order.
        // Keep assistant Send ahead of broad user-configured SQL shortcuts.
        crate::keyboard_ui::bind_assistant(cx);
    }
    Ok(next)
}
impl Workbench {
    pub(crate) fn show_ai_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .explain
            .as_ref()
            .is_some_and(|state| state.open && state.pending)
        {
            return;
        }
        self.dismiss_explain();
        self.show_preferences(window, cx);
        if let Some(form) = &mut self.preferences_form {
            form.section = PreferenceSection::Ai;
        }
        cx.notify();
    }
    pub fn shortcut_label(&self, id: &str) -> String {
        self.state
            .preferences
            .effective_shortcuts()
            .ok()
            .and_then(|map| map.get(id).cloned())
            .unwrap_or_default()
    }
    pub(crate) fn preview_theme(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_preferences(window, cx);
        if let Some(form) = &self.preferences_form {
            form.theme
                .update(cx, |picker, cx| picker.set_selected(Some(index), cx));
        }
    }

    pub fn show_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_extension_dialog() {
            return;
        }
        if self.close_requested
            || self.form.is_some()
            || self.has_row_draft()
            || self.transfer.is_some()
            || self.management.is_some()
            || self.grid.inspector.is_some()
            || self.url_input.is_some()
            || self.advanced.designer.is_some()
        {
            return;
        }
        self.quick_open = false;
        self.error = None;
        let original = self.shared.borrow().state.preferences.clone();
        let fields = [
            (
                "interface_font_size",
                original.interface_font_size.to_string(),
            ),
            ("editor_font_size", original.editor_font_size.to_string()),
            ("grid_font_size", original.grid_font_size.to_string()),
            ("grid_row_height", original.grid_row_height.to_string()),
            ("page_size", original.page_size.to_string()),
            ("query_row_limit", original.query_row_limit.to_string()),
            (
                "query_result_limit_mib",
                original.query_result_limit_mib.to_string(),
            ),
            ("ai_executable", original.ai.executable.clone()),
            ("ai_model", original.ai.model.clone()),
            ("ai_timeout", original.ai.timeout_secs.to_string()),
        ]
        .into_iter()
        .map(|(name, value)| {
            (
                name,
                forms::input(
                    value,
                    match name {
                        "ai_executable" => "Detect automatically",
                        "ai_model" => "Agent default",
                        _ => "Value",
                    },
                    window,
                    cx,
                ),
            )
        })
        .collect::<BTreeMap<_, _>>();
        let shortcuts = rowboat_services::default_shortcuts()
            .into_iter()
            .map(|(id, default)| {
                let value = original.shortcuts.get(&id).cloned().unwrap_or_default();
                (id, forms::input(value, default, window, cx))
            })
            .collect::<BTreeMap<_, _>>();
        let mut subscriptions: Vec<_> = fields
            .values()
            .chain(shortcuts.values())
            .map(|input| {
                cx.subscribe(input, |s, _, _: &InputEvent, cx| {
                    if let Some(form) = &mut s.preferences_form {
                        form.invalidate_probe();
                    }
                    cx.notify();
                })
            })
            .collect();
        let shortcut_filter = forms::input("", "Filter by command or shortcut", window, cx);
        subscriptions.push(
            cx.subscribe(&shortcut_filter, |s, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change)
                    && let Some(form) = &s.preferences_form
                {
                    form.scroll.set_offset(Default::default());
                    cx.notify();
                }
            }),
        );
        let mut items = theme_choices();
        let selected = items
            .iter()
            .position(|item| item.value.as_ref() == original.theme)
            .unwrap_or_else(|| {
                items.push(ui::ChoiceItem::new(
                    original.theme.clone(),
                    format!("Unavailable: {} (using System)", original.theme),
                ));
                items.len() - 1
            });
        let theme = cx.new(|cx| {
            ui::ChoiceState::new(items, window, cx)
                .label("Application theme")
                .default_selected(selected)
        });
        let installed = cx.text_system().all_font_names();
        let interface = font_picker(&installed, &original.interface_font, false, window, cx);
        let mono = font_picker(&installed, &original.mono_font, true, window, cx);
        for picker in [&theme, &interface, &mono] {
            subscriptions.push(cx.observe(picker, |_, _, cx| cx.notify()));
        }
        self.preferences_form = Some(PreferencesForm {
            ai: original.ai.clone(),
            scroll: ScrollHandle::new(),
            original,
            theme,
            interface,
            mono,
            installed,
            fields,
            shortcuts,
            shortcut_filter,
            _subscriptions: subscriptions,
            section: PreferenceSection::Appearance,
            probe: None,
            probe_result: None,
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }
    pub fn dismiss_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.preferences_form.take().is_none() {
            return false;
        }
        // A focused input disappears with the form. Restore the Rowboat shortcut context.
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }
    pub(crate) fn preferences_picker_open(&self, cx: &App) -> bool {
        self.preferences_form.as_ref().is_some_and(|f| {
            [&f.theme, &f.interface, &f.mono]
                .iter()
                .any(|picker| picker.read(cx).is_open())
        })
    }
    fn save_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let outcome = (|| {
            let form = self
                .preferences_form
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("No preferences draft"))?;
            let shared = self.shared.borrow();
            anyhow::ensure!(
                shared.writable,
                "App data is not writable; preferences were not saved"
            );
            anyhow::ensure!(
                serde_json::to_value(&form.original)?
                    == serde_json::to_value(&shared.state.preferences)?,
                "Preferences changed in another workspace. Reopen this dialog before editing."
            );
            let value = |name| form.fields[name].read(cx).value().trim().to_string();
            let mut next = form.original.clone();
            next.theme = form
                .theme
                .read(cx)
                .selected()
                .ok_or_else(|| anyhow::anyhow!("Choose an application theme"))?
                .value
                .to_string();
            next.interface_font = selected_font(&form.interface, cx).to_owned();
            next.mono_font = selected_font(&form.mono, cx).to_owned();
            anyhow::ensure!(
                fixed_pitch(
                    &themes::family(&next.mono_font, MONOSPACE, &form.installed),
                    cx
                ),
                "Choose a fixed-width font for SQL and grid values"
            );
            next.interface_font_size = value("interface_font_size").parse()?;
            next.editor_font_size = value("editor_font_size").parse()?;
            next.grid_font_size = value("grid_font_size").parse()?;
            next.grid_row_height = value("grid_row_height").parse()?;
            next.page_size = value("page_size").parse()?;
            next.query_row_limit = value("query_row_limit").parse()?;
            next.query_result_limit_mib = value("query_result_limit_mib").parse()?;
            next.ai = form.ai_settings(cx)?;
            next.shortcuts.clear();
            for (id, input) in &form.shortcuts {
                let chord = input.read(cx).value();
                if !chord.trim().is_empty() {
                    next.shortcuts.insert(
                        id.clone(),
                        rowboat_services::canonical_key_chord(chord.trim())?,
                    );
                }
            }
            next.validate()?;
            let _ = shortcut_bindings(&BTreeMap::new(), &next.effective_shortcuts()?)?;
            Ok::<_, anyhow::Error>(next)
        })();
        match outcome {
            Ok(preferences) => {
                self.edit_state(|state| state.preferences = preferences);
                themes::sync(&self.state.preferences, cx);
                self.dismiss_preferences(window, cx);
                self.status="Preferences saved · theme and fonts apply live; limits apply to the next execution / page refresh".into();
            }
            Err(e) => self.fail(format!("Preferences: {e:#}")),
        }
        cx.notify();
    }
    fn check_ai_agent(&mut self, cx: &mut Context<Self>) {
        let Some(form) = &mut self.preferences_form else {
            return;
        };
        let settings = match form.ai_settings(cx) {
            Ok(settings) => settings,
            Err(error) => {
                form.probe_result = Some(format!("Invalid AI settings: {error}"));
                cx.notify();
                return;
            }
        };
        form.invalidate_probe();
        let request = uuid::Uuid::new_v4();
        let control = rowboat_services::ai::AgentControl::default();
        form.probe = Some((request, control.clone()));
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = rowboat_services::ai::check_agent(&settings, &control)
                .await
                .map_err(|e| format!("{e:#}"));
            let _ = tx.send(Event::AgentChecked(Box::new(AgentChecked {
                request,
                result,
            })));
        });
        cx.notify();
    }
    pub fn receive_agent_checked(&mut self, event: AgentChecked, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.preferences_form
            && form
                .probe
                .as_ref()
                .is_some_and(|(request, _)| *request == event.request)
        {
            form.probe = None;
            form.probe_result = Some(event.result.unwrap_or_else(|error| error));
            cx.notify();
        }
    }
    pub fn render_preferences(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let form = self.preferences_form.as_ref().unwrap();
        let theme = cx.omarchy().clone();
        use ui::IconName as I;
        let compact = self
            .dialogs
            .size(
                "preferences",
                size(self.viewport.width, self.viewport.height - px(40.)),
            )
            .map_or(self.viewport.width - px(32.), |s| s.width)
            < px(680.);
        let mut tabs = column()
            .w(if compact { px(52.) } else { px(177.) })
            .flex_shrink_0()
            .h_full()
            .p_2()
            .pt_3()
            .gap_1()
            .border_r_1()
            .border_color(theme.border);
        for (section, id, title, glyph) in [
            (
                PreferenceSection::Appearance,
                "preferences-tab-appearance",
                "Appearance",
                I::Palette,
            ),
            (
                PreferenceSection::Editor,
                "preferences-tab-editor",
                "Editor & results",
                I::Code,
            ),
            (
                PreferenceSection::Shortcuts,
                "preferences-tab-shortcuts",
                "Shortcuts",
                I::Keyboard,
            ),
            (
                PreferenceSection::Ai,
                "preferences-tab-ai",
                "AI assistant",
                I::Sparkles,
            ),
        ] {
            let active = form.section == section;
            let tab = action(id, "", false, true, cx, move |s, _, cx| {
                if let Some(form) = &mut s.preferences_form
                    && form.section != section
                {
                    form.section = section;
                    form.scroll.set_offset(Default::default());
                }
                cx.notify();
            })
            .debug_selector(move || id.into())
            .w_full()
            .accessibility_label(title)
            .justify_start()
            .h(px(34.))
            .px_2()
            .gap_2()
            .child(ui::icon(glyph).size(px(15.)))
            .when(!compact, |b| b.child(title))
            .when(active, |b| {
                b.bg(theme.hover_fill())
                    .text_color(theme.foreground)
                    .font_weight(FontWeight::SEMIBOLD)
            });
            tabs = tabs.child(tab.when(compact, |tab| ui::with_tooltip(tab, title)));
        }
        let mut body = column().p_5().gap_4().text_size(themes::interface_size(cx));
        if form.section == PreferenceSection::Appearance {
            let selected = selected_font(&form.theme, cx).to_owned();
            let preview = themes::preview(&selected, cx);
            let mut modes = row().gap_2();
            for (i, title, glyph) in [
                (0, "System", I::Monitor),
                (2, "Light", I::Sun),
                (1, "Dark", I::Moon),
            ] {
                let chosen = ["system", "dark", "light"][i] == selected;
                modes = modes.child(
                    action(("theme-mode", i), "", false, true, cx, move |s, _, cx| {
                        if let Some(form) = &s.preferences_form {
                            form.theme.update(cx, |p, cx| p.set_selected(Some(i), cx));
                        }
                    })
                    .accessibility_label(title)
                    .debug_selector(move || format!("theme-mode-{i}"))
                    .flex_1()
                    .min_w_0()
                    .h(px(34.))
                    .px_1()
                    .gap_2()
                    .border_color(theme.border)
                    .when(chosen, |b| {
                        b.text_color(theme.foreground)
                            .bg(theme.hover_fill())
                            .border_color(theme.foreground.opacity(0.32))
                    })
                    .child(ui::icon(glyph).size(px(15.)))
                    .child(title),
                );
            }
            body = body
                .child(
                    column()
                        .gap_2()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Color theme"))
                        .child(modes)
                        .child(
                            row()
                                .flex_wrap()
                                .gap_3()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(170.))
                                        .debug_selector(|| "preferences-theme".into())
                                        .child(ui::select(
                                            "preferences-theme-select",
                                            &form.theme,
                                            window,
                                            cx,
                                        )),
                                )
                                .child(
                                    row().gap_1().children(
                                        [
                                            preview.foreground,
                                            preview.accent,
                                            preview.success,
                                            preview.warning,
                                            preview.danger,
                                        ]
                                        .into_iter()
                                        .map(|color| div().size(px(14.)).rounded(px(4.)).bg(color)),
                                    ),
                                ),
                        )
                        .child(label(
                            if selected == form.original.theme {
                                themes::description(cx)
                            } else {
                                "Preview below · save to apply the new theme".into()
                            },
                            cx,
                        )),
                )
                .child(form.typography(&preview, window, cx));
        }
        if form.section == PreferenceSection::Editor {
            body = body.child(
                column()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Result limits"),
                    )
                    .child(label(
                        "Changes take effect on the next run or table refresh.",
                        cx,
                    )),
            );
            for (id, title, hint) in [
                ("page_size", "Table page size", "1–10,000 rows"),
                ("query_row_limit", "Query rows per result", "1–100,000 rows"),
                (
                    "query_result_limit_mib",
                    "Retained result budget",
                    "16–512 MiB per connection workspace",
                ),
            ] {
                body = body.child(
                    row()
                        .flex_wrap()
                        .gap_3()
                        .child(
                            column()
                                .flex_1()
                                .min_w(px(220.))
                                .gap_1()
                                .child(title)
                                .child(label(hint, cx)),
                        )
                        .child(
                            div()
                                .w(px(132.))
                                .max_w_full()
                                .debug_selector(move || id.into())
                                .child(
                                    ui::input(SharedString::from(id), &form.fields[id], window, cx)
                                        .aria_label(title)
                                        .aria_description(hint),
                                ),
                        ),
                );
            }
            let hint = "Tabs, table results, pins and comparisons share this budget. Streams use half the remaining space. Total memory use can be higher.";
            body = body.child(label(hint, cx));
        }
        if form.section == PreferenceSection::Shortcuts {
            let query = form.shortcut_filter.read(cx).value().trim().to_lowercase();
            let hint = "Clear a shortcut to restore its default. Text editing and clipboard shortcuts are reserved.";
            body = body
                .gap_2()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Keyboard shortcuts"),
                )
                .child(label(hint, cx))
                .child(
                    ui::input("shortcut-filter", &form.shortcut_filter, window, cx)
                        .prefix(ui::icon(I::Search).size(px(14.)))
                        .debug_selector(|| "shortcut-filter".into()),
                );
            let mut found = false;
            for (id, default) in rowboat_services::default_shortcuts() {
                let title = match id.as_str() {
                    "run_query" => "Run query",
                    "new_query" => "New query tab",
                    "format_query" => "Format SQL",
                    "toggle_comment" => "Toggle SQL line comments",
                    "go_to_definition" => "Go to table definition",
                    "quick_open" => "Quick open",
                    "new_connection" => "New connection",
                    "copy_cell" => "Copy selected cell",
                    "complete_sql" => "Show SQL completions",
                    "close_query" => "Close active tab",
                    "reopen_tab" => "Reopen closed tab",
                    "command_palette" => "Open command palette",
                    "preferences" => "Open preferences",
                    _ => "Shortcut",
                };
                let chord = form.shortcuts[&id].read(cx).value();
                if !query.is_empty()
                    && !title.to_lowercase().contains(&query)
                    && !default.to_lowercase().contains(&query)
                    && !chord.to_lowercase().contains(&query)
                {
                    continue;
                }
                found = true;
                body = body.child(
                    row()
                        .flex_wrap()
                        .gap_3()
                        .child(column().flex_1().min_w(px(220.)).gap_1().child(title))
                        .child(
                            div().w(px(184.)).max_w_full().child(
                                ui::input(
                                    SharedString::from(format!("shortcut-{id}")),
                                    &form.shortcuts[&id],
                                    window,
                                    cx,
                                )
                                .aria_label(format!("Shortcut · {title}"))
                                .debug_selector(move || format!("shortcut-{id}")),
                            ),
                        ),
                );
            }
            if !found {
                body = body.child(label("No matching shortcuts", cx).py_3());
            }
        }
        if form.section == PreferenceSection::Ai {
            body = body
                .child(div().font_weight(FontWeight::SEMIBOLD).child("AI assistant"))
                .child(label("Choose a signed-in agent installed on this computer. Review the context before sending it. Your agent may use a cloud provider and retain logs.", cx))
                .child(action("ai-enabled", if form.ai.enabled { "☑ Enable AI assistance" } else { "☐ Enable AI assistance" }, false, true, cx, |s, _, cx| {
                    if let Some(form) = &mut s.preferences_form { form.ai.enabled = !form.ai.enabled; }
                    cx.notify();
                }).self_start().debug_selector(|| "ai-enabled".into()));
            let mut providers = row().flex_wrap().gap_1();
            for provider in rowboat_services::ai::AgentProvider::ALL {
                let id = SharedString::from(format!("ai-provider-{}", provider.executable()));
                let selector = id.to_string();
                providers = providers.child(
                    action(
                        id,
                        provider.label(),
                        form.ai.provider == provider,
                        true,
                        cx,
                        move |s, w, cx| {
                            if let Some(form) = &mut s.preferences_form
                                && form.ai.provider != provider
                            {
                                form.ai.provider = provider;
                                // These overrides belong to the old provider,
                                // not to whichever adapter is selected next.
                                for id in ["ai_executable", "ai_model"] {
                                    form.fields[id]
                                        .update(cx, |input, cx| input.set_value("", w, cx));
                                }
                                form.invalidate_probe();
                            }
                            cx.notify();
                        },
                    )
                    .debug_selector(move || selector.clone()),
                );
            }
            body = body.child(column().gap_2().child(label("Agent", cx)).child(providers));
            for (id, title, hint) in [
                (
                    "ai_executable",
                    "Executable override",
                    "Leave blank to use PATH, or enter an absolute path without arguments.",
                ),
                (
                    "ai_model",
                    "Model override",
                    "Leave blank for the agent default. Codex starts with clean session defaults.",
                ),
                (
                    "ai_timeout",
                    "Request deadline (seconds)",
                    "15–600 seconds. Cancellation stops only this request's process group.",
                ),
            ] {
                body = body.child(
                    column()
                        .gap_1()
                        .child(title)
                        .child(label(hint, cx))
                        .child(ui::input(id, &form.fields[id], window, cx).aria_label(title)),
                );
            }
            body = body.child(
                column()
                    .border_t_1()
                    .border_color(theme.border)
                    .pt_3()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Default context"),
                    )
                    .child(
                        action(
                            "ai-default-schema",
                            if form.ai.include_schema {
                                "☑ Include selected table metadata by default"
                            } else {
                                "☐ Include selected table metadata by default"
                            },
                            false,
                            true,
                            cx,
                            |s, _, cx| {
                                if let Some(form) = &mut s.preferences_form {
                                    form.ai.include_schema = !form.ai.include_schema;
                                }
                                cx.notify();
                            },
                        )
                        .self_start(),
                    )
                    .child(
                        action(
                            "ai-default-metrics",
                            if form.ai.include_metrics {
                                "☑ Include existing metrics by default"
                            } else {
                                "☐ Include existing metrics by default"
                            },
                            false,
                            true,
                            cx,
                            |s, _, cx| {
                                if let Some(form) = &mut s.preferences_form {
                                    form.ai.include_metrics = !form.ai.include_metrics;
                                }
                                cx.notify();
                            },
                        )
                        .self_start(),
                    ),
            );
            if let Some(connection) = &self.owner {
                let connection = connection.clone();
                let blocked = form.ai.disabled_connections.contains(&connection);
                body = body.child(
                    action(
                        "ai-block-connection",
                        if blocked {
                            "☑ AI disabled for this connection"
                        } else {
                            "☐ Disable AI for this connection"
                        },
                        false,
                        true,
                        cx,
                        move |s, _, cx| {
                            if let Some(form) = &mut s.preferences_form
                                && !form.ai.disabled_connections.remove(&connection)
                            {
                                form.ai.disabled_connections.insert(connection.clone());
                            }
                            cx.notify();
                        },
                    )
                    .self_start()
                    .debug_selector(|| "ai-block-connection".into()),
                );
            }
            body = body.child(
                action(
                    "ai-check-agent",
                    if form.probe.is_some() {
                        "Checking installation…"
                    } else {
                        "Check installation · no model request"
                    },
                    false,
                    form.probe.is_none(),
                    cx,
                    |s, _, cx| s.check_ai_agent(cx),
                )
                .self_start()
                .debug_selector(|| "ai-check-agent".into()),
            );
            if let Some(connection) = self.owner.clone() {
                let trusted = form.ai.investigation_connections.contains(&connection);
                body = body.child(action("ai-trusted-connection", if trusted { "☑ Trusted investigation enabled for this connection" } else { "☐ Allow trusted agent investigation for this connection" }, false, true, cx, move |s, _, cx| {
                    if let Some(form) = &mut s.preferences_form
                        && !form.ai.investigation_connections.remove(&connection) {
                        form.ai.investigation_connections.insert(connection.clone());
                    }
                    cx.notify();
                }).self_start().debug_selector(|| "ai-trusted-connection".into()))
                    .child(div().text_color(theme.warning).child("Trusted mode enables shell/read tools under your account. The agent is instructed to use rowboatctl --read-only, but can ignore instructions and access files, network or databases. This is not an enforced sandbox. Enable only for a trusted agent/connection. Session-only database passwords are not forwarded."));
            }
            if let Some(result) = &form.probe_result {
                body = body.child(label(result.clone(), cx));
            }
            body = body.child(label("Open Workspace AI from the top-right sparkles button. Values are excluded unless you opt in; SQL, definitions and plans can still be sensitive. Advice-only mode disables tools. Performance review remains available from a query plan, with an optional handoff to the sidebar.", cx));
        }
        let mut footer = column()
            .gap_2()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(theme.border);
        if let Some(error) = &self.error {
            footer = footer.child(
                div()
                    .id("preference-error")
                    .max_h(px(64.))
                    .overflow_y_scroll()
                    .text_size(px(12.))
                    .text_color(theme.danger)
                    .child(error.clone()),
            );
        }
        footer = footer.child(
            row()
                .flex_wrap()
                .when(!compact, |r| {
                    r.child(label("Applies to all workspaces", cx))
                })
                .child(div().flex_1())
                .child(
                    action(
                        "close-preferences",
                        "Cancel",
                        false,
                        true,
                        cx,
                        |s, w, cx| {
                            s.dismiss_preferences(w, cx);
                        },
                    )
                    .debug_selector(|| "close-preferences".into()),
                )
                .child(
                    action(
                        "save-preferences",
                        "Save changes",
                        true,
                        self.loaded,
                        cx,
                        |s, w, cx| s.save_preferences(w, cx),
                    )
                    .debug_selector(|| "save-preferences".into())
                    .h(px(32.))
                    .px_3(),
                ),
        );
        self.modal(
            "preferences",
            "Preferences",
            column()
                .w(px(840.))
                .h(px(558.))
                .child(
                    row()
                        .flex_1()
                        .min_h_0()
                        .gap_0()
                        .items_stretch()
                        .child(tabs)
                        .child(ui::scroll_view(
                            "preferences-scroll",
                            &form.scroll,
                            body,
                            window,
                            cx,
                        )),
                )
                .child(footer.flex_shrink_0()),
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::shortcut_bindings;
    use crate::app::{CopyCell, Dismiss, RunQuery};
    use gpui_kit::{KeyBinding, Keymap};
    use std::collections::BTreeMap;
    #[test]
    fn changing_shortcuts_unbinds_only_prior_rowboat_actions_and_preserves_native_copy() {
        let old = rowboat_services::default_shortcuts();
        let mut keymap = Keymap::new(vec![KeyBinding::new("ctrl-c", Dismiss, Some("Input"))]);
        keymap.add_bindings(shortcut_bindings(&BTreeMap::new(), &old).unwrap());
        let mut next = old.clone();
        next.insert("run_query".into(), "alt-r".into());
        keymap.add_bindings(shortcut_bindings(&old, &next).unwrap());
        let bindings = keymap.bindings_for_action(&RunQuery).collect::<Vec<_>>();
        assert_eq!(bindings.len(), 3);
        assert!(bindings.iter().all(|b| b.keystrokes()[0].key() == "r"));
        assert_eq!(keymap.bindings_for_action(&Dismiss).count(), 1);
        assert_eq!(keymap.bindings_for_action(&CopyCell).count(), 3);
    }
}
