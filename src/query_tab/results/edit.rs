use gpui::{Context, Entity, Subscription, base::input::InputState, component::table::TableState};

use crate::query_tab::results::delegate::ResultsTable;

pub(super) struct CellEditor {
    pub(super) input_state: Entity<InputState>,
    pub(super) cell: (usize, usize),
    pub(super) _input_event_subscription: Subscription,
}

impl ResultsTable {
    pub(super) fn commit_cell_edit(&mut self, cx: &mut Context<TableState<Self>>) {
        let Some(edit) = self.cell_edit.take() else {
            return;
        };
        let value = edit.input_state.read(cx).text().to_string();
        let (row, column) = edit.cell;
        let results_row_count = self
            .query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |results| results.rows.len());
        if row < results_row_count {
            self.query_state.update(cx, |query_state, cx| {
                if let Some(cell) = query_state
                    .results
                    .as_mut()
                    .and_then(|output| output.rows.get_mut(row))
                    .and_then(|row| row.get_mut(column))
                    && cell.value.to_string() != value
                {
                    cell.new_value = Some(crate::database::result::CellEdit::Text(value));
                    cx.notify();
                };
            })
        } else if let Some(pending_row_index) = row.checked_sub(results_row_count)
            && let Some(cell) = self
                .pending_rows
                .get_mut(pending_row_index)
                .and_then(|pending_row| pending_row.get_mut(column))
        {
            *cell = Some(crate::database::result::CellEdit::Text(value));
            cx.notify();
        }
    }
    pub(super) fn cancel_cell_edit(&mut self, cx: &mut Context<TableState<Self>>) {
        self.cell_edit = None;
        cx.notify();
    }

    pub(super) fn editing_cell(&self) -> Option<(usize, usize)> {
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
