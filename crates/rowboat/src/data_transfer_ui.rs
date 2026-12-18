//! Bounded file preview and atomic streaming transfer with operation-specific cancellation.
use crate::ui::{self, ActiveTheme};
use crate::{
    app::{Event, Page, Workbench},
    forms::RowTarget,
    view::{action, column, label, row},
    workspace_model::Route,
};
use gpui_kit::{prelude::*, *};
use rowboat_core::{BrowseRequest, FilterExpr, QueryResult};
use rowboat_services::{
    ExportRequest, ImportPreview, TransferControl, TransferFormat, TransferOptions,
    TransferProgress, TransferSummary,
};
use std::{path::PathBuf, sync::Arc};

struct LocalExport {
    selection: bool,
    result: Arc<QueryResult>,
}

pub struct DataTransfer {
    id: uuid::Uuid,
    route: Route,
    target: Option<RowTarget>,
    import: bool,
    format: TransferFormat,
    sql: String,
    local: Option<LocalExport>,
    matching: Option<(BrowseRequest, Option<FilterExpr>)>,
    path: Option<PathBuf>,
    picking: bool,
    running: bool,
    preview: Option<ImportPreview>,
    control: TransferControl,
    progress: tokio::sync::watch::Receiver<TransferProgress>,
    message: Option<String>,
}
pub enum DataTransferEvent {
    Chosen {
        id: uuid::Uuid,
        result: Result<Option<PathBuf>, String>,
    },
    Preview {
        id: uuid::Uuid,
        result: Result<Box<ImportPreview>, String>,
    },
    Finished {
        id: uuid::Uuid,
        result: Result<TransferSummary, String>,
        transaction: Result<bool, String>,
    },
    Published {
        id: uuid::Uuid,
        result: Result<TransferSummary, String>,
    },
}
impl DataTransfer {
    fn new(route: Route, target: Option<RowTarget>, format: TransferFormat) -> Self {
        let control = TransferControl::default();
        let progress = control.subscribe();
        Self {
            id: uuid::Uuid::new_v4(),
            route,
            target,
            format,
            control,
            progress,
            import: false,
            sql: String::new(),
            local: None,
            matching: None,
            path: None,
            picking: false,
            running: false,
            preview: None,
            message: None,
        }
    }
}
impl Workbench {
    pub(crate) fn export_local(
        &mut self,
        selection: bool,
        format: TransferFormat,
        cx: &mut Context<Self>,
    ) {
        if self.results_read_only() || self.busy || self.has_row_draft() || self.modal_open() {
            return;
        }
        let result = if selection {
            let Some(range) = self.grid_range(cx) else {
                return;
            };
            match self.copy_projection(range, false, Default::default(), cx) {
                Ok(result) => result,
                Err(e) => {
                    self.fail(e.to_string());
                    cx.notify();
                    return;
                }
            }
        } else {
            let Some(mut result) = self.current_result().cloned() else {
                return;
            };
            let filter = self.loaded_find(cx);
            if !filter.is_empty() {
                result.rows.retain(|row| {
                    row.iter()
                        .any(|c| c.display().to_lowercase().contains(&filter))
                });
            }
            result
        };
        let target = (self.page == Page::Table)
            .then(|| self.current_target())
            .flatten();
        let mut d = DataTransfer::new(self.tx.route, target, format);
        d.local = Some(LocalExport {
            selection,
            result: Arc::new(result),
        });
        self.data_transfer = Some(d);
        cx.notify();
    }
    pub(crate) fn export_matching(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Table
            || self.current_target().is_none()
            || self.data_transfer.is_some()
        {
            return;
        }
        self.show_data_transfer(false, TransferFormat::Csv, cx);
        let expression = self.filter_expression();
        if let Some(d) = &mut self.data_transfer {
            d.matching = Some((self.browse_request.clone(), expression));
            d.sql.clear();
        }
    }
    pub fn show_data_transfer(
        &mut self,
        import: bool,
        format: TransferFormat,
        cx: &mut Context<Self>,
    ) {
        if !import && format == TransferFormat::JsonArray {
            self.fail("JSON arrays are import-only; choose CSV, JSON Lines or SQL export".into());
            cx.notify();
            return;
        }
        if !self.can_leave() || self.close_requested || self.has_extension_dialog() {
            cx.notify();
            return;
        }
        let Some(db) = self.database.as_ref() else {
            return;
        };
        if import && (!self.grid_writable() || self.transaction || !self.transaction_known) {
            self.fail("Import requires an idle writable base table, with no open transaction or pending edits.".into());
            cx.notify();
            return;
        }
        let target = if self.page == Page::Table {
            self.current_target()
        } else {
            None
        };
        let sql = if import {
            String::new()
        } else if let Some(target) = &target {
            format!(
                "SELECT * FROM {}.{}",
                rowboat_core::sql::quote_ident(db.engine(), &target.table.schema),
                rowboat_core::sql::quote_ident(db.engine(), &target.table.name)
            )
        } else {
            let Some(source) = self.stream_result_source(cx) else {
                self.fail("The result no longer matches the editor or session. Export loaded rows or run the intended query first.".into());
                cx.notify();
                return;
            };
            source.submitted_sql.clone()
        };
        if !import && let Err(e) = db.validate_export(&sql) {
            self.fail(e.to_string());
            cx.notify();
            return;
        }
        if !import
            && db.engine() != rowboat_core::Engine::Sqlite
            && (self.transaction || !self.transaction_known)
        {
            self.fail(
                "Streaming export requires an idle autocommit session. Export loaded rows instead."
                    .into(),
            );
            cx.notify();
            return;
        }
        self.data_transfer = Some(DataTransfer {
            import,
            sql,
            ..DataTransfer::new(self.tx.route, target, format)
        });
        cx.notify();
    }
    fn choose_data_file(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &mut self.data_transfer else {
            return;
        };
        if d.running || d.picking || self.close_requested {
            return;
        }
        d.picking = true;
        d.preview = None;
        d.path = None;
        let id = d.id;
        let tx = self.tx.clone();
        if d.import {
            let receiver = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Choose lossless CSV, JSON Lines or JSON array input".into()),
            });
            cx.spawn(async move |_, _| {
                let result = match receiver.await {
                    Ok(Ok(paths)) => Ok(paths.and_then(|p| p.into_iter().next())),
                    Ok(Err(e)) => Err(format!("{e:#}")),
                    Err(e) => Err(e.to_string()),
                };
                let _ = tx.send(Event::DataTransfer(Box::new(DataTransferEvent::Chosen {
                    id,
                    result,
                })));
            })
            .detach();
        } else {
            let name = match d.format {
                TransferFormat::JsonArray if d.local.is_some() => "rowboat-export.json",
                TransferFormat::JsonArray => {
                    d.picking = false;
                    d.message = Some("JSON arrays are import-only".into());
                    return;
                }
                TransferFormat::Csv => "rowboat-export.csv",
                TransferFormat::JsonLines => "rowboat-export.jsonl",
                TransferFormat::Sql => "rowboat-export.sql",
            };
            let receiver = cx.prompt_for_new_path(
                std::path::Path::new(std::env::var("HOME").as_deref().unwrap_or(".")),
                Some(name),
            );
            cx.spawn(async move |_, _| {
                let result = match receiver.await {
                    Ok(Ok(path)) => Ok(path),
                    Ok(Err(e)) => Err(format!("{e:#}")),
                    Err(e) => Err(e.to_string()),
                };
                let _ = tx.send(Event::DataTransfer(Box::new(DataTransferEvent::Chosen {
                    id,
                    result,
                })));
            })
            .detach();
        }
        cx.notify();
    }
    fn start_data_transfer(&mut self, apply: bool, cx: &mut Context<Self>) {
        if self.busy || self.close_requested || self.has_row_draft() {
            return;
        }
        let Some(d) = &self.data_transfer else {
            return;
        };
        if d.running
            || d.picking
            || d.route != self.tx.route
            || d.target.is_some() && d.target != self.current_target()
        {
            return;
        }
        let Some(path) = d.path.clone() else {
            return;
        };
        if let Some(local) = &d.local {
            let result = local.result.clone();
            let engine = self.profile.as_ref().map(|p| p.engine).unwrap_or_default();
            let table = d.target.clone();
            let format = d.format;
            let id = d.id;
            let tx = self.tx.clone();
            self.busy = true;
            self.transfer_running = true;
            self.data_transfer.as_mut().unwrap().running = true;
            self.runtime.spawn_blocking(move || {
                let result = (|| {
                    let data = match format {
                        TransferFormat::Csv => rowboat_services::export_csv(&result)?,
                        TransferFormat::JsonArray => rowboat_services::export_json(&result)?,
                        TransferFormat::Sql => {
                            let target = table
                                .ok_or_else(|| anyhow::anyhow!("SQL INSERT requires a table"))?;
                            rowboat_services::export_sql(engine, &target.table, &result)?
                        }
                        TransferFormat::JsonLines => anyhow::bail!("Choose JSON for loaded data"),
                    };
                    rowboat_services::publish_new_file(&path, data.as_bytes())?;
                    Ok::<_, anyhow::Error>(TransferSummary {
                        rows: result.rows.len() as u64,
                        bytes: data.len() as u64,
                        columns: result.columns.len(),
                    })
                })()
                .map_err(|e| format!("{e:#}"));
                let _ = tx.send(Event::DataTransfer(Box::new(
                    DataTransferEvent::Published { id, result },
                )));
            });
            cx.notify();
            return;
        }
        if !self.changes.is_empty() {
            return;
        }
        if !d.import
            && d.target.is_none()
            && (self.page != Page::Query
                || self
                    .stream_result_source(cx)
                    .is_none_or(|source| source.submitted_sql != d.sql))
        {
            self.fail(
                "The query or session changed. Close Export and review the result again.".into(),
            );
            cx.notify();
            return;
        }
        let Some(db) = self.database.clone() else {
            return;
        };
        if d.import
            && (self.transaction
                || !self.transaction_known
                || self.profile.as_ref().is_none_or(|p| p.read_only))
        {
            return;
        }
        let id = d.id;
        let import = d.import;
        let format = d.format;
        let sql = d.sql.clone();
        let matching = d.matching.clone();
        let target = d.target.clone();
        let preview = d.preview.clone();
        if apply && preview.is_none() {
            return;
        }
        let d = self.data_transfer.as_mut().unwrap();
        if import && !apply {
            d.preview = None;
        }
        d.control = TransferControl::default();
        d.progress = d.control.subscribe();
        d.running = true;
        d.message = None;
        let control = d.control.clone();
        self.busy = true;
        self.transfer_running = true;
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            if import && !apply {
                let result = rowboat_services::preview_import(
                    &path,
                    format,
                    &TransferOptions::default(),
                    &control,
                )
                .await
                .map(Box::new)
                .map_err(|e| format!("{e:#}"));
                let _ = tx.send(Event::DataTransfer(Box::new(DataTransferEvent::Preview {
                    id,
                    result,
                })));
            } else {
                let result = if import {
                    rowboat_services::apply_import(
                        &db,
                        &target.unwrap().table,
                        &preview.unwrap(),
                        &control,
                    )
                    .await
                } else {
                    let request = ExportRequest {
                        sql,
                        destination: path,
                        format,
                        table: target.map(|t| t.table),
                        options: TransferOptions::default(),
                    };
                    if let Some((browse, expression)) = matching {
                        rowboat_services::export_matching(
                            &db,
                            &request,
                            &browse,
                            expression.as_ref(),
                            &control,
                        )
                        .await
                    } else {
                        rowboat_services::export_query(&db, &request, &control).await
                    }
                }
                .map_err(|e| format!("{e:#}"));
                let transaction = db.in_transaction().await.map_err(|e| format!("{e:#}"));
                let _ = tx.send(Event::DataTransfer(Box::new(DataTransferEvent::Finished {
                    id,
                    result,
                    transaction,
                })));
            }
        });
        cx.notify();
    }
    pub fn receive_data_transfer(&mut self, event: DataTransferEvent, cx: &mut Context<Self>) {
        let id = match &event {
            DataTransferEvent::Chosen { id, .. }
            | DataTransferEvent::Preview { id, .. }
            | DataTransferEvent::Published { id, .. }
            | DataTransferEvent::Finished { id, .. } => *id,
        };
        let Some(d) = &mut self.data_transfer else {
            return;
        };
        if d.id != id || d.route != self.tx.route {
            return;
        }
        match event {
            DataTransferEvent::Published { result, .. } => {
                d.running = false;
                self.busy = false;
                self.transfer_running = false;
                d.message = Some(match result {
                    Ok(summary) => format!(
                        "Completed · {} rows · {} bytes",
                        summary.rows, summary.bytes
                    ),
                    Err(e) => format!("Export failed: {e}"),
                });
            }
            DataTransferEvent::Chosen { result, .. } => {
                d.picking = false;
                if self.close_requested {
                    return;
                }
                match result {
                    Ok(path) => d.path = path,
                    Err(error) => d.message = Some(error),
                }
            }
            DataTransferEvent::Preview { result, .. } => {
                d.running = false;
                self.busy = false;
                self.transfer_running = false;
                match result {
                    Ok(preview) => d.preview = Some(*preview),
                    Err(error) => d.message = Some(error),
                }
            }
            DataTransferEvent::Finished {
                result,
                transaction,
                ..
            } => {
                d.running = false;
                self.busy = false;
                self.transfer_running = false;
                d.preview = None;
                d.message = Some(match result {
                    Ok(summary) => format!(
                        "Completed · {} rows · {} bytes",
                        summary.rows, summary.bytes
                    ),
                    Err(e) => format!("Transfer failed / cancelled: {e}"),
                });
                if d.import {
                    self.table_result = Default::default();
                    self.structure = Default::default();
                    self.selected = None;
                }
                match transaction {
                    Ok(active) => {
                        self.transaction = active;
                        self.transaction_known = true;
                    }
                    Err(e) => {
                        self.transaction_known = false;
                        self.fail(e);
                    }
                }
            }
        }
        cx.notify();
    }
    pub fn poll_data_transfer(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = &mut self.data_transfer
            && d.progress.has_changed().unwrap_or(false)
        {
            d.progress.borrow_and_update();
            cx.notify();
        }
    }
    pub fn dismiss_data_transfer(&mut self) {
        if self.data_transfer.as_ref().is_some_and(|d| !d.running) {
            self.data_transfer = None;
        }
    }
    pub fn cancel_data_transfer(&mut self) -> bool {
        if let Some(d) = &self.data_transfer
            && d.running
            && d.local.is_none()
        {
            d.control.cancel();
            return true;
        }
        false
    }
    pub fn render_data_transfer(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let d = self.data_transfer.as_ref().unwrap();
        let theme = cx.omarchy().clone();
        let progress = d.progress.borrow();
        let mut body = column()
            .p_4()
            .gap_3()
            .text_size(crate::theme_controller::interface_size(cx))
            .child(label(
                format!("{} · session {}", self.target_title(), d.route.generation),
                cx,
            ));
        if !d.import {
            let mut formats = row().flex_wrap().gap_2();
            let json = if d.local.is_some() {
                (TransferFormat::JsonArray, "JSON")
            } else {
                (TransferFormat::JsonLines, "JSON Lines")
            };
            for (format, name) in [
                (TransferFormat::Csv, "CSV"),
                json,
                (TransferFormat::Sql, "SQL inserts"),
            ] {
                if format == TransferFormat::Sql && d.target.is_none() {
                    continue;
                }
                formats = formats.child(action(
                    format!("export-{format:?}"),
                    name,
                    d.format == format,
                    !d.running && !d.picking,
                    cx,
                    move |s, _, cx| {
                        if let Some(d) = &mut s.data_transfer
                            && !d.running
                            && !d.picking
                            && d.format != format
                        {
                            d.format = format;
                            d.path = None;
                            d.message = None;
                            cx.notify();
                        }
                    },
                ));
            }
            body = body.child(formats);
        }
        if let Some(target) = &d.target {
            body = body.child(label(
                format!(
                    "Target: {}.{} · session {}",
                    target.table.schema, target.table.name, target.session_generation
                ),
                cx,
            ));
        }
        if let Some(local) = &d.local {
            body = body.child(div().font_weight(FontWeight::MEDIUM).child(format!("{} · {} rows × {} columns", if local.selection { "Selection" } else { "Loaded rows" }, local.result.rows.len(), local.result.columns.len())))
                .child(label(if local.selection {
                    "Displayed cells, including staged updates. Rows marked for deletion are still included. No SQL will run."
                } else {
                    "Original loaded values, including hidden columns. Respects local Find and sort. No staged edits or SQL execution."
                }, cx));
        } else if let Some((request, expression)) = &d.matching {
            let predicates = request
                .filters
                .iter()
                .map(|f| crate::filters_ui::describe_filter(&FilterExpr::Leaf(f.clone())))
                .chain(expression.iter().map(crate::filters_ui::describe_filter))
                .collect::<Vec<_>>()
                .join(" AND ");
            let sort = request
                .sort
                .iter()
                .chain(&request.then_by)
                .map(|(k, asc)| format!("{k} {}", if *asc { "↑" } else { "↓" }))
                .collect::<Vec<_>>()
                .join(", ");
            body = body
                .child(div().font_weight(FontWeight::MEDIUM).child("All matching · every page, all columns"))
                .child(div().p_3().rounded(px(7.)).bg(theme.inset).font_family(theme.mono_font.clone())
                    .child(if predicates.is_empty() { "No filters".to_string() } else { predicates }))
                .child(label(if sort.is_empty() { "Default table order".to_string() } else { format!("Sort: {sort}") },cx))
                .child(label("Runs one read-only SELECT with the table filters and ordering. Streams database values, excluding staged edits.",cx));
        } else if !d.import {
            let scope = if d.target.is_some() {
                "Entire table · ignores table filters, sorting and page limits."
            } else {
                "Reruns the SQL below · ignores local Find and sort. One read-only SELECT only; for other SQL, export loaded rows."
            };
            body = body
                .child(div().font_weight(FontWeight::MEDIUM).child(scope))
                .child(label(
                    "Export executes once in this session. Choose a new destination file.",
                    cx,
                ))
                .child(
                    div()
                        .p_3()
                        .rounded(px(7.))
                        .bg(theme.inset)
                        .font_family(theme.mono_font.clone())
                        .child(d.sql.clone()),
                );
        } else {
            body=body.child(label("CSV uses Rowboat’s NULL and binary encoding. JSON Lines needs one object per line; JSON arrays need one object per row. Preview validates the entire file. Apply rechecks the file and imports it in one transaction.",cx));
            let mut formats = row().flex_wrap().p_2().bg(theme.surface);
            for (index, format) in [
                TransferFormat::Csv,
                TransferFormat::JsonLines,
                TransferFormat::JsonArray,
            ]
            .into_iter()
            .enumerate()
            {
                formats = formats.child(
                    action(
                        ("import-format", index),
                        match format {
                            TransferFormat::Csv => "CSV",
                            TransferFormat::JsonLines => "JSON Lines",
                            TransferFormat::JsonArray => "JSON array",
                            TransferFormat::Sql => "SQL",
                        },
                        false,
                        !d.running && !d.picking && !self.busy,
                        cx,
                        move |s, _, cx| {
                            if let Some(d) = &mut s.data_transfer
                                && !d.running
                                && !d.picking
                            {
                                d.format = format;
                                d.preview = None;
                                d.message = Some("Format changed; scan again before Apply".into());
                            }
                            cx.notify();
                        },
                    )
                    .selected(d.format == format)
                    .styles(|s| {
                        s.selected(|s| s.text_color(theme.accent).border_color(theme.accent))
                    }),
                );
            }
            body = body.child(formats);
        }
        body = body
            .child(
                action(
                    "choose-stream-file",
                    if d.picking {
                        "Choosing…"
                    } else {
                        "Choose file…"
                    },
                    false,
                    !d.running && !d.picking,
                    cx,
                    |s, _, cx| s.choose_data_file(cx),
                )
                .self_start()
                .debug_selector(|| "choose-stream-file".into()),
            )
            .child(label(
                d.path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "No file selected".into()),
                cx,
            ));
        if let Some(message) = &d.message {
            body = body.child(label(message.clone(), cx));
        }
        let mut footer = row().child(div().flex_1());
        if d.running && d.local.is_some() {
            footer = footer.child(label("Writing file…", cx));
        } else if d.running {
            body = body.child(label(if d.import {
                "Counts show rows scanned or queued. Wait for Completed to confirm the import committed."
            } else { "Keep this window open until export finishes." },cx));
            footer = row()
                .child(label(
                    format!(
                        "{:?} · {} rows · {} bytes",
                        progress.phase, progress.rows, progress.bytes
                    ),
                    cx,
                ))
                .child(div().flex_1())
                .child(
                    action(
                        "cancel-stream-transfer",
                        "Cancel transfer",
                        false,
                        true,
                        cx,
                        |s, _, cx| {
                            s.cancel_data_transfer();
                            cx.notify();
                        },
                    )
                    .debug_selector(|| "cancel-stream-transfer".into()),
                );
        } else {
            footer = footer.child(
                action(
                    "start-stream-transfer",
                    if d.preview.is_some() {
                        "Scan again"
                    } else if d.import {
                        "Preview file"
                    } else {
                        "Export to new file"
                    },
                    d.preview.is_none(),
                    d.path.is_some() && !d.picking && !self.busy,
                    cx,
                    |s, _, cx| s.start_data_transfer(false, cx),
                )
                .debug_selector(|| "start-stream-transfer".into()),
            );
            if let Some(preview) = &d.preview {
                body = body
                    .child(div().font_weight(FontWeight::MEDIUM).child(format!(
                        "{} rows · {} bytes · {} columns",
                        preview.summary.rows,
                        preview.summary.bytes,
                        preview.columns.len()
                    )))
                    .child(label(format!("Sample · {} rows", preview.sample.len()), cx));
                let mut samples = column()
                    .gap_1()
                    .p_3()
                    .rounded(px(7.))
                    .bg(theme.inset)
                    .font_family(theme.mono_font.clone())
                    .text_size(px(12.));
                for sample in &preview.sample {
                    samples = samples.child(
                        div().child(
                            sample
                                .iter()
                                .map(|(name, cell)| format!("{name}: {}", cell.display()))
                                .collect::<Vec<_>>()
                                .join(" | "),
                        ),
                    );
                }
                body = body.child(samples);
                footer = footer.child(
                    action(
                        "apply-stream-import",
                        "Apply reviewed import",
                        true,
                        !self.busy && self.transaction_known && !self.transaction && !d.picking,
                        cx,
                        |s, _, cx| s.start_data_transfer(true, cx),
                    )
                    .debug_selector(|| "apply-stream-import".into()),
                );
            }
        }
        self.modal(
            "data-transfer",
            if d.import {
                "Import table data"
            } else if d.local.is_some() {
                "Export grid data"
            } else if d.matching.is_some() {
                "Export all matching rows"
            } else if d.target.is_some() {
                "Export entire table"
            } else {
                "Export query data"
            },
            ui::form_panel("stream-transfer-scroll", body, footer, window, cx).w(px(900.)),
            cx,
        )
    }
}
