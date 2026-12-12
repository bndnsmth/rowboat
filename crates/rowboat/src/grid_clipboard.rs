//! Display-order copies and bounded, explicitly confirmed rectangular pastes.
use super::*;
use crate::chrome_ui::Command;
use anyhow::{Result, ensure};

pub(crate) struct PastePreview {
    target: RowTarget,
    origin: crate::staging::GridOrigin,
    selection: GridRange,
    binding: Option<crate::query_edit_ui::Binding>,
    data: grid::GridData,
    header: Option<Vec<Cell>>,
    skip_header: bool,
    message: Option<String>,
    plan: Vec<RowChange>,
}

fn formatted(
    result: &QueryResult,
    format: Command,
    dialect: ClipboardDialect,
    limits: GridLimits,
) -> Result<String> {
    let headers: Vec<_> = result
        .columns
        .iter()
        .map(|c| Cell::Text(c.name.clone()))
        .collect();
    let header_bytes = result.columns.iter().map(|c| c.name.len()).sum::<usize>();
    ensure!(
        header_bytes <= limits.max_bytes,
        "Column headings exceed the clipboard limit"
    );
    let text = match format {
        Command::CopyHeaders => {
            let heading = QueryResult {
                columns: result.columns.clone(),
                rows: vec![headers],
                ..Default::default()
            };
            let range = |rows| {
                GridRange::from_size(
                    GridPosition { row: 0, column: 0 },
                    rows,
                    result.columns.len(),
                )
            };
            let mut text = grid::export_tsv(&heading, range(1)?, dialect, limits)?;
            text.push('\n');
            text.push_str(&grid::export_tsv(
                result,
                range(result.rows.len())?,
                dialect,
                limits,
            )?);
            text
        }
        Command::CopyCsv => rowboat_services::export_csv(result)?,
        Command::CopyJson => {
            ensure!(
                header_bytes.saturating_mul(result.rows.len()) <= limits.max_bytes,
                "Repeated JSON headings exceed the clipboard limit"
            );
            rowboat_services::export_json(result)?
        }
        Command::CopyMarkdown => {
            let mut text = String::new();
            for (i, row) in std::iter::once(&headers).chain(&result.rows).enumerate() {
                if i == 1 {
                    text.push_str("\n|");
                    text.push_str(&" --- |".repeat(headers.len()));
                }
                if i > 0 {
                    text.push('\n');
                }
                text.push('|');
                for cell in row {
                    let value = if *cell == Cell::Null {
                        "*NULL*".into()
                    } else {
                        cell.display()
                            .replace('&', "&amp;")
                            .replace('<', "&lt;")
                            .replace('>', "&gt;")
                            .replace('\\', "\\\\")
                            .replace('|', "\\|")
                            .replace("\r\n", "\n")
                            .replace(['\r', '\n'], "<br>")
                    };
                    ensure!(
                        text.len() + value.len() + 3 <= limits.max_bytes,
                        "Markdown exceeds the clipboard limit"
                    );
                    text.push(' ');
                    text.push_str(&value);
                    text.push_str(" |");
                }
            }
            text
        }
        _ => anyhow::bail!("Unsupported clipboard format"),
    };
    ensure!(
        text.len() <= limits.max_bytes,
        "Encoded selection exceeds the clipboard limit"
    );
    Ok(text)
}

