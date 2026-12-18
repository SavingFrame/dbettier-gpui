use gpui::component::table::TableEvent;
use gpui::{Context, Entity, Focusable, Subscription, Window, div, prelude::*};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    dock::{BasePanel, Panel, PanelEvent},
    input::{InputEvent, InputState},
    table::{DataTable, TableState},
};

use crate::database::session::DatabaseSession;
use crate::query_tab::ApplyTableChanges;
use crate::query_tab::query::QueryState;
use crate::query_tab::results::delegate::ResultsTable;
use crate::query_tab::results::edit::CellEditor;
use crate::query_tab::results::grid::{GridPosition, GridRow};
use crate::query_tab::results::toolbar::ResultsToolbar;

pub(crate) struct ResultsView {
    toolbar: Entity<ResultsToolbar>,
    state: Entity<TableState<ResultsTable>>,
    // NOTE: We also have query_state in the ResultsTable. Not sure if we want to store it in both structs
    query_state: Entity<QueryState>,
    session: Entity<DatabaseSession>,
    // We need to store column names to compare it later with new query and update table header only
    // if columns changed.
    column_names: Option<Vec<String>>,
    _query_observation: Subscription,
    _editor_subscription: Subscription,
}

impl ResultsView {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        query_state: Entity<QueryState>,
        session: Entity<DatabaseSession>,
    ) -> Self {
        let state = cx.new(|cx| {
            TableState::new(
                ResultsTable::new(query_state.clone(), session.clone()),
                window,
                cx,
            )
            .row_selectable(true)
            .col_selectable(true)
            .cell_selectable(true)
        });

        let editor_subscription = cx.subscribe_in(
            &state,
            window,
            |view, _, event: &TableEvent, window, cx| match *event {
                TableEvent::DoubleClickedCell(row, column) => {
                    let Some(grid_position) = GridPosition::from_table(
                        row,
                        column,
                        view.query_state
                            .read(cx)
                            .results
                            .as_ref()
                            .map_or(0, |results| results.rows.len()),
                    ) else {
                        return;
                    };
                    view.on_table_double_click_cell(grid_position, cx, window)
                }
                TableEvent::SelectCell(row, column) => {
                    view.on_table_click_cell(row, column, cx, window)
                }
                _ => (),
            },
        );

        let query_observation = cx.observe(&query_state, |view, _, cx| {
            view.on_query_state_update(cx);
        });

        Self {
            toolbar: cx.new(|cx| {
                ResultsToolbar::new(
                    query_state.clone(),
                    session.clone(),
                    state.clone(),
                    cx,
                    window,
                )
            }),
            state,
            query_state,
            session,
            column_names: None,
            _query_observation: query_observation,
            _editor_subscription: editor_subscription,
        }
    }

    fn on_table_double_click_cell(
        &mut self,
        grid_position: GridPosition,
        cx: &mut Context<Self>,
        window: &mut Window,
    ) {
        let results_row_count = self
            .query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |results| results.rows.len());
        let Some(value) = (match grid_position.row {
            GridRow::Loaded(row) => self
                .query_state
                .read(cx)
                .results
                .as_ref()
                .and_then(|output| output.rows.get(row))
                .and_then(|cells| cells.get(grid_position.column))
                .map(|cell| cell.display_text()),
            GridRow::Pending(pending_row_index) => self
                .state
                .read(cx)
                .delegate()
                .pending_rows
                .get(pending_row_index)
                .and_then(|pending_row| pending_row.get(grid_position.column))
                .map(|slot| {
                    slot.as_ref()
                        .map(|cell| cell.display_text())
                        .unwrap_or_default()
                }),
        }) else {
            return;
        };

        if let Some(existing_position) = self
            .state
            .read(cx)
            .delegate()
            .cell_edit
            .as_ref()
            .map(|cell_edit| cell_edit.cell)
            && grid_position == existing_position
        {
            return;
        }
        let input_state = cx.new(|cx| InputState::new(window, cx).default_value(value));
        input_state.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let input_event_subscription = cx.subscribe_in(
            &input_state,
            window,
            move |view, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    // TODO: We need to check if the next row is exists in the table
                    let next_row = grid_position.table_row(results_row_count) + 1;

                    view.state.update(cx, |state, cx| {
                        let results_table = state.delegate_mut();
                        results_table.commit_cell_edit(cx);
                        results_table.cancel_cell_edit(cx);
                        results_table
                            .selection
                            .select_cell(next_row, grid_position.table_column());
                        results_table
                            .selection
                            .set_cursor_position(next_row, grid_position.table_column());
                        state.set_selected_cell(next_row, grid_position.table_column(), cx);
                        state.scroll_to_row(next_row, cx);
                        state.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    });
                }
            },
        );
        self.state.update(cx, |state, cx| {
            state.delegate_mut().cell_edit = Some(CellEditor {
                input_state,
                cell: grid_position,
                _input_event_subscription: input_event_subscription,
            });
            cx.notify();
        })
    }

    fn on_table_click_cell(
        &mut self,
        row: usize,
        column: usize,
        cx: &mut Context<Self>,
        window: &mut Window,
    ) {
        self.state.update(cx, |state, cx| {
            let selection = &mut state.delegate_mut().selection;
            if window.modifiers().control {
                selection.select_cell(row, column);
                selection.set_cursor_position(row, column);
            } else if window.modifiers().shift {
                selection.select_range(row, column);
            } else {
                selection.clear();
                selection.select_cell(row, column);
                selection.set_cursor_position(row, column);
            }
            state.clear_selection(cx);
            cx.notify();
        });
        let Some(existing_cell) = GridPosition::from_table(
            row,
            column,
            self.query_state
                .read(cx)
                .results
                .as_ref()
                .map_or(0, |results| results.rows.len()),
        ) else {
            return;
        };
        let Some(editing_cell) = self.state.read(cx).delegate().editing_cell() else {
            return;
        };
        if existing_cell != editing_cell {
            self.state.update(cx, |state, cx| {
                let delegated = state.delegate_mut();
                delegated.commit_cell_edit(cx);
                delegated.cancel_cell_edit(cx);
            })
        }
    }

    fn on_query_state_update(&mut self, cx: &mut Context<Self>) {
        let column_names = self.query_state.read(cx).results.as_ref().map(|result| {
            result
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect::<Vec<_>>()
        });
        let columns_changes = self.column_names != column_names;
        if columns_changes {
            self.column_names = column_names;
        }
        self.state.update(cx, |state, cx| {
            // Well, refresh is basically update table header, so we need to call it only when
            // header is changed. For example we dont need to call on ordering change, but we
            // need to call it if we opened another table.
            if columns_changes {
                state.refresh(cx);
            }
            state.delegate_mut().pending_rows = Vec::new();
            cx.notify();
        });
        cx.notify();
    }

    fn on_apply_table_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query_state.update(cx, |state, cx| {
            let pending_rows = self.state.read(cx).delegate().pending_rows.clone();
            state.apply_table_changes(window, cx, self.session.clone(), pending_rows);
        })
    }
}

impl gpui::Focusable for ResultsView {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

impl gpui::EventEmitter<PanelEvent> for ResultsView {}

impl BasePanel for ResultsView {
    fn panel_name(&self) -> &'static str {
        "QueryResults"
    }

    fn closable(&self, _: &gpui::App) -> bool {
        false
    }
}

impl Panel for ResultsView {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Results"
    }

    fn inner_padding(&self, _: &gpui::App) -> bool {
        false
    }
}

impl Render for ResultsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme.background)
            .child(self.toolbar.clone())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(DataTable::new(&self.state).bordered(false).small())
                    .key_context("Table")
                    .on_action(cx.listener(|view, _: &ApplyTableChanges, window, cx| {
                        view.on_apply_table_changes(window, cx);
                    })),
            )
    }
}
