use gpui::component::table::ColumnSort;
use gpui::{
    App, Context, Entity, Focusable, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Window, div, prelude::*, px,
};
use gpui_kit::component::{
    ActiveTheme as _, Size,
    input::Input,
    spinner::Spinner,
    table::{Column, TableDelegate, TableState},
};

use crate::database::result::CellEdit as CellValueEdit;
use crate::database::session::DatabaseSession;
use crate::query_tab::CancelCellEdit;
use crate::query_tab::query::{QuerySource, QueryState, SortDirection, SortField};
use crate::query_tab::results::edit::CellEditor;
use crate::query_tab::results::grid::{GridPosition, GridRow};
use crate::query_tab::results::selection::Selection;

pub(super) struct ResultsTable {
    pub(super) query_state: Entity<QueryState>,
    pub(super) session: Entity<DatabaseSession>,
    pub(super) selection: Selection,

    pub(super) pending_rows: Vec<Vec<Option<CellValueEdit>>>,
    pub(super) cell_edit: Option<CellEditor>,
}

impl ResultsTable {
    pub(super) fn new(query_state: Entity<QueryState>, session: Entity<DatabaseSession>) -> Self {
        Self {
            query_state,
            session,
            pending_rows: Vec::new(),
            cell_edit: None,
            selection: Selection::default(),
        }
    }

    pub(super) fn total_rows(&self, cx: &App) -> usize {
        self.query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |output| output.rows.len() + self.pending_rows.len())
    }
}

impl TableDelegate for ResultsTable {
    fn columns_count(&self, cx: &App) -> usize {
        self.query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |output| output.columns.len() + 1)
    }

    fn rows_count(&self, cx: &App) -> usize {
        self.total_rows(cx)
    }

    fn column(&self, column_index: usize, cx: &App) -> Column {
        let Some(column_index) = column_index.checked_sub(1) else {
            return Column::new("row-number", "#")
                .width(40.)
                .fixed_left()
                .selectable(true)
                .resizable(false)
                .movable(false)
                .text_right();
        };
        let query_state = self.query_state.read(cx);

        let Some(output) = query_state.results.as_ref() else {
            return Column::default();
        };

        let Some(column) = output.columns.get(column_index) else {
            return Column::default();
        };

        let cells = output.rows.iter().filter_map(|row| row.get(column_index));
        let longest_cell = cells
            .map(|v| v.value.to_string().chars().count())
            .max()
            .unwrap_or(0);
        let estimated_chars = longest_cell.max(column.name.clone().chars().count());
        let width = (estimated_chars as f32 * 8.0 + 32.0).clamp(64.0, 400.0);

        let col = Column::new(format!("column-{column_index}"), column.name.clone())
            .width(width)
            .p_0();

        let QuerySource::Table(query) = &query_state.query else {
            return col;
        };

        match query
            .ordering()
            .iter()
            .find(|v| v.column_name == column.name.clone())
        {
            Some(sort_field) => match sort_field.direction {
                SortDirection::Ascending => col.ascending(),
                SortDirection::Descending => col.descending(),
            },
            None => col.sortable(),
        }
    }

    fn loading(&self, cx: &App) -> bool {
        self.query_state.read(cx).is_loading()
    }

    fn render_loading(
        &mut self,
        _size: Size,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(cx.theme().muted_foreground)
            .child(Spinner::new())
            .child("Loading results…")
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let message = self
            .query_state
            .read(cx)
            .error_string
            .clone()
            .unwrap_or_else(|| "No rows returned".to_owned());

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(message)
    }

    fn render_td(
        &mut self,
        row_index: usize,
        column_index: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let results = self.query_state.read(cx).results.as_ref();
        let results_row_count = results.map_or(0, |results| results.rows.len());
        let Some(grid_position) =
            GridPosition::from_table(row_index, column_index, results_row_count)
        else {
            return div()
                .w_full()
                .min_w_0()
                .truncate()
                .text_right()
                .text_color(cx.theme().muted_foreground)
                .child((row_index + 1).to_string())
                .into_any_element();
        };

        if let Some(cell_edit) = &self.cell_edit
            && grid_position == cell_edit.cell
        {
            return div()
                .key_context("CellEdit")
                .on_action(cx.listener(|state, _: &CancelCellEdit, window, cx| {
                    state.delegate_mut().cell_edit = None;
                    state.focus_handle(cx).focus(window, cx);
                    cx.notify();
                }))
                .child(
                    Input::new(&cell_edit.input_state)
                        .bordered(false)
                        .focus_bordered(false)
                        .appearance(false),
                )
                .into_any_element();
        }

        let (text, is_modified) = if let Some(cell) = results
            .and_then(|output| output.rows.get(row_index))
            .and_then(|row| row.get(grid_position.column))
        {
            (cell.display_text(), cell.has_new_value())
        } else if let GridRow::Pending(pending_row_ix) = grid_position.row
            && let Some(row) = self.pending_rows.get(pending_row_ix)
            && let Some(cell) = row.get(grid_position.column)
        {
            match cell {
                Some(CellValueEdit::Text(text)) => (text.clone(), true),
                Some(CellValueEdit::SetNull) => ("NULL".to_owned(), true),
                None => (String::new(), true),
            }
        } else {
            (("Missing cell").to_owned(), false)
        };

        let is_cell_selected = self
            .selection
            .contains(row_index, grid_position.table_column());

        div()
            .relative()
            .size_full()
            .px(px(6.))
            .py(px(3.))
            .truncate()
            .when(is_modified, |div| div.bg(cx.theme().warning).opacity(0.18))
            .when(is_cell_selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(cx.theme().tokens.table_active)
                        .border_1()
                        .border_color(cx.theme().table_active_border),
                )
            })
            .text_color(cx.theme().foreground)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |table, _event: &MouseDownEvent, _window, cx| {
                    let delegate = table.delegate_mut();
                    delegate.selection.set_drag_mode(true);
                    delegate.selection.clear();
                    delegate
                        .selection
                        .set_cursor_position(row_index, column_index);
                    cx.notify();
                }),
            )
            .on_mouse_move(
                cx.listener(move |table, event: &MouseMoveEvent, _window, cx| {
                    if !event.pressed_button.is_some_and(|v| v == MouseButton::Left)
                        || !table.delegate().selection.drag_mode()
                    {
                        return;
                    }
                    table
                        .delegate_mut()
                        .selection
                        .select_range(row_index, column_index);
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |table, _event: &MouseUpEvent, _window, cx| {
                    let delegate = table.delegate_mut();
                    delegate.selection.set_drag_mode(false);
                    cx.notify();
                }),
            )
            .child(text)
            .into_any_element()
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(column_id) = col_ix.checked_sub(1) else {
            eprintln!("Cannot substract 1 from column_id");
            return;
        };
        let session = self.session.clone();
        self.query_state.update(cx, |query_state, cx| {
            let column = query_state
                .results
                .as_ref()
                .and_then(|output| output.columns.get(column_id));
            let Some(column) = column else {
                return;
            };
            let QuerySource::Table(query) = &mut query_state.query else {
                return;
            };
            match sort {
                ColumnSort::Ascending => {
                    query.add_ordering(SortField {
                        column_name: column.name.clone(),
                        direction: SortDirection::Ascending,
                    });
                }
                ColumnSort::Descending => {
                    query.add_ordering(SortField {
                        column_name: column.name.clone(),
                        direction: SortDirection::Descending,
                    });
                }
                ColumnSort::Default => {
                    query.remove_ordering(column.name.clone());
                }
            }
            query_state.execute(cx, session);
        })
    }
}
