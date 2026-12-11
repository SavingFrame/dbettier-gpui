#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum GridRow {
    Loaded(usize),
    Pending(usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct GridPosition {
    pub(super) row: GridRow,
    pub(super) column: usize,
}

impl GridPosition {
    pub(super) fn from_table(row: usize, column: usize, loaded_rows: usize) -> Option<Self> {
        let column = column.checked_sub(1)?;
        let row = match row.checked_sub(loaded_rows) {
            None => GridRow::Loaded(row),
            Some(pending_index) => GridRow::Pending(pending_index),
        };
        Some(Self { row, column })
    }

    pub(super) fn table_row(self, loaded_rows: usize) -> usize {
        match self.row {
            GridRow::Loaded(row) => row,
            GridRow::Pending(index) => loaded_rows + index,
        }
    }

    pub(super) fn table_column(self) -> usize {
        self.column + 1
    }
}
