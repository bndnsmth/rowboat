//! Search and keyboard selection for draft preference values.
use super::*;
use gpui_kit::base::{ElementExt as _, Popup, actions, input as editing};

pub struct ChoiceState {
    items: Vec<ChoiceItem>,
    label: SharedString,
    selected: Option<usize>,
    cursor: Option<usize>,
    open: bool,
    focus: FocusHandle,
    query: Entity<InputState>,
    scroll: ScrollHandle,
    width: Pixels,
}

impl ChoiceState {
    pub fn new(items: Vec<ChoiceItem>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Search fonts…"));
        cx.subscribe(&query, |this, _, event: &editing::InputEvent, cx| {
            if matches!(event, editing::InputEvent::Change) {
                this.cursor = if this.query.read(cx).value().is_empty() {
                    this.selected
                } else {
                    this.matches(cx).first().copied()
                };
                this.scroll.set_offset(Default::default());
                cx.notify();
            }
        })
        .detach();
        Self {
            items,
            label: "Choose".into(),
            selected: None,
            cursor: None,
            open: false,
            focus: cx.focus_handle().tab_stop(true),
            query,
            scroll: ScrollHandle::new(),
            width: px(240.),
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }
    pub fn default_selected(mut self, index: usize) -> Self {
        self.selected = Some(index);
        self
    }
    pub fn selected(&self) -> Option<&ChoiceItem> {
        self.items.get(self.selected?)
    }
    pub fn set_selected(&mut self, selected: Option<usize>, cx: &mut Context<Self>) {
        self.selected = selected;
        cx.notify();
    }
    pub fn is_open(&self) -> bool {
        self.open
    }

    fn matches(&self, cx: &App) -> Vec<usize> {
        let q = self.query.read(cx).value().trim().to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                (q.is_empty() || item.label.to_lowercase().contains(&q)).then_some(i)
            })
            .collect()
    }

    fn toggle(&mut self, open: bool, search: bool, w: &mut Window, cx: &mut Context<Self>) {
        if open == self.open {
            return;
        }
        self.open = open;
        if open {
            self.cursor = self.selected;
            if let Some(i) = self.cursor {
                self.scroll.scroll_to_item(i);
            }
        }
        if open && search {
            self.query.update(cx, |q, cx| {
                q.set_value("", w, cx);
                q.focus(w, cx);
            });
        } else {
            self.focus.focus(w, cx);
        }
        cx.notify();
        w.refresh();
    }

    fn key(&mut self, key: &str, search: bool, w: &mut Window, cx: &mut Context<Self>) {
        match key {
            "escape" => self.toggle(false, search, w, cx),
            "tab" | "shift-tab" => {
                self.toggle(false, search, w, cx);
                if key == "tab" {
                    w.focus_next(cx);
                } else {
                    w.focus_prev(cx);
                }
            }
            _ if !self.open => self.toggle(true, search, w, cx),
            "enter" | "space" => {
                if self.cursor.is_some() {
                    self.selected = self.cursor;
                    self.toggle(false, search, w, cx);
                }
            }
            _ => {
                let indices = self.matches(cx);
                self.cursor = navigate(&indices, self.cursor, key);
                if let Some(row) = indices.iter().position(|&i| Some(i) == self.cursor) {
                    self.scroll.scroll_to_item(row);
                }
                cx.notify();
            }
        }
    }
}

pub fn select(
    id: &'static str,
    picker: &Entity<ChoiceState>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    picker_view(id, picker, false, window, cx)
}
pub fn combobox(
    id: &'static str,
    picker: &Entity<ChoiceState>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    picker_view(id, picker, true, window, cx)
}

