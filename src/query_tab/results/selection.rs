use std::{collections::HashMap, ops::RangeInclusive};

#[derive(Debug, PartialEq, Eq)]
struct CellRange {
    rows: RangeInclusive<usize>,
    columns: RangeInclusive<usize>,
}

impl CellRange {
    pub(super) fn contains(&self, row: usize, column: usize) -> bool {
        self.rows.contains(&row) && self.columns.contains(&column)
    }

    pub fn new(rows: RangeInclusive<usize>, columns: RangeInclusive<usize>) -> Self {
        Self { rows, columns }
    }
}

#[derive(Default, Debug)]
pub(super) struct Selection {
    ranges: Vec<CellRange>,
    cursor: (usize, usize),
    drag_mode: bool,
}

impl Selection {
    pub(super) fn contains(&self, row: usize, column: usize) -> bool {
        self.ranges.iter().any(|range| range.contains(row, column))
    }

    pub(super) fn clear(&mut self) {
        self.ranges.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub(super) fn drag_mode(&self) -> bool {
        self.drag_mode
    }

    pub(super) fn set_drag_mode(&mut self, mode: bool) {
        self.drag_mode = mode
    }

    pub(super) fn select_range(&mut self, row: usize, column: usize) {
        let cursor = self.cursor;
        let Some(index) = self
            .ranges
            .iter()
            .position(|range| range.contains(cursor.0, cursor.1))
        else {
            self.select_cell(row, column);
            return;
        };
        self.ranges.remove(index);
        let rows = if row < cursor.0 {
            row..=cursor.0
        } else {
            cursor.0..=row
        };
        let columns = if column < cursor.1 {
            column..=cursor.1
        } else {
            cursor.1..=column
        };
        self.ranges.push(CellRange::new(rows, columns));
    }

    pub(super) fn set_cursor_position(&mut self, row: usize, column: usize) {
        self.cursor = (row, column)
    }

    fn display_debug(&self) {
        let mut map: HashMap<(usize, usize), usize> = HashMap::new();
        for range in &self.ranges {
            for row in range.rows.clone() {
                for column in range.columns.clone() {
                    *map.entry((row, column)).or_default() += 1
                }
            }
        }
        let max_rows = map.keys().map(|(row, _)| *row).max().unwrap_or(0);
        let max_columns = map.keys().map(|(_, column)| *column).max().unwrap_or(0);
        for row in 0..=max_rows {
            let line: String = (0..=max_columns)
                .map(|column| match &map.get(&(row, column)) {
                    Some(count) => format!("{count:>2}"),
                    None => " .".to_string(),
                })
                .collect();
            println!("{line}")
        }
    }

    fn select_multiple(&mut self, from: (usize, usize), to: (usize, usize)) {
        self.ranges.push(CellRange {
            rows: from.0..=to.0,
            columns: from.1..=to.1,
        });
    }

    fn find_range_mut(&mut self, row: usize, column: usize) -> Option<(usize, &mut CellRange)> {
        let index = self
            .ranges
            .iter_mut()
            .position(|range| range.contains(row, column))?;

        let existing_range = self.ranges.get_mut(index)?;
        Some((index, existing_range))
    }

    fn toggle_cell_off(&mut self, row: usize, column: usize) -> bool {
        let Some((index, existing_range)) = self.find_range_mut(row, column) else {
            return false;
        };

        // We can edit current range only if we have selected row or selected column, if we have
        // more then 2x2, you can't edit existing range anymore, and you need to split it into
        // two separate ranges.

        if existing_range.rows.start() == existing_range.rows.end()
            && existing_range.columns.start() == existing_range.columns.end()
        {
            self.ranges.remove(index);
            true
        }
        // Row, left cell
        else if *existing_range.rows.start() == row
            && existing_range.rows.start() == existing_range.rows.end()
            && *existing_range.columns.start() == column
        {
            existing_range.columns =
                existing_range.columns.start() + 1..=*existing_range.columns.end();
            true
        // Row, right cell
        } else if *existing_range.rows.start() == row
            && existing_range.rows.start() == existing_range.rows.end()
            && *existing_range.columns.end() == column
        {
            // TODO: Probably here we need to check for overflow and remove vector in case if
            // this is overflowed
            existing_range.columns =
                *existing_range.columns.start()..=existing_range.columns.end() - 1;
            true
        // Column, top cell
        } else if *existing_range.columns.start() == column
            && existing_range.columns.start() == existing_range.columns.end()
            && *existing_range.rows.start() == row
        {
            existing_range.rows = existing_range.rows.start() + 1..=*existing_range.rows.end();
            true

        // Column, bottom cell
        } else if *existing_range.columns.start() == column
            && existing_range.columns.start() == existing_range.columns.end()
            && *existing_range.rows.end() == row
        {
            // TODO: Probably here we need to check for overflow and remove vector in case if
            // this is overflowed
            existing_range.rows = *existing_range.rows.start()..=existing_range.rows.end() - 1;
            true
        // Split into multiple ranges
        } else {
            let mut ranges: Vec<CellRange> = Vec::new();

            if row != 0 {
                // Rows before change
                ranges.push(CellRange::new(
                    *existing_range.rows.start()..=row - 1,
                    *existing_range.columns.start()..=*existing_range.columns.end(),
                ));
            }
            if column != 0 {
                // Cell left from change
                ranges.push(CellRange::new(
                    row..=row,
                    *existing_range.columns.start()..=column - 1,
                ));
            };
            // Cell right from change
            if *existing_range.columns.end() > column {
                ranges.push(CellRange::new(
                    row..=row,
                    column + 1..=*existing_range.columns.end(),
                ));
            }
            // Rows after change
            if *existing_range.rows.end() > row {
                ranges.push(CellRange::new(
                    row + 1..=*existing_range.rows.end(),
                    *existing_range.columns.start()..=*existing_range.columns.end(),
                ));
            }
            self.ranges.remove(index);
            self.ranges.extend(ranges);
            true
        }
    }

    pub(super) fn select_cell(&mut self, row: usize, column: usize) {
        if self.toggle_cell_off(row, column) {
            return;
        }

        // TODO: Maybe its better idea to merge all ranges later. So in case if you already have
        // two ranges and you add new cell between them, you merge all 3 of them.
        let existing_range = self.ranges.iter_mut().find_map(|range| {
            // NOTE: We use row+1 instead of range.rows.start() -1 == row because second option can
            // panic, but first - not. In math this is the same.
            if *range.rows.start() == row + 1
                && (range.columns.start() == &column && range.columns.end() == &column)
            {
                Some((range, "upper"))
            } else if range.rows.end() + 1 == row
                && (range.columns.start() == &column && range.columns.end() == &column)
            {
                Some((range, "bottom"))
            // NOTE: Same as above
            } else if *range.columns.start() == column + 1
                && (range.rows.start() == &row && range.rows.end() == &row)
            {
                Some((range, "left"))
            } else if range.columns.end() + 1 == column
                && (range.rows.start() == &row && range.rows.end() == &row)
            {
                Some((range, "right"))
            } else {
                None
            }
        });
        match existing_range {
            Some((range, "upper")) => range.rows = range.rows.start() - 1..=*range.rows.end(),
            Some((range, "bottom")) => range.rows = *range.rows.start()..=*range.rows.end() + 1,
            Some((range, "left")) => {
                range.columns = range.columns.start() - 1..=*range.columns.end()
            }
            Some((range, "right")) => {
                range.columns = *range.columns.start()..=*range.columns.end() + 1
            }
            Some((_, _)) | None => {
                self.ranges.push(CellRange {
                    rows: row..=row,
                    columns: column..=column,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {

    // Note this useful idiom: importing names from outer (for mod tests) scope.
    use super::*;

    #[test]
    fn test_clear() {
        let mut selection = Selection {
            ranges: vec![CellRange::new(0..=0, 0..=0)],
            cursor: (0, 0),
            drag_mode: false,
        };
        selection.clear();
        assert_eq!(selection.ranges.len(), 0);
        selection.clear();
        assert_eq!(selection.ranges.len(), 0);
    }

    #[test]
    fn test_is_empty() {
        let selection = Selection {
            ranges: vec![CellRange::new(0..=0, 0..=0)],
            cursor: (0, 0),
            drag_mode: false,
        };
        assert!(!selection.is_empty());

        let selection = Selection {
            ranges: Vec::new(),
            cursor: (0, 0),
            drag_mode: false,
        };
        assert!(selection.is_empty());
    }

    #[test]
    fn test_select_vertical_cell() {
        // 0 0 0
        // 0 0 0
        // 0 0 0
        let mut selection = Selection::default();
        // 0 0 0
        // x 0 0
        // 0 0 0
        selection.select_cell(1, 0);
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 0..=0))
        );

        // x 0 0
        // x 0 0
        // x 0 0
        selection.select_cell(0, 0);
        selection.select_cell(2, 0);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 0..=0))
        );
    }

    #[test]
    fn test_select_horizontal_cell() {
        // 0 0 0
        // 0 0 0
        // 0 0 0
        let mut selection = Selection::default();
        // 0 0 0
        // 0 x 0
        // 0 0 0
        selection.select_cell(1, 1);
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 1..=1))
        );

        // 0 0 0
        // x x x
        // 0 0 0
        selection.select_cell(1, 0);
        selection.select_cell(1, 2);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 0..=2))
        );
    }

    #[test]
    fn test_select_horizontal_and_vertical() {
        // 0 0 0
        // 0 0 0
        // 0 0 0
        let mut selection = Selection::default();
        // 0 0 0
        // 0 x x
        // 0 0 0
        selection.select_cell(1, 1);
        selection.select_cell(1, 2);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 1..=2))
        );
        // should be separate because, we just take one cell
        // 0 0 0
        // 0 x x
        // 0 0 x
        selection.select_cell(2, 2);
        assert_eq!(selection.ranges.len(), 2);

        // old should be the same, cuz we just created new one
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 1..=2))
        );

        assert_eq!(selection.ranges.last(), Some(&CellRange::new(2..=2, 2..=2)));
    }

    #[test]
    fn test_select_vertical_and_horizontal() {
        // 0 0 0
        // 0 0 0
        // 0 0 0
        let mut selection = Selection::default();
        // 0 x 0
        // 0 x 0
        // 0 0 0
        selection.select_cell(0, 1);
        selection.select_cell(1, 1);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=1, 1..=1))
        );
        // should be separate because, we just take one cell
        // 0 x 0
        // 0 x x
        // 0 0 0
        selection.select_cell(1, 2);
        assert_eq!(selection.ranges.len(), 2);

        // old should be the same, cuz we just created new one
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=1, 1..=1))
        );

        assert_eq!(selection.ranges.last(), Some(&CellRange::new(1..=1, 2..=2)));
    }

    #[test]
    fn test_toggle_off_selectin_row() {
        let mut selection = Selection::default();
        // 0 0 0
        // x x x
        // 0 0 0
        selection.select_cell(1, 0);
        selection.select_cell(1, 1);
        selection.select_cell(1, 2);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 0..=2))
        );
        // same vec, move left side
        // 0 0 0
        // 0 x x
        // 0 0 x
        selection.select_cell(1, 0);
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 1..=2))
        );

        // same vec, move right side
        selection.select_cell(1, 2);
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 1..=1))
        );
    }

    #[test]
    fn test_toggle_off_selectin_column() {
        let mut selection = Selection::default();
        // 0 x 0
        // 0 x 0
        // 0 x 0
        selection.select_cell(0, 1);
        selection.select_cell(1, 1);
        selection.select_cell(2, 1);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 1..=1))
        );
        // same vec, move top side
        // 0 0 0
        // 0 x 0
        // 0 x 0
        selection.select_cell(0, 1);
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=2, 1..=1))
        );

        // same vec, move bottom side
        // 0 0 0
        // 0 x 0
        // 0 0 0
        selection.select_cell(2, 1);
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(1..=1, 1..=1))
        );
    }

    #[test]
    fn test_remove_last_point() {
        let mut selection = Selection::default();
        selection.select_cell(0, 0);
        selection.select_cell(0, 0);

        assert_eq!(selection.ranges.len(), 0);
    }

    #[test]
    fn test_toggle_off_center_cell() {
        let mut selection = Selection::default();
        // x x x
        // x x x
        // x x x
        selection.select_multiple((0, 0), (2, 2));
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 0..=2))
        );

        selection.select_cell(1, 1);
        selection.display_debug();
        assert_eq!(selection.ranges.len(), 4);
        // 1 1 1
        // 1 . 1
        // 1 1 1
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=0, 0..=2))
        );
        assert_eq!(selection.ranges.get(1), Some(&CellRange::new(1..=1, 0..=0)));
        assert_eq!(selection.ranges.get(2), Some(&CellRange::new(1..=1, 2..=2)));
        assert_eq!(selection.ranges.get(3), Some(&CellRange::new(2..=2, 0..=2)));
    }

    #[test]
    fn test_toggle_off_top_left_cell() {
        let mut selection = Selection::default();
        // x x x
        // x x x
        // x x x
        selection.select_multiple((0, 0), (2, 2));
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 0..=2))
        );

        selection.select_cell(0, 0);
        selection.display_debug();
        assert_eq!(selection.ranges.len(), 2);
        // . 1 1
        // 1 1 1
        // 1 1 1
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=0, 1..=2))
        );
        assert_eq!(selection.ranges.get(1), Some(&CellRange::new(1..=2, 0..=2)));
    }

    #[test]
    fn test_toggle_off_top_right_cell() {
        let mut selection = Selection::default();
        // x x x
        // x x x
        // x x x
        selection.select_multiple((0, 0), (2, 2));
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 0..=2))
        );

        selection.select_cell(0, 2);
        selection.display_debug();
        assert_eq!(selection.ranges.len(), 2);
        // 1 1 .
        // 1 1 1
        // 1 1 1
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=0, 0..=1))
        );
        assert_eq!(selection.ranges.get(1), Some(&CellRange::new(1..=2, 0..=2)));
    }

    #[test]
    fn test_toggle_off_bottom_left_cell() {
        let mut selection = Selection::default();
        // x x x
        // x x x
        // x x x
        selection.select_multiple((0, 0), (2, 2));
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 0..=2))
        );

        selection.select_cell(2, 0);
        selection.display_debug();
        assert_eq!(selection.ranges.len(), 2);
        // 1 1 1
        // 1 1 1
        // . 1 1
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=1, 0..=2))
        );
        assert_eq!(selection.ranges.get(1), Some(&CellRange::new(2..=2, 1..=2)));
    }

    #[test]
    fn test_toggle_off_bottom_right_cell() {
        let mut selection = Selection::default();
        // x x x
        // x x x
        // x x x
        selection.select_multiple((0, 0), (2, 2));
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=2, 0..=2))
        );

        selection.select_cell(2, 2);
        selection.display_debug();
        assert_eq!(selection.ranges.len(), 2);
        // 1 1 1
        // 1 1 1
        // 1 1 .
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=1, 0..=2))
        );
        assert_eq!(selection.ranges.get(1), Some(&CellRange::new(2..=2, 0..=1)));
    }

    #[test]
    fn test_select_range() {
        let mut selection = Selection::default();
        selection.select_multiple((0, 0), (2, 2));
        selection.set_cursor_position(0, 1);

        // x c x
        // x x x
        // x x x

        selection.select_range(1, 2);

        // . 1 1
        // . 1 1
        // . . .
        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=1, 1..=2))
        );

        // reposition
        // 1 1 .
        // 1 1 .
        // . . .
        selection.select_range(1, 0);

        assert_eq!(selection.ranges.len(), 1);
        assert_eq!(
            selection.ranges.first(),
            Some(&CellRange::new(0..=1, 0..=1))
        );
    }
}
