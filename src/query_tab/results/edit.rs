use gpui::{Context, Entity, Subscription, base::input::InputState, component::table::TableState};

use crate::query_tab::results::{
    delegate::ResultsTable,
    grid::{GridPosition, GridRow},
};

pub(super) struct CellEditor {
    pub(super) input_state: Entity<InputState>,
    pub(super) cell: GridPosition,
    pub(super) _input_event_subscription: Subscription,
}

impl ResultsTable {
    pub(super) fn commit_cell_edit(&mut self, cx: &mut Context<TableState<Self>>) {
        let Some(edit) = self.cell_edit.take() else {
            return;
        };
        let value = edit.input_state.read(cx).text().to_string();
        let grid_position = edit.cell;
        match grid_position.row {
            GridRow::Loaded(row) => self.query_state.update(cx, |query_state, cx| {
                if let Some(cell) = query_state
                    .results
                    .as_mut()
                    .and_then(|output| output.rows.get_mut(row))
                    .and_then(|row| row.get_mut(grid_position.column))
                    && cell.value.to_string() != value
                {
                    cell.new_value = Some(crate::database::result::CellEdit::Text(value));
                    cx.notify();
                };
            }),
            GridRow::Pending(pending_row_index)
                if let Some(cell) = self
                    .pending_rows
                    .get_mut(pending_row_index)
                    .and_then(|pending_row| pending_row.get_mut(grid_position.column)) =>
            {
                *cell = Some(crate::database::result::CellEdit::Text(value));
                cx.notify();
            }
            GridRow::Pending(_) => (),
        }
    }
    pub(super) fn cancel_cell_edit(&mut self, cx: &mut Context<TableState<Self>>) {
        self.cell_edit = None;
        cx.notify();
    }

    pub(super) fn editing_cell(&self) -> Option<GridPosition> {
        self.cell_edit.as_ref().map(|edit| edit.cell)
    }

    pub(super) fn add_pending_row(&mut self, cx: &mut Context<TableState<Self>>) {
        let columns_count = self
            .query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |output| output.columns.len());

        self.pending_rows.push(vec![None; columns_count]);
        cx.notify();
    }
}