fn picker_view(
    id: &'static str,
    picker: &Entity<ChoiceState>,
    search: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let state = picker.read(cx);
    let focus = state.focus.clone();
    let open = state.open;
    let label = state.label.clone();
    let t = cx.omarchy().clone();
    let target = picker.clone();
    let measure = picker.clone();
    let trigger = field(
        button("picker-button", "", ButtonVariant::Secondary, cx),
        cx,
    )
    .focusable(false)
    .accessibility_label(label.clone())
    .w_full()
    .h(px(34.))
    .when(open || focus.is_focused(window), |b| {
        b.border_color(t.accent)
    })
    .child(
        div().min_w_0().flex_1().truncate().child(
            state
                .selected()
                .map(|item| item.label.clone())
                .unwrap_or_default(),
        ),
    )
    .child(
        icon(IconName::ChevronDown)
            .size(px(14.))
            .text_color(t.secondary),
    )
    .on_click(move |_, w, cx| target.update(cx, |s, cx| s.toggle(!open, search, w, cx)));
    let anchor = div().w_full().child(trigger).on_prepaint(move |b, _, cx| {
        measure.update(cx, |s, _| s.width = b.size.width);
    });
    let mut popup_anchor = Popup::new((ElementId::from(id), "options"), anchor).w_full();
    if open {
        let query = state.query.clone();
        let close = picker.clone();
        let mut panel = popup(cx)
            .id("options")
            .debug_selector(|| "omarchy-choice-popup".into())
            .mt_1()
            .w(state.width.min(window.viewport_size().width - px(24.)))
            .gap_1()
            .occlude()
            .on_mouse_down_out(move |_, w, cx| {
                close.update(cx, |s, cx| s.toggle(false, search, w, cx))
            });
        let mut rows = div()
            .id("choices")
            .role(Role::ListBox)
            .flex()
            .flex_col()
            .min_h_0()
            .max_h(px(233.).min(window.viewport_size().height - px(90.)))
            .track_scroll(&state.scroll)
            .overflow_y_scroll();
        let visible = state.matches(cx);
        if visible.is_empty() {
            rows = rows.child(
                div()
                    .p_2()
                    .text_color(t.secondary)
                    .child("No matching fonts"),
            );
        }
        for i in visible {
            let click = picker.clone();
            let hover = picker.clone();
            let selected = state.selected == Some(i);
            let current = state.cursor == Some(i);
            rows = rows.child(
                option_row(
                    ("choice", i),
                    state.items[i].label.clone(),
                    current,
                    selected,
                    cx,
                )
                .role(Role::ListBoxOption)
                .aria_selected(selected)
                .when(current, |b| b.aria_active_descendant())
                .debug_selector(move || format!("omarchy-choice-option-{i}"))
                .on_hover(move |over, _, cx| {
                    if *over && hover.read(cx).cursor != Some(i) {
                        hover.update(cx, |s, cx| {
                            s.cursor = Some(i);
                            cx.notify();
                        });
                    }
                })
                .on_click(move |_, w, cx| {
                    click.update(cx, |s, cx| {
                        s.selected = Some(i);
                        s.toggle(false, search, w, cx);
                    })
                }),
            );
        }
        let scroll = state.scroll.clone();
        if search {
            panel = panel.child(input("font-search", &query, window, cx).h(px(32.)).py_0());
        }
        popup_anchor =
            popup_anchor.content(panel.child(div().relative().child(rows).child(thumb(
                "choice-scroll",
                &scroll,
                window,
                cx,
            ))));
    }
    let mut root = div()
        .id(id)
        .w_full()
        .role(Role::ComboBox)
        .aria_label(label)
        .aria_expanded(open)
        .track_focus(&focus);
    macro_rules! bind {
        ($action:ty, $key:expr) => {{
            let p = picker.clone();
            root = root.capture_action(move |_: &$action, w, cx| {
                if $key == "escape" && !p.read(cx).open {
                    return;
                }
                cx.stop_propagation();
                p.update(cx, |s, cx| s.key($key, search, w, cx));
            });
        }};
    }
    bind!(actions::Confirm, "enter");
    bind!(actions::Cancel, "escape");
    bind!(actions::SelectUp, "up");
    bind!(actions::SelectDown, "down");
    bind!(editing::Enter, "enter");
    bind!(editing::Escape, "escape");
    bind!(editing::MoveUp, "up");
    bind!(editing::MoveDown, "down");
    bind!(editing::IndentInline, "tab");
    bind!(editing::OutdentInline, "shift-tab");
    let p = picker.clone();
    root.capture_key_down(move |event, w, cx| {
        let m = event.keystroke.modifiers;
        let key = match event.keystroke.key.as_str() {
            "tab" if m.shift => "shift-tab",
            "j" | "n" if m.control && open => "down",
            "k" | "p" if m.control && open => "up",
            _ if m.modified() => return,
            "escape" if open => "escape",
            k @ ("home" | "end" | "k" | "j" | "space") if !search || !open => k,
            k @ ("up" | "down" | "enter" | "tab") => k,
            _ => return,
        };
        cx.stop_propagation();
        p.update(cx, |s, cx| s.key(key, search, w, cx));
    })
    .child(popup_anchor)
    .into_any_element()
}
