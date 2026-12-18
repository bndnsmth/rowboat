//! Captured execution provenance and editor-linked positions. No database I/O.
use crate::app::Workbench;
use gpui_kit::{prelude::*, *};
use rowboat_core::{
    Engine,
    execution::{BoundaryError, ErrorPosition, RunScope},
};
use std::{cell::RefCell, collections::HashMap, ops::Range};

pub struct RunSource {
    pub editor_snapshot: SharedString,
    pub source_range: Range<usize>,
    pub submitted_sql: String,
    parameter_snapshot: SharedString,
    pub table_label: Option<String>,
    namespace: Option<(String, Option<String>)>,
    pub connection_id: String,
    pub engine: Engine,
    pub session_generation: u64,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub scope: RunScope,
    /// None if parameters/rewrite changed the submitted SQL coordinates.
    pub error_offset: Option<usize>,
    pub position_maps_directly: bool,
}
struct Preview {
    sql: SharedString,
    engine: Engine,
    ranges: Result<Vec<Range<usize>>, BoundaryError>,
}
#[derive(Default)]
pub struct State {
    pub launches: HashMap<usize, RunSource>,
    /// Stream failures are shown with their result, not as a second workspace toast.
    pub inline_error: Option<usize>,
    pub document_status: Option<String>,
    preview: RefCell<Option<Preview>>,
}
fn coordinates(text: &str, byte: usize) -> (usize, usize) {
    let before = &text[..byte];
    (
        before.bytes().filter(|b| *b == b'\n').count() + 1,
        before.rsplit('\n').next().unwrap_or("").chars().count() + 1,
    )
}
pub(crate) fn range_label(text: &str, range: &Range<usize>) -> String {
    let (line, col) = coordinates(text, range.start);
    let (end_line, end_col) = coordinates(text, range.end);
    format!("L{line}:{col}–L{end_line}:{end_col}")
}
impl Workbench {
    pub(crate) fn sql_session_ready(&self) -> bool {
        self.transaction_known
            && self.namespace.known
            && self.namespace.snapshot.is_some()
            && self.database.as_ref().is_some_and(|db| !db.is_retired())
    }
    fn execution_namespace(&self) -> Option<(String, Option<String>)> {
        if !self.namespace.known {
            return None;
        }
        let catalog = self.namespace.snapshot.as_ref()?;
        Some((catalog.database.clone(), catalog.current_schema.clone()))
    }
    /// Bind the action to the exact editor and parameter inputs from submission.
    /// Comparing the snapshots keeps parameter expansion out of the paint path.
    pub(crate) fn matching_result_scope(&self, cx: &App) -> Option<RunScope> {
        let source = self.stream_result_source(cx)?;
        source.table_label.as_ref()?;
        Some(source.scope)
    }
    pub(crate) fn stream_result_source(&self, cx: &App) -> Option<&RunSource> {
        // An offline or paused table has no data source. Never substitute the
        // last SQL document just because its editor still matches its result.
        if self.page != crate::app::Page::Query {
            return None;
        }
        let tab = &self.tabs[self.active_tab];
        let source = self.execution_source(tab.id)?;
        let editor = tab.editor.read(cx);
        if self.results_read_only()
            || tab.results.len() != 1
            || tab.error.is_some()
            || tab.query_progress.as_ref().is_some_and(|p| p.previous)
            || tab.results[0].columns.is_empty()
            || tab.connection_id.as_ref() != Some(&source.connection_id)
            || source.connection_id != self.profile.as_ref()?.id
            || source.engine != self.execution_engine()
            || self.session_generation != source.session_generation
            || source.namespace.as_ref()? != &self.execution_namespace()?
            || source.editor_snapshot != editor.value()
            || source.parameter_snapshot != tab.parameters.read(cx).value()
        {
            return None;
        }
        let range = match source.scope {
            RunScope::Current => self.current_execution_range(cx).ok()?,
            RunScope::Selection => editor.selected_range(),
            RunScope::All => 0..source.editor_snapshot.len(),
            RunScope::SelectionOrAll => return None,
        };
        if source.source_range != range
            || (!editor.selected_range().is_empty() && editor.selected_range() != range)
        {
            return None;
        }
        Some(source)
    }
    pub fn execution_source(&self, tab: usize) -> Option<&RunSource> {
        self.execution.launches.get(&tab)
    }
    pub(crate) fn execution_engine(&self) -> Engine {
        self.profile
            .as_ref()
            .or_else(|| {
                self.state
                    .connections
                    .iter()
                    .find(|p| Some(&p.id) == self.owner.as_ref())
            })
            .map_or(Engine::Postgres, |p| p.engine)
    }
    pub(crate) fn current_execution_range(&self, cx: &App) -> Result<Range<usize>, BoundaryError> {
        let editor = self.tabs[self.active_tab].editor.read(cx);
        let sql = editor.value();
        let engine = self.execution_engine();
        let mut cache = self.execution.preview.borrow_mut();
        if cache
            .as_ref()
            .is_none_or(|p| p.sql != sql || p.engine != engine)
        {
            *cache = Some(Preview {
                ranges: rowboat_core::execution::statement_ranges(engine, &sql),
                sql,
                engine,
            });
        }
        let ranges = cache
            .as_ref()
            .unwrap()
            .ranges
            .as_ref()
            .map_err(Clone::clone)?;
        ranges
            .iter()
            .find(|r| editor.cursor() < r.end)
            .or_else(|| ranges.last())
            .cloned()
            .ok_or_else(|| BoundaryError {
                offset: editor.cursor(),
                message: "No SQL statement at the cursor".into(),
            })
    }
    pub(crate) fn capture_execution_source(
        &mut self,
        range: Range<usize>,
        submitted_sql: &str,
        scope: RunScope,
        cx: &App,
    ) {
        self.execution
            .launches
            .retain(|id, _| self.tabs.iter().any(|t| t.id == *id));
        let tab = &self.tabs[self.active_tab];
        let snapshot = tab.editor.read(cx).value();
        if snapshot.len() > 1024 * 1024 || submitted_sql.len() > 1024 * 1024 {
            self.execution.launches.remove(&tab.id);
            return;
        }
        let position_maps_directly = &snapshot[range.clone()] == submitted_sql;
        let scope = if scope == RunScope::SelectionOrAll {
            if tab.editor.read(cx).selected_range().is_empty() {
                RunScope::All
            } else {
                RunScope::Selection
            }
        } else {
            scope
        };
        self.execution.launches.insert(
            tab.id,
            RunSource {
                editor_snapshot: snapshot,
                source_range: range,
                submitted_sql: submitted_sql.to_owned(),
                parameter_snapshot: tab.parameters.read(cx).value(),
                table_label: rowboat_core::database::select_table_label(
                    self.execution_engine(),
                    submitted_sql,
                ),
                namespace: self.execution_namespace(),
                connection_id: self.profile.as_ref().unwrap().id.clone(),
                engine: self.execution_engine(),
                session_generation: self.session_generation,
                started_at: chrono::Utc::now(),
                scope,
                error_offset: None,
                position_maps_directly,
            },
        );
    }
    pub(crate) fn receive_execution_position(
        &mut self,
        tab: usize,
        position: Option<ErrorPosition>,
    ) {
        if let Some(source) = self.execution.launches.get_mut(&tab) {
            source.error_offset = position
                .filter(|p| {
                    source.position_maps_directly
                        && source.session_generation == self.session_generation
                        && p.byte_offset <= source.submitted_sql.len()
                        && source.submitted_sql.is_char_boundary(p.byte_offset)
                })
                .map(|p| source.source_range.start + p.byte_offset);
        }
    }
    pub(crate) fn reveal_execution_error(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tab = &self.tabs[self.active_tab];
        let Some(source) = self.execution_source(tab.id) else {
            return;
        };
        let Some(offset) = source.error_offset else {
            return;
        };
        if source.editor_snapshot != tab.editor.read(cx).value()
            || source.session_generation != self.session_generation
            || self
                .profile
                .as_ref()
                .is_none_or(|p| p.id != source.connection_id || p.engine != source.engine)
        {
            self.fail("SQL changed since this execution; error navigation is unavailable.".into());
            cx.notify();
            return;
        }
        tab.editor.update(cx, |e, cx| {
            e.set_selected_range(offset..offset, cx);
            e.focus(window, cx);
        });
        cx.notify();
    }
    pub(crate) fn reveal_current_execution(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let range = match self.current_execution_range(cx) {
            Ok(range) => range,
            Err(error) => error.offset..error.offset,
        };
        if range.end <= self.tabs[self.active_tab].editor.read(cx).value().len() {
            self.tabs[self.active_tab].editor.update(cx, |e, cx| {
                e.set_selected_range(range, cx);
                e.focus(window, cx);
            });
            cx.notify();
        }
    }
}