impl Workbench {
    pub(crate) fn copy_formatted(&mut self, format: Command, cx: &mut Context<Self>) {
        let Some(range) = self.grid_range(cx) else {
            return;
        };
        let limits = GridLimits::default();
        let copied = (|| {
            let result = self.copy_projection(range, false, limits, cx)?;
            let text = formatted(&result, format, self.clipboard_dialect(), limits)?;
            Ok::<_, anyhow::Error>((text, result.columns.len()))
        })();
        match copied {
            Ok((text, width)) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.status = format!("Copied {} × {width} with headers", range.rows());
            }
            Err(e) => self.fail(e.to_string()),
        }
        cx.notify();
    }

    fn paste_plan(
        &self,
        selection: GridRange,
        data: &grid::GridData,
        cx: &App,
    ) -> Result<Vec<RowChange>, String> {
        if !self.source_span_visible(selection.start().column, data.width())
            || !self.source_span_visible(selection.start().column, selection.columns())
        {
            return Err("Show hidden columns or unfreeze keys before pasting across a gap.".into());
        }
        let plan = grid::stage_paste(
            &self.editing_result(cx),
            &self.editing_structure(),
            selection.start(),
            data,
            &self.changes,
            GridLimits::default(),
        )
        .map_err(|e| e.to_string())?;
        self.validate_query_changes(&plan)?;
        Ok(plan)
    }

    pub fn paste_grid(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.has_row_draft() || self.modal_open() {
            return;
        }
        let outcome = (|| {
            let target = self.grid_target()?;
            let origin = self.current_origin().ok_or("No current result")?;
            let selection = self.grid_range(cx).ok_or("Select a current cell first")?;
            let text = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .ok_or("Clipboard contains no text")?;
            let mut data = grid::parse_tsv(&text, self.clipboard_dialect(), GridLimits::default())
                .map_err(|e| e.to_string())?;
            let header = (data.height() > 1 && self.current_result().is_some_and(|r| {
                data.rows()[0].iter().enumerate().all(|(i, cell)| {
                    matches!(cell, Cell::Text(name) if r.columns.get(selection.start().column+i).is_some_and(|c| &c.name==name))
                })
            })).then(||data.rows()[0].clone());
            if header.is_some() {
                data = grid::GridData::new(data.rows()[1..].to_vec(), GridLimits::default())
                    .map_err(|e| e.to_string())?;
            }
            let plan = self.paste_plan(selection, &data, cx)?;
            Ok::<_, String>(PastePreview {
                target,
                origin,
                selection,
                data,
                skip_header: header.is_some(),
                header,
                message: None,
                plan,
                binding: self.query_binding(),
            })
        })();
        match outcome {
            Ok(p)
                if p.header.is_none()
                    && p.data.width() == 1
                    && p.data.height() == 1
                    && p.selection.rows() == 1
                    && p.selection.columns() == 1 =>
            {
                self.accept_grid_plan(p.target, Ok(p.plan), cx)
            }
            Ok(p) => {
                self.grid.paste = Some(p);
                w.focus(&self.focus, cx);
            }
            Err(e) => self.fail(e),
        }
        cx.notify();
    }

    fn toggle_paste_header(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.grid.paste.as_ref() else {
            return;
        };
        let Some(header) = &p.header else { return };
        let rows = if p.skip_header {
            std::iter::once(header)
                .chain(p.data.rows())
                .cloned()
                .collect()
        } else {
            p.data.rows()[1..].to_vec()
        };
        let updated = grid::GridData::new(rows, GridLimits::default())
            .map_err(|e| e.to_string())
            .and_then(|data| {
                self.paste_plan(p.selection, &data, cx)
                    .map(|plan| (data, plan))
            });
        let p = self.grid.paste.as_mut().unwrap();
        match updated {
            Ok((data, plan)) => {
                p.data = data;
                p.plan = plan;
                p.skip_header = !p.skip_header;
                p.message = None;
            }
            Err(e) => p.message = Some(format!("Cannot change the header setting: {e}")),
        }
        cx.notify();
    }

    pub(crate) fn confirm_paste(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.grid.paste.take() else {
            return;
        };
        if self.grid_target().as_ref() == Ok(&p.target)
            && self.current_origin().as_ref() == Some(&p.origin)
            && self.query_binding() == p.binding
            && self.grid_range(cx) == Some(p.selection)
            && self.paste_plan(p.selection, &p.data, cx).as_ref() == Ok(&p.plan)
        {
            self.accept_grid_plan(p.target, Ok(p.plan), cx);
        } else {
            self.fail("The paste destination or staged values changed. Review the selection and paste again.".into());
        }
        w.focus(&self.grid_focus, cx);
        cx.notify();
    }

    pub(crate) fn render_paste(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = self.grid.paste.as_ref().unwrap();
        let start = p.selection.start();
        let mut body = column().p_4().gap_2()
            .child(div().font_weight(FontWeight::MEDIUM).child(format!("{}.{} · {} rows × {} columns starting at row {}", p.target.table.schema, p.target.table.name, p.data.height(), p.data.width(), start.row+1)))
            .child(label(format!("Selection: {} × {} · Paste once from the top left.", p.selection.rows(), p.selection.columns()),cx))
            .child(label(if self.grid.lossless { "Lossless TSV · \\N means SQL NULL. Staging does not write to the database." } else { "Plain TSV · empty fields and NULL are text. Staging does not write to the database." },cx));
        if p.header.is_some() {
            body = body.child(
                row()
                    .flex_wrap()
                    .child(label(
                        if p.skip_header {
                            "Matching header skipped"
                        } else {
                            "First row included as data"
                        },
                        cx,
                    ))
                    .child(action(
                        "paste-header",
                        if p.skip_header {
                            "Include first row"
                        } else {
                            "Skip header"
                        },
                        false,
                        true,
                        cx,
                        |s, _, cx| s.toggle_paste_header(cx),
                    )),
            );
        }
        if let Some(message) = &p.message {
            body = body.child(
                div()
                    .text_color(cx.omarchy().warning)
                    .child(message.clone()),
            );
        }
        if let Some(result) = self.current_result() {
            let cols = result
                .columns
                .iter()
                .skip(start.column)
                .take(p.data.width());
            for (i, col) in cols.take(16).enumerate() {
                let sample = p
                    .data
                    .rows()
                    .iter()
                    .take(5)
                    .map(|row| match &row[i] {
                        Cell::Null => "SQL NULL".to_string(),
                        Cell::Binary(b) => format!("{} bytes", b.len()),
                        Cell::Text(t) => format!(
                            "{:?}{}",
                            t.chars().take(64).collect::<String>(),
                            if t.chars().nth(64).is_some() {
                                "…"
                            } else {
                                ""
                            }
                        ),
                    })
                    .collect::<Vec<_>>()
                    .join("  ·  ");
                body = body.child(
                    row()
                        .gap_2()
                        .child(div().w(px(155.)).truncate().child(col.name.clone()))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_family(cx.omarchy().mono_font.clone())
                                .child(sample),
                        ),
                );
            }
        }
        if p.data.height() > 5 || p.data.width() > 16 {
            body = body.child(label("Sample only · first 5 rows and 16 columns", cx));
        }
        let footer = row()
            .child(div().flex_1())
            .child(action(
                "cancel-paste",
                "Cancel",
                false,
                true,
                cx,
                |s, w, cx| {
                    s.grid.paste = None;
                    w.focus(&s.grid_focus, cx);
                    cx.notify();
                },
            ))
            .child(
                action(
                    "confirm-paste",
                    "Stage paste",
                    true,
                    true,
                    cx,
                    Self::confirm_paste,
                )
                .debug_selector(|| "confirm-paste".into()),
            );
        self.modal(
            "paste",
            "Preview paste",
            ui::form_panel("paste-body", body, footer, w, cx).w(px(740.)),
            cx,
        )
    }
}
