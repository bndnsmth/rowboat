use super::*;
impl Workbench {
    pub fn render_palette(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.omarchy().clone();
        let mode = self.palette.mode;
        let nested = self.palette.parent.is_some();
        let entries = self.palette_items(cx);
        let shortcuts = self
            .shared
            .borrow()
            .state
            .preferences
            .effective_shortcuts()
            .unwrap_or_default();
        let hint = |id: &str| {
            shortcuts
                .get(id)
                .map_or_else(String::new, |chord| key_hint(chord))
        };
        let recent = &self.shared.borrow().palette.recent;
        let blank = self.quick_filter.read(cx).value().trim().is_empty();
        let mut items = column().gap(px(2.)).px_2();
        for (index, item) in entries.iter().enumerate() {
            let target = item.target.clone();
            let selected = self.palette.selected.as_ref() == Some(&item.target) && item.enabled;
            let mut shortcut = String::new();
            let mut more = false;
            let mut used = false;
            if let Target::Command(c) = target {
                more = c.picker().is_some();
                used = blank && recent.contains(&c);
                shortcut = match c {
                    Command::FocusGrid => "F6".into(),
                    Command::ExpandTrigger => "Ctrl Shift Space".into(),
                    Command::Menu(crate::chrome_ui::Command::SelectRow) => "Shift Space".into(),
                    _ => c.shortcut().map_or_else(String::new, hint),
                };
            }
            let mut entry = action(
                ("palette-item", index),
                "",
                false,
                item.enabled,
                cx,
                move |s, w, cx| s.dispatch_palette(target.clone(), w.modifiers().alt, w, cx),
            )
            .accessibility_label(if item.detail.is_empty() {
                item.title.clone()
            } else {
                format!("{} · {}", item.title, item.detail)
            })
            .debug_selector(|| "palette-item".into())
            .styles(|styles| styles.disabled(|s| s.opacity(0.72)))
            .w_full()
            .justify_start()
            .h(px(36.))
            .gap_3()
            .px_3()
            .flex_shrink_0()
            .text_color(theme.foreground)
            .when(selected, |b| {
                b.bg(theme.hover_fill())
                    .border_color(theme.foreground.opacity(0.08))
            })
            .child(
                ui::icon(item.target.icon())
                    .size(px(16.))
                    .text_color(if selected {
                        theme.accent
                    } else {
                        theme.secondary
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(item.title.clone()),
            );
            if !item.detail.is_empty() {
                entry = entry.child(
                    label(item.detail.clone(), cx)
                        .when(!item.enabled, |d| d.text_color(theme.foreground))
                        .text_size(px(12.))
                        .max_w(relative(0.5))
                        .truncate(),
                );
            } else if used {
                entry = entry.child(label("Recent", cx));
            }
            if !shortcut.is_empty() {
                entry = entry.child(
                    label(shortcut.clone(), cx)
                        .debug_selector(move || format!("palette-shortcut-{shortcut}"))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(theme.inset)
                        .border_1()
                        .border_color(theme.border),
                );
            }
            if more {
                entry = entry.child(
                    ui::icon(I::ChevronRight)
                        .size(px(14.))
                        .text_color(theme.secondary),
                );
            }
            items = items.child(entry);
        }
        if entries.is_empty() {
            let message = match mode {
                Mode::Commands => "No matching commands",
                Mode::Quick => "No matches. Type > to search commands.",
                Mode::Workspaces => "No matching open workspaces",
                Mode::Tables => "No matches in the loaded catalog",
                Mode::Columns => "No matching columns",
                Mode::Themes => "No matching themes",
                Mode::Export => "No matching formats",
            };
            items = items.child(label(message, cx).px_3().py_3());
        }

        let switch = if mode == Mode::Quick {
            format!("Commands   {}", hint("command_palette"))
        } else {
            format!("Quick Open   {}", hint("quick_open"))
        };
        let mut header = row()
            .flex_shrink_0()
            .h(px(54.))
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(theme.border);
        if nested {
            header = header.child(
                action("palette-back", "", false, true, cx, |s, w, cx| {
                    s.dismiss_palette(w, cx);
                })
                .accessibility_label("Back to commands")
                .px_1()
                .child(ui::icon(I::ChevronLeft)),
            );
        } else {
            header = header.child(
                ui::icon(if mode == Mode::Quick {
                    I::Search
                } else {
                    I::ChevronRight
                })
                .size(px(17.))
                .text_color(theme.secondary),
            );
        }
        header = header
            .child(
                div()
                    .flex_shrink_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(mode.name()),
            )
            .child(div().w(px(1.)).h(px(17.)).bg(theme.border))
            .child(
                div().flex_1().min_w_0().child(
                    ui::input("quick-filter", &self.quick_filter, window, cx)
                        .aria_label(mode.name())
                        .bg(transparent_black())
                        .border_0(),
                ),
            )
            .child(self.dialogs.maximize_button("command-palette", cx))
            .child(
                action("close-palette", "Esc", false, true, cx, |s, w, cx| {
                    s.dismiss_palette(w, cx);
                })
                .accessibility_label(if nested {
                    "Back to commands"
                } else {
                    "Close palette"
                })
                .debug_selector(|| "close-palette".into())
                .px_2()
                .border_color(theme.border),
            );

        let count = match entries.len() {
            MAX_MATCHES => "First 80 matches".into(),
            1 => "1 match".into(),
            n => format!("{n} matches"),
        };
        let count = if matches!(mode, Mode::Quick | Mode::Tables) && self.database.is_some() {
            let index = &self.palette.relations;
            if index.pending.is_some() {
                format!("{count} · indexing…")
            } else if index.partial || index.route != Some(self.tx.route) || !self.namespace.known {
                format!("{count} · current scope only")
            } else {
                count
            }
        } else {
            count
        };
        self.modal(
            "command-palette",
            "",
            column()
                .id("command-palette")
                .key_context("RowboatPalette")
                .debug_selector(|| "command-palette".into())
                .w(px(660.))
                .h(px(match mode {
                    Mode::Export => 228.,
                    Mode::Workspaces => {
                        114. + 38.
                            * self.shared.borrow().palette.workspaces.len().clamp(2, 10) as f32
                    }
                    _ => 490.,
                }))
                .capture_action(
                    cx.listener(|s, _: &gpui_kit::base::input::MoveHome, _, cx| {
                        cx.stop_propagation();
                        s.palette_edge(false, cx);
                    }),
                )
                .capture_action(cx.listener(|s, _: &gpui_kit::base::input::MoveEnd, _, cx| {
                    cx.stop_propagation();
                    s.palette_edge(true, cx);
                }))
                .gap_2()
                .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                    let key = e.keystroke.key.as_str();
                    let mods = &e.keystroke.modifiers;
                    if key == "enter" && (mods.control || mods.alt || mods.platform || mods.shift) {
                        cx.stop_propagation();
                        if mods.alt
                            && !mods.control
                            && !mods.platform
                            && !mods.shift
                            && let Some(target @ Target::Table(_)) = s.palette.selected.clone()
                        {
                            s.dispatch_palette(target, true, w, cx);
                        }
                    } else if !mods.control && !mods.alt && !mods.platform {
                        match key {
                            "up" | "down" => {
                                let items = s.palette_items(cx);
                                s.palette.cursor.step(&items, key == "down");
                                s.select_palette_item(&items, s.palette.cursor.index);
                            }
                            "backspace"
                                if s.palette.parent.is_some()
                                    && s.quick_filter.read(cx).value().is_empty() =>
                            {
                                s.dismiss_palette(w, cx);
                            }
                            _ => return,
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .child(header)
                .child(
                    column()
                        .relative()
                        .flex_1()
                        .child(
                            items
                                .id("palette-results")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .track_scroll(&self.palette.scroll),
                        )
                        .child(ui::thumb("palette-thumb", &self.palette.scroll, window, cx)),
                )
                .child(
                    row()
                        .flex_shrink_0()
                        .px_3()
                        .py_1()
                        .min_h(px(40.))
                        .border_t_1()
                        .border_color(theme.border)
                        .child(label(count, cx))
                        .child(div().flex_1())
                        .when(!nested, |r| {
                            r.child(
                                action(
                                    "palette-switch",
                                    switch,
                                    false,
                                    true,
                                    cx,
                                    move |s, w, cx| {
                                        if mode == Mode::Quick {
                                            s.show_commands(w, cx);
                                        } else {
                                            s.show_palette(w, cx);
                                        }
                                    },
                                )
                                .text_size(px(11.))
                                .px_2(),
                            )
                        })
                        .when(mode == Mode::Quick, |r| r.child(label("or type >", cx)))
                        .child(div().flex_1())
                        .child(label(
                            if matches!(self.palette.selected, Some(Target::Table(_))) {
                                "Alt Enter  Preview     Enter  Keep"
                            } else {
                                "↑ ↓  Navigate      Enter  Choose"
                            },
                            cx,
                        )),
                ),
            cx,
        )
    }
}
