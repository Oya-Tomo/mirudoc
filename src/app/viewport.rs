use ratatui::layout::Size;

use crate::app::column::Column;

#[derive(Debug, Default, Clone, Copy)]
pub struct Viewport {
    pub size: Size,
    pub top: u32,
}

impl Viewport {
    pub fn scroll_to(&mut self, row: u32, column: &Column) {
        let last = column.height().saturating_sub(u32::from(self.size.height));
        self.top = row.min(last);
    }

    pub fn scroll_by(&mut self, rows: i64, column: &Column) {
        let row = (i64::from(self.top) + rows).clamp(0, i64::from(u32::MAX));
        let row = u32::try_from(row).expect("clamped to the range of u32");
        self.scroll_to(row, column);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn viewport(height: u16) -> Viewport {
        Viewport {
            size: Size::new(80, height),
            top: 0,
        }
    }

    #[test]
    fn scrolling_stays_within_the_column() {
        let column = Column::new([10, 20], 1);
        let mut viewport = viewport(10);
        viewport.scroll_by(5, &column);
        assert_eq!(viewport.top, 5);
        viewport.scroll_by(-100, &column);
        assert_eq!(viewport.top, 0);
        viewport.scroll_to(u32::MAX, &column);
        assert_eq!(viewport.top, 21);
        viewport.scroll_by(1, &column);
        assert_eq!(viewport.top, 21);
    }

    #[test]
    fn short_documents_stay_at_the_top() {
        let column = Column::new([3], 1);
        let mut viewport = viewport(10);
        viewport.scroll_by(2, &column);
        assert_eq!(viewport.top, 0);
        viewport.scroll_to(u32::MAX, &Column::default());
        assert_eq!(viewport.top, 0);
    }
}
