//! Rowboat's native controls. Palettes supply color, not geometry.
use crate::theme_controller::interface_size;
use gpui_kit::{
    base::{
        Checkbox, CheckboxIndicator, CheckboxState, InputBase, Popover, Selectable,
        actions::Confirm,
        input::{InputState, TextareaState},
    },
    prelude::*,
    *,
};
use std::rc::Rc;

pub use gpui_omarchy::{
    ActiveTheme, Button, ButtonVariant, ChoiceItem, Icon, IconName, MenuItem, icon, resizable,
    resizable_panel, scrollbar,
};

#[path = "ui/choice.rs"]
mod choice;
pub use choice::{ChoiceState, combobox, select};

const CONTROL_RADIUS: f32 = 6.;
pub const POPUP_RADIUS: f32 = 9.;

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    cx: &App,
) -> Button {
    let t = cx.omarchy();
    gpui_omarchy::button(id, label, variant, cx)
        .rounded(px(CONTROL_RADIUS))
        .hover(|s| s.bg(t.hover_fill()))
        .focus_visible(|s| s.border_2().border_color(t.accent).bg(t.hover_fill()))
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    label: impl Into<SharedString>,
    variant: ButtonVariant,
    cx: &App,
) -> Button {
    let t = cx.omarchy();
    gpui_omarchy::icon_button(id, name, label, variant, cx)
        .rounded(px(CONTROL_RADIUS))
        .focus_visible(|s| s.border_2().border_color(t.accent))
}

fn field<T: Styled>(field: T, cx: &App) -> T {
    let t = cx.omarchy();
    field
        .rounded(px(CONTROL_RADIUS))
        .bg(t.background)
        .border_color(t.foreground.opacity(0.16))
        .text_size(interface_size(cx))
}

// The actual editor tracks focus on an inner element without an accessible
// role. Give the named frame the same focus but no second keyboard stop.
// GPUI's track_focus clones from the shared focus map, so restore the original
// setting immediately after it takes the frame's copy.
pub(crate) fn track_editor_focus<T: InteractiveElement>(frame: T, focus: FocusHandle) -> T {
    let tab_stop = focus.tab_stop;
    let focus = focus.tab_stop(false);
    let frame = frame.track_focus(&focus);
    focus.tab_stop(tab_stop);
    frame
}

pub fn input(
    id: impl Into<ElementId>,
    state: &Entity<InputState>,
    window: &Window,
    cx: &mut App,
) -> gpui_omarchy::Input {
    // The native input doesn't expose its placeholder to AccessKit. Keep the
    // prompt available when populated; forms can override it with their title.
    let prompt = state.read(cx).presentation().placeholder().clone();
    let frame = field(gpui_omarchy::input(id, state, window, cx), cx)
        .when(!prompt.is_empty(), |input| input.aria_label(prompt));
    track_editor_focus(frame, state.read(cx).focus_handle(cx))
}
pub fn textarea(
    id: impl Into<ElementId>,
    state: &Entity<TextareaState>,
    window: &Window,
    cx: &mut App,
) -> InputBase {
    let frame =
        field(gpui_omarchy::textarea(id, state, window, cx), cx).role(Role::MultilineTextInput);
    track_editor_focus(frame, state.read(cx).focus_handle(cx))
}

pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    state: CheckboxState,
    cx: &App,
) -> Checkbox {
    let t = cx.omarchy();
    let label = label.into();
    Checkbox::new(id)
        .state(state)
        .accessibility_label(label.clone())
        .flex()
        .items_center()
        .self_start()
        .min_h(px(28.))
        .px_1()
        .gap_2()
        .text_size(interface_size(cx))
        .text_color(t.foreground)
        .rounded(px(CONTROL_RADIUS))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(|s| s.border_2().border_color(t.accent))
        .hover(|s| s.bg(t.hover_fill()))
        .styles(|s| s.disabled(|s| s.opacity(0.45)))
        .child(
            CheckboxIndicator::new()
                .state(state)
                .size(px(15.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .border_1()
                .bg(t.background)
                .border_color(t.control_border())
                .when(state != CheckboxState::Unchecked, |mark| {
                    mark.bg(t.foreground).border_color(t.foreground).child(
                        icon(if state == CheckboxState::Checked {
                            IconName::Check
                        } else {
                            IconName::Minus
                        })
                        .size(px(13.))
                        .text_color(t.background),
                    )
                }),
        )
        .child(label)
}

pub fn popup(cx: &App) -> Div {
    let t = cx.omarchy();
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .p(px(5.))
        .border_1()
        .border_color(t.border)
        .bg(t.background)
        .text_color(t.foreground)
        .font_family(t.font.clone())
        .text_size(interface_size(cx))
        .rounded(px(POPUP_RADIUS))
        .shadow_lg()
}

fn option_row(
    id: impl Into<ElementId>,
    label: SharedString,
    current: bool,
    checked: bool,
    cx: &App,
) -> Button {
    let t = cx.omarchy();
    button(id, "", ButtonVariant::Secondary, cx)
        .accessibility_label(label.clone())
        .focusable(false)
        .w_full()
        .flex_shrink_0()
        .min_h(px(29.))
        .py_1()
        .px_2()
        .justify_start()
        .text_size(interface_size(cx))
        .rounded(px(5.))
        .border_l_2()
        .border_color(if current {
            t.accent
        } else {
            transparent_black()
        })
        .when(current, |b| b.font_weight(FontWeight::SEMIBOLD))
        .bg(if current {
            t.hover_fill()
        } else {
            transparent_black()
        })
        .child(div().flex_1().min_w_0().whitespace_normal().child(label))
        .when(checked, |b| {
            b.child(icon(IconName::Check).size(px(14.)).text_color(t.accent))
        })
}

// Indices refer to the source collection, even with disabled or filtered rows.
fn navigate(rows: &[usize], current: Option<usize>, key: &str) -> Option<usize> {
    let n = rows.len();
    if n == 0 {
        return None;
    }
    let pos = rows.iter().position(|&i| Some(i) == current);
    Some(
        rows[match key {
            "home" => 0,
            "end" => n - 1,
            "up" | "k" => pos.map_or(n - 1, |p| (p + n - 1) % n),
            _ => pos.map_or(0, |p| (p + 1) % n),
        }],
    )
}

/// A compact, labelled trigger for known choices rather than a cycling button.
pub fn menu_button(
    id: impl Into<ElementId>,
    title: impl std::fmt::Display,
    value: impl Into<SharedString>,
    cx: &App,
) -> Button {
    let value = value.into();
    button(id, "", ButtonVariant::Secondary, cx)
        .accessibility_label(format!("{title}: {value}"))
        .text_size(interface_size(cx))
        .min_h(px(30.))
        .px_2()
        .gap_2()
        .child(div().min_w_0().truncate().child(value))
        .child(icon(IconName::ChevronDown).size(px(13.)).flex_shrink_0())
}

pub fn menu_open(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|c| c.contains("RowboatMenu"))
}

/// Rowboat uses flat action menus. Popover owns dismissal and focus restoration.
pub fn menu(
    id: impl Into<ElementId>,
    trigger: impl Selectable + IntoElement + 'static,
    items: Vec<MenuItem>,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Popover {
    menu_with(id, trigger, move || items, on_select)
}

/// Avoid building every column list in every row of a mapping or a filter.
pub fn menu_with(
    id: impl Into<ElementId>,
    trigger: impl Selectable + IntoElement + 'static,
    items: impl FnOnce() -> Vec<MenuItem> + 'static,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Popover {
    let id = id.into();
    Popover::new(id.clone())
        .trigger(trigger)
        .content(move |popover, window, cx| {
            let items = items();
            let enabled: Vec<_> = items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| (!item.disabled).then_some(i))
                .collect();

            let scroll = window
                .use_keyed_state((id.clone(), "scroll"), cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone();
            let cursor = window.use_keyed_state((id.clone(), "cursor"), cx, |_, _| {
                // A mixed command menu can also contain checks (e.g. active
                // workspace). Only a single-choice list starts on its value.
                let selected = if items.iter().all(|item| item.checked.is_some()) {
                    enabled
                        .iter()
                        .copied()
                        .find(|&i| items[i].checked == Some(true))
                } else {
                    None
                };
                if let Some(index) = selected {
                    scroll.scroll_to_item(index);
                }
                selected.or_else(|| enabled.first().copied())
            });
            let focus = window
                .use_keyed_state((id, "focus"), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone();
            if popover.focus_handle(cx).is_focused(window) {
                focus.focus(window, cx);
            }
            let close = cx.entity();
            let select = Rc::new(move |index, window: &mut Window, cx: &mut App| {
                close.update(cx, |s, cx| s.dismiss(window, cx));
                on_select(index, window, cx);
                window.refresh();
            });
            let current = cursor.read(cx).filter(|i| enabled.contains(i));
            let confirmable = enabled.clone();
            let confirm = select.clone();
            let keys = cursor.clone();
            let reveal = scroll.clone();
            let t = cx.omarchy().clone();
            let width = items
                .iter()
                .map(|item| item.label.chars().count())
                .max()
                .unwrap_or(0);
            let width =
                px((width as f32 * f32::from(interface_size(cx)) * 0.55 + 44.).clamp(210., 440.))
                    .min(window.viewport_size().width - px(24.));
            let mut rows = div()
                .id("menu-rows")
                .flex()
                .flex_col()
                .min_h_0()
                .max_h(window.viewport_size().height - px(40.))
                .overflow_y_scroll()
                .track_scroll(&scroll);
            for (i, item) in items.into_iter().enumerate() {
                let hover = cursor.clone();
                let click = select.clone();
                let row = option_row(
                    ("menu-item", i),
                    item.label,
                    current == Some(i),
                    item.checked == Some(true),
                    cx,
                )
                .role(Role::MenuItem)
                .when(current == Some(i), |b| b.aria_active_descendant())
                .when_some(item.checked, |b, checked| {
                    b.role(Role::MenuItemRadio).aria_toggled(if checked {
                        accesskit::Toggled::True
                    } else {
                        accesskit::Toggled::False
                    })
                })
                .disabled(item.disabled)
                .on_hover(move |over, window, cx| {
                    if *over && !item.disabled && *hover.read(cx) != Some(i) {
                        hover.update(cx, |v, _| *v = Some(i));
                        window.refresh();
                    }
                })
                .on_click(move |_, w, cx| click(i, w, cx));
                rows = rows.child(
                    div()
                        .flex_shrink_0()
                        .when(item.separator_before && i > 0, |d| {
                            d.mt_1().pt_1().border_t_1().border_color(t.border)
                        })
                        .child(row),
                );
            }
            popup(cx)
                .id("action-menu")
                .debug_selector(|| "omarchy-menu-content".into())
                .w(width)
                .role(Role::Menu)
                .key_context("RowboatMenu")
                .track_focus(&focus)
                .on_action(move |_: &Confirm, w, cx| {
                    cx.stop_propagation();
                    if let Some(i) = cursor.read(cx).filter(|i| confirmable.contains(i)) {
                        confirm(i, w, cx);
                    }
                })
                .on_key_down(move |event: &KeyDownEvent, w, cx| {
                    let key = event.keystroke.key.as_str();
                    if event.keystroke.modifiers.modified()
                        || !matches!(key, "up" | "down" | "j" | "k" | "home" | "end")
                    {
                        return;
                    }
                    cx.stop_propagation();
                    let next = navigate(&enabled, *keys.read(cx), key);
                    keys.update(cx, |v, _| *v = next);
                    if let Some(i) = next {
                        reveal.scroll_to_item(i);
                    }
                    w.refresh();
                })
                .child(div().relative().child(rows).child(thumb(
                    "action-scroll",
                    &scroll,
                    window,
                    cx,
                )))
        })
}
/// Reserve a real viewport so tall forms don't move the title or actions.
pub fn scroll_view(
    id: &'static str,
    handle: &ScrollHandle,
    body: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .min_w_0()
        .flex_1()
        .overflow_hidden()
        .child(
            div()
                .id(id)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(handle)
                .child(body),
        )
        .child(thumb((id, 1usize), handle, window, cx))
}

/// Keep the natural height for short dialogs; only a constrained body scrolls.
pub fn scroll_panel(
    id: &'static str,
    body: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let handle = window
        .use_keyed_state((id, 0usize), cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone();
    scroll_view(id, &handle, body, window, cx).flex_auto()
}

/// Keep the next step visible while scrolling long forms and SQL previews.
pub fn form_panel(
    id: &'static str,
    body: impl IntoElement,
    actions: Div,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .min_h_0()
        .child(scroll_panel(id, body, window, cx))
        .child(
            actions
                .flex_wrap()
                .flex_shrink_0()
                .px_5()
                .py_3()
                .border_t_1()
                .border_color(cx.omarchy().border),
        )
}

pub fn thumb(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    window: &Window,
    cx: &App,
) -> base::Scrollbar {
    scrollbar(id, base::ScrollbarAxis::Vertical, handle, window, cx).styles(|s| {
        s.track(|t| t.width(px(10.)).bg(transparent_black()))
            .thumb(|t| t.width(px(4.)).inset(px(3.)).radius(px(2.)))
    })
}

struct Tip(SharedString);
impl Render for Tip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tip = gpui_omarchy::tooltip(self.0.clone(), cx)
            .rounded(px(CONTROL_RADIUS))
            .border_color(cx.omarchy().border)
            .shadow_md();
        div()
            .debug_selector(|| "rowboat-tooltip-surface".into())
            .when(menu_open(window), |d| d.hidden())
            .child(tip)
    }
}

pub fn with_tooltip<T: StatefulInteractiveElement>(control: T, text: impl Into<SharedString>) -> T {
    let text = text.into();
    control
        .tooltip_show_delay(std::time::Duration::from_millis(500))
        .tooltip(move |_, cx| cx.new(|_| Tip(text.clone())).into())
}
