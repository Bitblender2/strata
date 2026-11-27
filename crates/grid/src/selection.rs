use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPosition {
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSelection {
    pub anchor: CellPosition,
    pub head: CellPosition,
    pub whole_rows: bool,
}

impl GridSelection {
    pub fn cell(position: CellPosition) -> Self {
        Self {
            anchor: position,
            head: position,
            whole_rows: false,
        }
    }

    pub fn rows(&self) -> RangeInclusive<usize> {
        self.anchor.row.min(self.head.row)..=self.anchor.row.max(self.head.row)
    }

    pub fn display_columns(&self, display_index: impl Fn(usize) -> Option<usize>) -> Option<RangeInclusive<usize>> {
        let anchor = display_index(self.anchor.column)?;
        let head = display_index(self.head.column)?;
        Some(anchor.min(head)..=anchor.max(head))
    }

    pub fn row_count(&self) -> usize {
        self.rows().count()
    }

    pub fn contains_row(&self, row: usize) -> bool {
        self.rows().contains(&row)
    }

    pub fn is_single_cell(&self) -> bool {
        !self.whole_rows && self.anchor == self.head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_ordered_regardless_of_direction() {
        let selection = GridSelection {
            anchor: CellPosition { row: 7, column: 2 },
            head: CellPosition { row: 3, column: 0 },
            whole_rows: false,
        };
        assert_eq!(selection.rows(), 3..=7);
        assert_eq!(selection.row_count(), 5);
        assert_eq!(selection.display_columns(Some), Some(0..=2));
        assert!(!selection.is_single_cell());
    }
}
