use std::ops::Range;

#[derive(Debug, Default)]
pub struct Column {
    tops: Vec<u32>,
    heights: Vec<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    pub sheet: usize,
    pub fraction: f64,
}

impl Column {
    pub fn new(heights: impl IntoIterator<Item = u16>, gap: u16) -> Self {
        let heights: Vec<u16> = heights.into_iter().collect();
        let tops = heights
            .iter()
            .scan(0, |next: &mut u32, &height| {
                let top = *next;
                *next = top
                    .saturating_add(u32::from(height))
                    .saturating_add(u32::from(gap));
                Some(top)
            })
            .collect();
        Self { tops, heights }
    }

    pub fn len(&self) -> usize {
        self.tops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tops.is_empty()
    }

    pub fn height(&self) -> u32 {
        match (self.tops.last(), self.heights.last()) {
            (Some(top), Some(height)) => top + u32::from(*height),
            _ => 0,
        }
    }

    pub fn top(&self, sheet: usize) -> u32 {
        self.tops[sheet]
    }

    pub fn sheet_at(&self, row: u32) -> usize {
        self.tops
            .partition_point(|&top| top <= row)
            .saturating_sub(1)
    }

    pub fn visible(&self, top: u32, rows: u16) -> Range<usize> {
        let bottom = top.saturating_add(u32::from(rows));
        let start = self
            .tops
            .iter()
            .zip(&self.heights)
            .take_while(|&(&sheet_top, &height)| sheet_top + u32::from(height) <= top)
            .count();
        let end = self.tops.partition_point(|&sheet_top| sheet_top < bottom);
        start..end
    }

    pub fn position(&self, row: u32) -> Option<Position> {
        if self.is_empty() {
            return None;
        }
        let sheet = self.sheet_at(row);
        let offset = f64::from(row - self.tops[sheet]);
        let height = f64::from(self.heights[sheet].max(1));
        Some(Position {
            sheet,
            fraction: offset / height,
        })
    }

    pub fn row(&self, position: Position) -> u32 {
        let Some(last) = self.len().checked_sub(1) else {
            return 0;
        };
        let sheet = position.sheet.min(last);
        let offset = (position.fraction * f64::from(self.heights[sheet])).round();
        self.tops[sheet].saturating_add(offset as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column() -> Column {
        Column::new([10, 20, 5], 1)
    }

    #[test]
    fn stacks_sheets_with_gaps() {
        let column = column();
        assert_eq!(column.len(), 3);
        assert_eq!([column.top(0), column.top(1), column.top(2)], [0, 11, 32]);
        assert_eq!(column.height(), 37);
        assert_eq!(Column::new([10, 20], 0).height(), 30);
        assert_eq!(Column::default().height(), 0);
        assert!(Column::default().is_empty());
    }

    #[test]
    fn gap_rows_belong_to_the_sheet_above() {
        let column = column();
        assert_eq!(column.sheet_at(0), 0);
        assert_eq!(column.sheet_at(9), 0);
        assert_eq!(column.sheet_at(10), 0);
        assert_eq!(column.sheet_at(11), 1);
        assert_eq!(column.sheet_at(100), 2);
    }

    #[test]
    fn visible_lists_overlapping_sheets() {
        let column = column();
        assert_eq!(column.visible(0, 5), 0..1);
        assert_eq!(column.visible(5, 10), 0..2);
        assert_eq!(column.visible(10, 1), 1..1);
        assert_eq!(column.visible(10, 2), 1..2);
        assert_eq!(column.visible(0, 100), 0..3);
        assert_eq!(column.visible(40, 10), 3..3);
        assert_eq!(Column::default().visible(0, 10), 0..0);
    }

    #[test]
    fn position_and_row_round_trip() {
        let column = column();
        for row in [0, 5, 11, 21, 33] {
            let position = column.position(row).expect("the column has sheets");
            assert_eq!(column.row(position), row);
        }
        assert_eq!(Column::default().position(0), None);
        assert_eq!(
            Column::default().row(Position {
                sheet: 1,
                fraction: 0.5
            }),
            0
        );
    }

    #[test]
    fn position_follows_height_changes() {
        let position = column().position(21).expect("the column has sheets");
        assert_eq!(
            position,
            Position {
                sheet: 1,
                fraction: 0.5
            }
        );
        let taller = Column::new([20, 40, 10], 1);
        assert_eq!(taller.row(position), 21 + 20);
        let fewer = Column::new([10], 1);
        assert_eq!(fewer.row(position), 5);
    }
}
